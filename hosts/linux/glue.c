// SPDX-License-Identifier: MIT
/*
 * The C half of the kernel host: the kernel objects Rust has no abstraction
 * for in v7.4. The pci driver binds the card and maps its bars; the drm
 * driver (gem, modeset, atomic, render node) owns the device file, its gem
 * objects and their mappings; the interrupt wakes fence waiters and signals
 * sync files' fences; kms adopts the pipe the firmware left lit. Card logic
 * is Rust's (stel.h).
 */
#include <linux/aperture.h>
#include <linux/debugfs.h>
#include <linux/devm-helpers.h>
#include <linux/dma-buf.h>
#include <linux/dma-fence.h>
#include <linux/dma-mapping.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/hwmon.h>
#include <linux/hwmon-sysfs.h>
#include <linux/interrupt.h>
#include <linux/io.h>
#include <linux/mm.h>
#include <linux/module.h>
#include <linux/pci.h>
#include <linux/scatterlist.h>
#include <linux/seq_file.h>
#include <linux/sync_file.h>
#include <linux/vmalloc.h>
#include <linux/wait.h>
#include <linux/wait_bit.h>
#include <linux/workqueue.h>

#include <drm/clients/drm_client_setup.h>
#include <drm/clients/drm_fbdev_helper.h>
#include <drm/drm_atomic.h>
#include <drm/drm_atomic_helper.h>
#include <drm/drm_atomic_uapi.h>
#include <drm/drm_blend.h>
#include <drm/drm_client.h>
#include <drm/drm_debugfs.h>
#include <drm/drm_debugfs_crc.h>
#include <drm/drm_drv.h>
#include <drm/drm_dumb_buffers.h>
#include <drm/drm_edid.h>
#include <drm/drm_file.h>
#include <drm/drm_fourcc.h>
#include <drm/drm_framebuffer.h>
#include <drm/drm_gem.h>
#include <drm/drm_gem_framebuffer_helper.h>
#include <drm/drm_ioctl.h>
#include <drm/drm_managed.h>
#include <drm/drm_modeset_helper.h>
#include <drm/drm_modeset_helper_vtables.h>
#include <drm/drm_prime.h>
#include <drm/drm_print.h>
#include <drm/drm_probe_helper.h>
#include <drm/drm_vblank.h>

#include "stel.h"

struct stel_device {
	struct drm_device drm;
	struct stel_card *card;
	struct stel_bars bars;
	wait_queue_head_t fence_wq;
	/*
	 * Where a task waits for a turn another has: each turn given up counts
	 * one and wakes them all, and each looks whether it is its own.
	 */
	atomic64_t turns;
	spinlock_t points_lock;
	struct list_head pending;
	u64 host_limit_pages;
	atomic64_t host_used_pages;
	/*
	 * Host objects the card may still reach, held until a reset finishes
	 * past the generation they were mapped in.
	 */
	spinlock_t retire_lock;
	/* Guards files, and each object's maps and stuck_gen. */
	spinlock_t maps_lock;
	struct list_head files;
	struct list_head retiring_bos;
	u64 reset_done_gen;
	struct work_struct reset_work;
	struct rw_semaphore reset_rw;
	/* Runs while a queue has work outstanding, so a hung one ends the card. */
	struct delayed_work watch_work;
	struct work_struct video_work;
	struct work_struct plug_work;
	struct work_struct pulse_work;
	struct delayed_work energy_work;
	unsigned long watched_at;
	int irq;
	bool scans;
	struct stel_surface flip_to;
	bool flip;
	/* The commit whose flip the pipe has yet to take, under the event lock. */
	struct drm_pending_vblank_event *flip_event;
	/*
	 * Held to change whether blanks raise interrupts and to hear the
	 * card's interrupts, each of which rewrites the register the other
	 * does.
	 */
	spinlock_t blank_lock;
	/* Whether frames are summed. drm lets one file at a time say. */
	bool summing;
	/*
	 * How many more blanks pass before one tells of a frame's sums, or
	 * less than none while none does. Under the blank lock.
	 */
	int crc_wait;
	struct drm_plane plane;
	struct drm_plane cursor;
	struct drm_crtc crtc;
	struct drm_encoder encoder;
	struct drm_connector connector;
	struct drm_client_dev client;
};

static struct stel_device *to_sd(struct drm_device *dev)
{
	return container_of(dev, struct stel_device, drm);
}

static void stel_wake(struct stel_device *sd);

enum stel_bo_kind {
	STEL_BO_VRAM,
	STEL_BO_HOST,
	STEL_BO_IMPORT,
};

/* Memory: blocks of vram, pages of our own, or another driver's dma-buf. */
struct stel_bo {
	struct drm_gem_object base;
	enum stel_bo_kind kind;
	struct list_head maps;
	/* The card may reach its memory until this generation's reset is done. */
	u64 stuck_gen;
	union {
		struct {
			/* The firmware's scanout, or blocks never had: not ours to free. */
			bool borrowed;
			/* Every open maps it around the gpu's l2 (STEL_ALLOC_UNCACHED). */
			bool uncached;
			/* Card generation whose allocator handed out `blocks`. */
			u64 gen;
			/* What a mapping reads once a reset has zapped it. */
			struct page *dead_page;
			u32 count;
			u32 *blocks;
		} vram;
		struct {
			struct list_head retire_link;
			struct sg_table *sgt;
			struct stel_bus_run *runs;
			u32 nr_runs;
			bool writable;
			bool uncached;
			struct page **pages;
			u32 nr_pages;
		} bus;
	};
};

/*
 * Its page holds the fence word, which the card, and for a video queue the
 * cpu, writes, and which its process maps to read. It stays dma mapped until
 * the card is off it or was reset (stuck_gen).
 */
struct stel_queue {
	/* First, so the one free frees the whole. */
	struct stel_bo page;
	u64 gen;
	bool dead;
	u64 fence_context;
	/* Its unsignalled fences, and its place among queues with any. */
	struct list_head points;
	struct list_head pending;
};

struct stel_file {
	struct list_head link;
	struct stel_device *sd;
	struct stel_open *open;
	/* Only compared: it may be freed before this is. */
	struct drm_file *drm;
	/* Guards maps, and is held across mapping and unmapping. */
	struct mutex maps_lock;
	struct list_head maps;
	struct kref refs;
};

/*
 * An object mapped in a file's address space, until either goes. It outlasts
 * the file's handles because a compositor imports and closes the same few
 * buffers for every frame. Maps with no handle are ended when room runs out.
 */
struct stel_map {
	struct list_head of_bo;
	struct list_head of_file;
	struct stel_bo *bo;
	struct stel_file *file;
	u64 va;
};

static struct stel_file *to_file(struct drm_file *file)
{
	return file->driver_priv;
}

static struct stel_bo *to_bo(struct drm_gem_object *obj)
{
	return container_of(obj, struct stel_bo, base);
}

static void stel_bo_destroy(struct stel_bo *bo)
{
	struct drm_gem_object *obj = &bo->base;
	struct stel_device *sd = to_sd(obj->dev);
	u32 i;

	switch (bo->kind) {
	case STEL_BO_VRAM:
		if (bo->vram.dead_page)
			__free_page(bo->vram.dead_page);
		if (!bo->vram.borrowed)
			stel_blocks_free(sd->card, bo->vram.blocks, bo->vram.count, bo->vram.gen);
		break;
	case STEL_BO_HOST:
		kvfree(bo->bus.runs);
		if (bo->bus.sgt) {
			dma_unmap_sgtable(obj->dev->dev, bo->bus.sgt, DMA_BIDIRECTIONAL, 0);
			sg_free_table(bo->bus.sgt);
			kfree(bo->bus.sgt);
		}
		if (bo->bus.pages) {
			for (i = 0; i < bo->bus.nr_pages; i++)
				if (bo->bus.pages[i])
					__free_page(bo->bus.pages[i]);
			kvfree(bo->bus.pages);
		}
		atomic64_sub(bo->bus.nr_pages, &sd->host_used_pages);
		break;
	case STEL_BO_IMPORT:
		kvfree(bo->bus.runs);
		drm_prime_gem_destroy(obj, bo->bus.sgt);
		break;
	}
	drm_gem_object_release(obj);
	kfree(bo);
}

static void stel_retire_drain(struct stel_device *sd, u64 up_to_gen)
{
	struct stel_bo *bo, *n;
	unsigned long flags;
	LIST_HEAD(done);

	spin_lock_irqsave(&sd->retire_lock, flags);
	sd->reset_done_gen = max(sd->reset_done_gen, up_to_gen);
	list_for_each_entry_safe(bo, n, &sd->retiring_bos, bus.retire_link)
	{
		if (bo->stuck_gen <= sd->reset_done_gen)
			list_move(&bo->bus.retire_link, &done);
	}
	spin_unlock_irqrestore(&sd->retire_lock, flags);
	list_for_each_entry_safe(bo, n, &done, bus.retire_link) stel_bo_destroy(bo);
}

static void stel_file_release(struct kref *refs) __releases(&sd->maps_lock)
{
	struct stel_file *file = container_of(refs, struct stel_file, refs);
	struct stel_device *sd = file->sd;

	list_del(&file->link);
	spin_unlock(&sd->maps_lock);
	kfree(file);
}

static void stel_file_put(struct stel_device *sd, struct stel_file *file)
{
	kref_put_lock(&file->refs, stel_file_release, &sd->maps_lock);
}

static struct stel_map *stel_map_of(struct stel_device *sd, struct stel_bo *bo,
				    struct stel_file *file)
{
	struct stel_map *m;

	lockdep_assert_held(&sd->maps_lock);
	list_for_each_entry(m, &bo->maps, of_bo)
	{
		if (!file || m->file == file)
			return m;
	}
	return NULL;
}

static void stel_map_end(struct stel_device *sd, struct stel_map *m)
{
	struct stel_bo *bo = m->bo;
	u32 blocks = DIV_ROUND_UP(bo->base.size, stel_block_bytes);
	u64 stuck;

	lockdep_assert_held(&m->file->maps_lock);
	stuck = stel_open_unmap(sd->card, m->file->open, m->va, blocks);
	list_del(&m->of_file);
	spin_lock(&sd->maps_lock);
	bo->stuck_gen = max(bo->stuck_gen, stuck);
	list_del(&m->of_bo);
	/* The object may be freed from here on. */
	spin_unlock(&sd->maps_lock);
	kfree(m);
}

static bool stel_shed(struct stel_device *sd)
{
	struct stel_file *file, *done = NULL;
	struct stel_map *m, *n;
	bool any = false;

	spin_lock(&sd->maps_lock);
	list_for_each_entry(file, &sd->files, link)
	{
		/* Our reference keeps it listed while the lock is dropped. */
		kref_get(&file->refs);
		spin_unlock(&sd->maps_lock);
		if (done)
			stel_file_put(sd, done);
		done = file;
		mutex_lock(&file->maps_lock);
		list_for_each_entry_safe(m, n, &file->maps, of_file)
		{
			if (drm_vma_node_is_allowed(&m->bo->base.vma_node, file->drm))
				continue;
			stel_map_end(sd, m);
			any = true;
		}
		mutex_unlock(&file->maps_lock);
		spin_lock(&sd->maps_lock);
	}
	spin_unlock(&sd->maps_lock);
	if (done)
		stel_file_put(sd, done);
	return any;
}

static int stel_map_begin(struct stel_device *sd, struct stel_bo *bo, struct stel_file *file,
			  u64 *stuck)
{
	struct stel_map *m;
	int r;

	lockdep_assert_held(&file->maps_lock);
	spin_lock(&sd->maps_lock);
	m = stel_map_of(sd, bo, file);
	spin_unlock(&sd->maps_lock);
	if (m)
		return 0;
	m = kmalloc(sizeof(*m), GFP_KERNEL);
	if (!m)
		return -ENOMEM;
	m->bo = bo;
	m->file = file;
	if (bo->kind == STEL_BO_VRAM)
		r = stel_open_map(sd->card, file->open, bo->vram.blocks, bo->vram.count,
				  bo->vram.gen, bo->vram.uncached, &m->va);
	else
		r = stel_open_map_bus(sd->card, file->open, bo->bus.runs, bo->bus.nr_runs,
				      bo->bus.writable, bo->bus.uncached, &m->va, stuck);
	if (r) {
		kfree(m);
		return r;
	}
	list_add(&m->of_file, &file->maps);
	spin_lock(&sd->maps_lock);
	list_add(&m->of_bo, &bo->maps);
	spin_unlock(&sd->maps_lock);
	return 0;
}

static int stel_bo_open(struct drm_gem_object *obj, struct drm_file *drm)
{
	struct stel_file *file = to_file(drm);
	struct stel_device *sd = to_sd(obj->dev);
	struct stel_bo *bo = to_bo(obj);
	u64 stuck = 0;
	int r;

	do {
		mutex_lock(&file->maps_lock);
		r = stel_map_begin(sd, bo, file, &stuck);
		mutex_unlock(&file->maps_lock);
	} while ((r == -ENOMEM || r == -ENOSPC) && stel_shed(sd));
	if (stuck) {
		spin_lock(&sd->maps_lock);
		bo->stuck_gen = max(bo->stuck_gen, stuck);
		spin_unlock(&sd->maps_lock);
	}
	return r;
}

static void stel_bo_free(struct drm_gem_object *obj)
{
	struct stel_device *sd = to_sd(obj->dev);
	struct stel_bo *bo = to_bo(obj);
	unsigned long flags;
	struct stel_file *file;
	struct stel_map *m;
	bool stuck;

	for (;;) {
		spin_lock(&sd->maps_lock);
		m = stel_map_of(sd, bo, NULL);
		file = m ? m->file : NULL;
		if (file)
			kref_get(&file->refs);
		spin_unlock(&sd->maps_lock);
		if (!file)
			break;
		mutex_lock(&file->maps_lock);
		spin_lock(&sd->maps_lock);
		m = stel_map_of(sd, bo, file);
		spin_unlock(&sd->maps_lock);
		if (m)
			stel_map_end(sd, m);
		mutex_unlock(&file->maps_lock);
		stel_file_put(sd, file);
	}

	spin_lock_irqsave(&sd->retire_lock, flags);
	/* Vram needs no wait: the reset replaces its allocator. */
	stuck = bo->kind != STEL_BO_VRAM && bo->stuck_gen > sd->reset_done_gen;
	if (stuck)
		list_add_tail(&bo->bus.retire_link, &sd->retiring_bos);
	spin_unlock_irqrestore(&sd->retire_lock, flags);
	if (!stuck)
		stel_bo_destroy(bo);
}

static struct sg_table *stel_bo_get_sg_table(struct drm_gem_object *obj)
{
	struct stel_bo *bo = to_bo(obj);

	if (bo->kind != STEL_BO_HOST)
		return ERR_PTR(-ENOSYS);
	return drm_prime_pages_to_sg(obj->dev, bo->bus.pages, bo->bus.nr_pages);
}

static const struct file_operations stel_fops;

static int stel_bo_mmap(struct drm_gem_object *obj, struct vm_area_struct *vma)
{
	struct stel_bo *bo = to_bo(obj);
	unsigned long len = vma->vm_end - vma->vm_start;
	bool own_file = vma->vm_file->f_op == &stel_fops;
	int r;

	if (bo->kind != STEL_BO_VRAM && !bo->bus.writable) {
		if (vma->vm_flags & VM_WRITE)
			return -EACCES;
		vm_flags_clear(vma, VM_MAYWRITE);
	}
	if (bo->kind == STEL_BO_IMPORT) {
		if (!own_file || vma->vm_pgoff - drm_vma_node_start(&obj->vma_node) != 0 ||
		    len != obj->size)
			return -EINVAL;
		vma->vm_private_data = NULL;
		vma->vm_ops = NULL;
		r = dma_buf_mmap(obj->dma_buf, vma, 0);
		if (!r) {
			vm_flags_set(vma, VM_DONTEXPAND);
			drm_gem_object_put(obj);
		}
		return r;
	}

	if (bo->kind == STEL_BO_HOST) {
		if (vma_is_cow_mapping(vma))
			return -EINVAL;
		/* Our file and a dma-buf's both come with the fake offset on. */
		vma->vm_pgoff -= drm_vma_node_start(&obj->vma_node);
		if ((u64)vma->vm_pgoff * PAGE_SIZE + len > obj->size)
			return -EINVAL;
		vm_flags_set(vma, VM_PFNMAP | VM_DONTEXPAND | VM_DONTDUMP);
		vma->vm_page_prot = vm_get_page_prot(vma->vm_flags);
		return 0;
	}

	/*
	 * Vram only through our own file: unplugging and reset zap those
	 * mappings, while one made through a dma-buf's file would outlive the card.
	 */
	if (!own_file || vma_is_cow_mapping(vma))
		return -EINVAL;
	vma->vm_pgoff -= drm_vma_node_start(&obj->vma_node);
	if (vma->vm_pgoff || len != obj->size)
		return -EINVAL;
	vm_flags_set(vma, VM_IO | VM_PFNMAP | VM_DONTEXPAND | VM_DONTDUMP);
	vma->vm_page_prot = pgprot_writecombine(vm_get_page_prot(vma->vm_flags));
	return 0;
}

static struct page *stel_bo_dead_page(struct stel_bo *bo)
{
	struct page *dead = READ_ONCE(bo->vram.dead_page);
	struct page *fresh;

	if (dead)
		return dead;
	fresh = alloc_page(GFP_KERNEL | __GFP_ZERO);
	if (!fresh)
		return NULL;
	dead = cmpxchg(&bo->vram.dead_page, NULL, fresh);
	if (dead) {
		__free_page(fresh);
		return dead;
	}
	return fresh;
}

static vm_fault_t stel_insert(struct vm_fault *vmf, unsigned long pfn, unsigned int order)
{
#ifdef CONFIG_ARCH_SUPPORTS_PMD_PFNMAP
	if (order == PMD_ORDER)
		return vmf_insert_pfn_pmd(vmf, pfn, vmf->flags & FAULT_FLAG_WRITE);
#endif
	return vmf_insert_pfn(vmf->vma, vmf->address, pfn);
}

static unsigned long stel_bo_pfn(struct stel_bo *bo, pgoff_t at)
{
	const u32 per_block = stel_block_bytes >> PAGE_SHIFT;

	if (bo->kind == STEL_BO_HOST)
		return page_to_pfn(bo->bus.pages[at]);
	return PHYS_PFN(to_sd(bo->base.dev)->bars.vram_bus +
			(u64)bo->vram.blocks[at / per_block] * stel_block_bytes) +
	       at % per_block;
}

static bool stel_bo_together(struct stel_bo *bo, pgoff_t at, unsigned int order)
{
	unsigned long first = stel_bo_pfn(bo, at);
	unsigned long i;

	if (!IS_ALIGNED(first, 1ul << order))
		return false;
	for (i = 1; i < 1ul << order; i++)
		if (stel_bo_pfn(bo, at + i) != first + i)
			return false;
	return true;
}

/*
 * Vram lost to a reset or an unplug reads as a page of the object's own. Both
 * zap the mappings only after waiting out reset_rw and drm_dev_enter, so none
 * inserted here survives them.
 */
static vm_fault_t stel_bo_huge_fault(struct vm_fault *vmf, unsigned int order)
{
	struct vm_area_struct *vma = vmf->vma;
	struct stel_bo *bo = to_bo(vma->vm_private_data);
	struct stel_device *sd = to_sd(bo->base.dev);
	unsigned long start = ALIGN_DOWN(vmf->address, PAGE_SIZE << order);
	pgoff_t at = linear_page_index(vma, vmf->address) - ((vmf->address - start) >> PAGE_SHIFT);
	vm_fault_t r = VM_FAULT_FALLBACK;
	struct page *dead;
	int idx;

	if (order &&
	    (order != PMD_ORDER || start < vma->vm_start ||
	     start + (PAGE_SIZE << order) > vma->vm_end || !stel_bo_together(bo, at, order)))
		return VM_FAULT_FALLBACK;

	if (bo->kind == STEL_BO_HOST)
		return stel_insert(vmf, stel_bo_pfn(bo, at), order);
	if (drm_dev_enter(&sd->drm, &idx)) {
		down_read(&sd->reset_rw);
		if (bo->vram.gen == stel_card_gen(sd->card))
			r = stel_insert(vmf, stel_bo_pfn(bo, at), order);
		up_read(&sd->reset_rw);
		drm_dev_exit(idx);
	}
	if (r != VM_FAULT_FALLBACK || order)
		return r;
	dead = stel_bo_dead_page(bo);
	if (!dead)
		return VM_FAULT_OOM;
	return vmf_insert_pfn_prot(vma, vmf->address, page_to_pfn(dead),
				   vm_get_page_prot(vma->vm_flags));
}

static vm_fault_t stel_bo_fault(struct vm_fault *vmf)
{
	return stel_bo_huge_fault(vmf, 0);
}

static const struct vm_operations_struct stel_bo_vm_ops = {
	.fault = stel_bo_fault,
#ifdef CONFIG_ARCH_SUPPORTS_PMD_PFNMAP
	.huge_fault = stel_bo_huge_fault,
#endif
	.open = drm_gem_vm_open,
	.close = drm_gem_vm_close,
};

static const struct drm_gem_object_funcs stel_bo_funcs = {
	.free = stel_bo_free,
	.open = stel_bo_open,
	.get_sg_table = stel_bo_get_sg_table,
	.mmap = stel_bo_mmap,
	.vm_ops = &stel_bo_vm_ops,
};

static struct stel_bo *stel_bo_new(struct stel_device *sd, enum stel_bo_kind kind, size_t size,
				   size_t gem_size)
{
	struct stel_bo *bo = kzalloc(size, GFP_KERNEL);

	if (!bo)
		return NULL;
	bo->kind = kind;
	INIT_LIST_HEAD(&bo->maps);
	bo->base.funcs = &stel_bo_funcs;
	drm_gem_private_object_init(&sd->drm, &bo->base, gem_size);
	return bo;
}

static int stel_runs_from_sgt(struct sg_table *sgt, size_t size, struct stel_bus_run **runs_out,
			      u32 *nr_runs_out)
{
	struct stel_bus_run *runs;
	struct scatterlist *sg;
	u64 remaining = size;
	u32 nr_runs = 0;
	unsigned int i;

	if (size == 0 || !PAGE_ALIGNED(size) || size > stel_va_window_bytes || sgt->nents == 0)
		return -EINVAL;
	runs = kvcalloc(sgt->nents, sizeof(*runs), GFP_KERNEL);
	if (!runs)
		return -ENOMEM;

	for_each_sgtable_dma_sg(sgt, sg, i)
	{
		dma_addr_t addr = sg_dma_address(sg);
		unsigned int len = sg_dma_len(sg);
		u64 take;
		u32 pages;

		if (remaining == 0)
			break;
		if (len == 0)
			continue;
		if (!PAGE_ALIGNED(addr) || !PAGE_ALIGNED(len)) {
			kvfree(runs);
			return -EINVAL;
		}
		take = min_t(u64, len, remaining);
		pages = take >> PAGE_SHIFT;
		if (nr_runs > 0 &&
		    runs[nr_runs - 1].bus_addr + (u64)runs[nr_runs - 1].pages * PAGE_SIZE == addr &&
		    (u64)runs[nr_runs - 1].pages + pages <= U32_MAX) {
			runs[nr_runs - 1].pages += pages;
		} else {
			runs[nr_runs].bus_addr = addr;
			runs[nr_runs].pages = pages;
			nr_runs++;
		}
		remaining -= take;
	}
	if (remaining != 0 || nr_runs == 0) {
		kvfree(runs);
		return -EINVAL;
	}
	*runs_out = runs;
	*nr_runs_out = nr_runs;
	return 0;
}

static bool stel_host_reserve_pages(struct stel_device *sd, u32 nr_pages)
{
	s64 cur = atomic64_read(&sd->host_used_pages);

	do {
		if ((u64)cur + nr_pages > sd->host_limit_pages)
			return false;
	} while (!atomic64_try_cmpxchg(&sd->host_used_pages, &cur, cur + nr_pages));
	return true;
}

static struct stel_bo *stel_bo_new_host(struct stel_device *sd, u64 bytes, size_t size)
{
	unsigned int huge_order = get_order(stel_block_bytes);
	u32 huge_pages = 1u << huge_order;
	u64 aligned;
	u32 nr_pages, i = 0, k;
	struct stel_bo *bo;
	struct sg_table *sgt;
	struct page *p;
	int r;

	aligned = PAGE_ALIGN(bytes);
	if (bytes == 0 || aligned == 0 || aligned > stel_va_window_bytes)
		return ERR_PTR(-ENOMEM);
	nr_pages = aligned >> PAGE_SHIFT;
	if (!stel_host_reserve_pages(sd, nr_pages))
		return ERR_PTR(-ENOMEM);

	bo = stel_bo_new(sd, STEL_BO_HOST, size, aligned);
	if (!bo) {
		atomic64_sub(nr_pages, &sd->host_used_pages);
		return ERR_PTR(-ENOMEM);
	}
	bo->bus.nr_pages = nr_pages;
	bo->bus.pages = kvcalloc(nr_pages, sizeof(*bo->bus.pages), GFP_KERNEL);
	if (!bo->bus.pages) {
		r = -ENOMEM;
		goto err_put;
	}

	while (i < nr_pages) {
		if (nr_pages - i >= huge_pages) {
			p = alloc_pages(GFP_KERNEL | __GFP_ZERO | __GFP_NOWARN | __GFP_NORETRY,
					huge_order);
			if (p) {
				split_page(p, huge_order);
				for (k = 0; k < huge_pages; k++)
					bo->bus.pages[i + k] = p + k;
				i += huge_pages;
				cond_resched();
				continue;
			}
		}
		p = alloc_page(GFP_KERNEL | __GFP_ZERO);
		if (!p) {
			r = -ENOMEM;
			goto err_put;
		}
		bo->bus.pages[i++] = p;
		if ((i & 511) == 0)
			cond_resched();
	}

	sgt = drm_prime_pages_to_sg(&sd->drm, bo->bus.pages, nr_pages);
	if (IS_ERR(sgt)) {
		r = PTR_ERR(sgt);
		goto err_put;
	}
	r = dma_map_sgtable(sd->drm.dev, sgt, DMA_BIDIRECTIONAL, 0);
	if (r) {
		sg_free_table(sgt);
		kfree(sgt);
		goto err_put;
	}
	bo->bus.sgt = sgt;

	r = stel_runs_from_sgt(sgt, aligned, &bo->bus.runs, &bo->bus.nr_runs);
	if (!r)
		r = drm_gem_create_mmap_offset(&bo->base);
	if (!r)
		return bo;
err_put:
	drm_gem_object_put(&bo->base);
	return ERR_PTR(r);
}

static int stel_bo_create_host(struct drm_file *file, u64 bytes, bool uncached, u32 *handle)
{
	struct stel_bo *bo = stel_bo_new_host(to_sd(file->minor->dev), bytes, sizeof(*bo));
	int r;

	if (IS_ERR(bo))
		return PTR_ERR(bo);
	bo->bus.writable = true;
	bo->bus.uncached = uncached;
	r = drm_gem_handle_create(file, &bo->base, handle);
	drm_gem_object_put(&bo->base);
	return r;
}

static struct drm_gem_object *stel_prime_import_sg_table(struct drm_device *dev,
							 struct dma_buf_attachment *attach,
							 struct sg_table *sgt)
{
	struct stel_device *sd = to_sd(dev);
	size_t size = attach->dmabuf->size;
	struct stel_bus_run *runs;
	struct stel_bo *bo;
	u32 nr_runs;
	int r;

	r = stel_runs_from_sgt(sgt, size, &runs, &nr_runs);
	if (r)
		return ERR_PTR(r);

	bo = stel_bo_new(sd, STEL_BO_IMPORT, sizeof(*bo), size);
	if (!bo) {
		kvfree(runs);
		return ERR_PTR(-ENOMEM);
	}
	bo->bus.sgt = sgt;
	bo->bus.runs = runs;
	bo->bus.nr_runs = nr_runs;
	bo->bus.writable = (attach->dmabuf->file->f_mode & FMODE_WRITE) != 0;
	return &bo->base;
}

/* No process sees what another left: blocks are cleared before anyone holds them. */
static void stel_blocks_zero(struct stel_device *sd, const u32 *blocks, u32 count, u64 gen)
{
	u32 i;

	for (i = 0; i < count; i++) {
		down_read(&sd->reset_rw);
		if (stel_card_gen(sd->card) == gen)
			memset_io(sd->bars.vram + (u64)blocks[i] * stel_block_bytes, 0,
				  stel_block_bytes);
		up_read(&sd->reset_rw);
		cond_resched();
	}
	wmb();
}

int stel_glue_bo_create(struct drm_file *file, u64 bytes, bool host, bool contiguous, bool uncached,
			u32 *handle)
{
	struct stel_device *sd = to_sd(file->minor->dev);
	struct stel_bo *bo;
	u32 count;
	int r;

	if (host)
		return stel_bo_create_host(file, bytes, uncached, handle);

	if (bytes == 0 || bytes > sd->bars.vram_len)
		return -ENOMEM;
	count = DIV_ROUND_UP(bytes, stel_block_bytes);
	bo = stel_bo_new(sd, STEL_BO_VRAM, size_add(sizeof(*bo), array_size(count, sizeof(u32))),
			 (size_t)count * stel_block_bytes);
	if (!bo)
		return -ENOMEM;
	bo->vram.count = count;
	bo->vram.blocks = (u32 *)(bo + 1);
	r = stel_blocks_alloc(sd->card, bo->vram.blocks, count, contiguous, &bo->vram.gen);
	if (r) {
		bo->vram.borrowed = true;
		drm_gem_object_put(&bo->base);
		return r;
	}
	stel_blocks_zero(sd, bo->vram.blocks, count, bo->vram.gen);
	bo->vram.uncached = uncached;
	r = drm_gem_create_mmap_offset(&bo->base);
	if (!r)
		r = drm_gem_handle_create(file, &bo->base, handle);
	drm_gem_object_put(&bo->base);
	return r;
}

int stel_glue_queue_create(struct drm_file *file, u64 gen, struct stel_queue_page *out)
{
	struct stel_queue *q;
	struct stel_bo *bo =
		stel_bo_new_host(to_sd(file->minor->dev), PAGE_SIZE, sizeof(struct stel_queue));
	int r;

	if (IS_ERR(bo))
		return PTR_ERR(bo);
	r = drm_vma_node_allow(&bo->base.vma_node, file);
	if (r) {
		drm_gem_object_put(&bo->base);
		return r;
	}
	q = container_of(bo, struct stel_queue, page);
	q->gen = gen;
	q->fence_context = dma_fence_context_alloc(1);
	INIT_LIST_HEAD(&q->points);
	INIT_LIST_HEAD(&q->pending);
	bo->stuck_gen = gen;
	*out = (struct stel_queue_page){
		.queue = q,
		.word = page_address(bo->bus.pages[0]),
		.bus_addr = bo->bus.runs[0].bus_addr,
		.map_offset = drm_vma_node_offset_addr(&bo->base.vma_node),
	};
	return 0;
}

void stel_glue_queue_get(struct stel_queue *q)
{
	drm_gem_object_get(&q->page.base);
}

void stel_glue_queue_put(struct stel_queue *q)
{
	drm_gem_object_put(&q->page.base);
}

void stel_glue_queue_release(struct drm_file *file, struct stel_queue *q, bool off)
{
	struct stel_bo *bo = &q->page;

	if (off)
		bo->stuck_gen = 0;
	smp_store_release(&q->dead, true);
	/* Its fences leave the list here, before the queue can go. */
	stel_wake(to_sd(bo->base.dev));
	drm_vma_node_revoke(&bo->base.vma_node, file);
	drm_gem_object_put(&bo->base);
}

int stel_glue_bo_lookup(struct drm_file *file, u32 handle, u64 *va, u64 *map_offset, u64 *bytes,
			bool *host, bool *writable)
{
	struct drm_gem_object *obj = drm_gem_object_lookup(file, handle);
	struct stel_device *sd = to_sd(file->minor->dev);
	struct stel_map *m;
	struct stel_bo *bo;
	int r;

	if (!obj)
		return -ENOENT;
	bo = to_bo(obj);
	r = drm_gem_create_mmap_offset(obj);
	spin_lock(&sd->maps_lock);
	m = stel_map_of(sd, bo, to_file(file));
	if (m)
		*va = m->va;
	else
		r = -ENOENT;
	spin_unlock(&sd->maps_lock);
	*map_offset = drm_vma_node_offset_addr(&obj->vma_node);
	*bytes = obj->size;
	*host = bo->kind != STEL_BO_VRAM;
	*writable = bo->kind == STEL_BO_VRAM || bo->bus.writable;
	drm_gem_object_put(obj);
	return r;
}

struct stel_card *stel_glue_card(struct drm_device *dev)
{
	return to_sd(dev)->card;
}

struct stel_open *stel_glue_open(struct drm_file *file)
{
	return to_file(file)->open;
}

u64 stel_glue_host_bytes(struct drm_device *dev)
{
	return to_sd(dev)->host_limit_pages << PAGE_SHIFT;
}

void stel_glue_schedule_reset(struct drm_device *dev)
{
	struct stel_device *sd = to_sd(dev);

	stel_wake(sd);
	schedule_work(&sd->reset_work);
}

void stel_glue_changed(struct drm_device *dev, unsigned long key)
{
	struct stel_device *sd = to_sd(dev);

	atomic64_inc(&sd->turns);
	smp_mb__after_atomic();
	wake_up_var((void *)key);
}

u64 stel_glue_changes(struct drm_device *dev)
{
	return atomic64_read(&to_sd(dev)->turns);
}

/* The count closes the race from looking to sleeping. Only the key
 * chooses whom to wake: the address of a waiter, never dereferenced.
 */
void stel_glue_rest(struct drm_device *dev, unsigned long key, u64 seen)
{
	struct stel_device *sd = to_sd(dev);

	wait_var_event((void *)key, atomic64_read(&sd->turns) != seen);
}

/* A hang is judged within this of the time the core allows. */
#define STEL_WATCH_MS 500

void stel_glue_watch(struct drm_device *dev)
{
	int idx;

	/* A creator returning from a pause must not rearm after unplug. */
	if (!drm_dev_enter(dev, &idx))
		return;
	schedule_delayed_work(&to_sd(dev)->watch_work, msecs_to_jiffies(STEL_WATCH_MS));
	drm_dev_exit(idx);
}

/*
 * The card's video ring, then each open's queues, under the file list's lock
 * so none is freed meanwhile: a file leaves the list before the driver's
 * postclose frees its open.
 */
static void stel_watch_work_fn(struct work_struct *work)
{
	struct stel_device *sd =
		container_of(to_delayed_work(work), struct stel_device, watch_work);
	unsigned long now = jiffies;
	u32 elapsed = jiffies_to_msecs(now - sd->watched_at);
	struct drm_file *file;
	bool busy;
	int idx;

	sd->watched_at = now;
	if (!drm_dev_enter(&sd->drm, &idx))
		return;
	busy = stel_card_watch(sd->card, elapsed);
	mutex_lock(&sd->drm.filelist_mutex);
	list_for_each_entry(file, &sd->drm.filelist, lhead) busy |=
		stel_open_watch(sd->card, to_file(file)->open, file, elapsed);
	mutex_unlock(&sd->drm.filelist_mutex);
	/* A point may have moved and its interrupt been lost. */
	stel_wake(sd);
	drm_dev_exit(idx);
	if (busy)
		stel_glue_watch(&sd->drm);
}

static void stel_video_work_fn(struct work_struct *work)
{
	struct stel_device *sd = container_of(work, struct stel_device, video_work);
	int idx;

	if (!drm_dev_enter(&sd->drm, &idx))
		return;
	stel_card_pump(sd->card);
	stel_wake(sd);
	drm_dev_exit(idx);
}

/* The head of a queue's page: the core's FencePage. */
struct stel_fence_page {
	u64 word;
	u64 hung;
};

struct stel_reading {
	int lost;
	bool hung;
	bool dead;
	u64 reached;
};

static struct stel_reading stel_queue_read(struct stel_queue *q)
{
	struct stel_device *sd = to_sd(q->page.base.dev);
	struct stel_fence_page *page = page_address(q->page.bus.pages[0]);
	struct stel_reading at = {};

	/*
	 * In this order: a queue found dead has written its last word, and a
	 * queue not hung, on a card found well, after the word was read
	 * vouches for it.
	 */
	at.dead = smp_load_acquire(&q->dead);
	at.reached = smp_load_acquire(&page->word);
	at.hung = smp_load_acquire(&page->hung);
	if (drm_dev_is_unplugged(&sd->drm))
		at.lost = -ENODEV;
	else if (stel_card_faulting(sd->card) || q->gen != stel_card_gen(sd->card))
		at.lost = -EIO;
	return at;
}

/*
 * Where a queue's point stands: 1 once its fence word reaches value, 0
 * while it waits, or how it ends unreached. A fault outranks the word, which
 * nothing on a faulted card vouches for, and so does a hang: the card writes
 * the word as it kills the work, too.
 */
static int stel_point(struct stel_reading at, u64 value)
{
	if (at.lost)
		return at.lost;
	if (at.hung)
		return -ETIMEDOUT;
	if (at.reached >= value)
		return 1;
	return at.dead ? -ECANCELED : 0;
}

long stel_glue_wait(struct drm_device *dev, struct stel_queue *q, u64 value, u64 timeout_ns)
{
	long r;
	int s;

	if (timeout_ns) {
		r = wait_event_interruptible_timeout(
			to_sd(dev)->fence_wq, stel_point(stel_queue_read(q), value),
			(long)clamp_t(u64, nsecs_to_jiffies64(timeout_ns), 1,
				      MAX_SCHEDULE_TIMEOUT));
		if (r == -ERESTARTSYS)
			return r;
	}
	s = stel_point(stel_queue_read(q), value);
	return s == -ECANCELED ? -EINVAL : s;
}

/*
 * A queue's point as a dma-fence, for a sync file: seqno is the point, on
 * its queue's own timeline. While unsignalled it sits on its queue's list,
 * which holds a reference, and nowhere else does it reach the card. The list
 * holds none on the queue: each way one goes signals its fences first
 * (stel_glue_queue_release), so a pending queue is alive.
 */
struct stel_fence {
	/* First, so the default release frees the whole. */
	struct dma_fence base;
	struct list_head link;
};

static const char *stel_fence_driver_name(struct dma_fence *f)
{
	return "stel";
}

static const char *stel_fence_timeline_name(struct dma_fence *f)
{
	return "queue";
}

/*
 * No release and no wait, so a signalled fence lets go of these and may
 * outlive the module; nothing else needs the driver. With no signaled
 * either, a fence signals in one place, stel_signal_all.
 */
static const struct dma_fence_ops stel_fence_ops = {
	.get_driver_name = stel_fence_driver_name,
	.get_timeline_name = stel_fence_timeline_name,
};

static void stel_queue_take(struct stel_queue *q, struct list_head *done)
{
	struct stel_reading at = stel_queue_read(q);
	struct stel_fence *f, *n;
	int s;

	lockdep_assert_held(&to_sd(q->page.base.dev)->points_lock);
	list_for_each_entry_safe(f, n, &q->points, link)
	{
		s = stel_point(at, f->base.seqno);
		if (!s)
			continue;
		if (s < 0)
			dma_fence_set_error(&f->base, s);
		list_move_tail(&f->link, done);
	}
	if (list_empty(&q->points))
		list_del_init(&q->pending);
}

/* Fences signal outside the points lock, which then nests in nothing. */
static void stel_signal_all(struct list_head *done)
{
	struct stel_fence *f, *n;

	list_for_each_entry_safe(f, n, done, link)
	{
		dma_fence_signal(&f->base);
		dma_fence_put(&f->base);
	}
}

/*
 * Every event that moves a point wakes through here: the interrupt, a
 * fault, a reset, a queue's end and unplug. So every fence signals no
 * later than its queue or its card goes.
 */
static void stel_wake(struct stel_device *sd)
{
	struct stel_queue *q, *n;
	unsigned long flags;
	LIST_HEAD(done);

	wake_up_all(&sd->fence_wq);
	spin_lock_irqsave(&sd->points_lock, flags);
	list_for_each_entry_safe(q, n, &sd->pending, pending) stel_queue_take(q, &done);
	spin_unlock_irqrestore(&sd->points_lock, flags);
	stel_signal_all(&done);
}

int stel_glue_sync_file(struct drm_device *dev, struct stel_queue *q, u64 value)
{
	struct stel_device *sd = to_sd(dev);
	struct sync_file *file;
	struct stel_fence *f;
	unsigned long flags;
	LIST_HEAD(done);
	int fd;

	fd = get_unused_fd_flags(O_CLOEXEC);
	if (fd < 0)
		return fd;
	f = kzalloc(sizeof(*f), GFP_KERNEL);
	if (!f) {
		put_unused_fd(fd);
		return -ENOMEM;
	}
	dma_fence_init64(&f->base, &stel_fence_ops, NULL, q->fence_context, value);
	file = sync_file_create(&f->base);
	if (!file) {
		dma_fence_put(&f->base);
		put_unused_fd(fd);
		return -ENOMEM;
	}
	/*
	 * Listed before the queue is read, so a point reached or a queue gone
	 * meanwhile is seen here or by the wake that tells of it. The caller's
	 * reference keeps the queue until then.
	 */
	spin_lock_irqsave(&sd->points_lock, flags);
	list_add_tail(&f->link, &q->points);
	if (list_empty(&q->pending))
		list_add_tail(&q->pending, &sd->pending);
	stel_queue_take(q, &done);
	spin_unlock_irqrestore(&sd->points_lock, flags);
	stel_signal_all(&done);
	fd_install(fd, file->file);
	return fd;
}

static int stel_drm_open(struct drm_device *dev, struct drm_file *drm_file)
{
	struct stel_file *file = kzalloc(sizeof(*file), GFP_KERNEL);

	if (!file)
		return -ENOMEM;
	file->open = stel_open_new(to_sd(dev)->card);
	if (!file->open) {
		kfree(file);
		return -ENOMEM;
	}
	file->sd = to_sd(dev);
	file->drm = drm_file;
	mutex_init(&file->maps_lock);
	INIT_LIST_HEAD(&file->maps);
	kref_init(&file->refs);
	spin_lock(&file->sd->maps_lock);
	list_add(&file->link, &file->sd->files);
	spin_unlock(&file->sd->maps_lock);
	drm_file->driver_priv = file;
	return 0;
}

static void stel_drm_postclose(struct drm_device *dev, struct drm_file *drm_file)
{
	struct stel_file *file = to_file(drm_file);
	struct stel_device *sd = to_sd(dev);
	struct stel_map *m, *n;

	mutex_lock(&file->maps_lock);
	list_for_each_entry_safe(m, n, &file->maps, of_file) stel_map_end(sd, m);
	mutex_unlock(&file->maps_lock);
	stel_open_free(sd->card, file->open, drm_file);
	stel_file_put(sd, file);
}

static void stel_show_fdinfo(struct drm_printer *p, struct drm_file *file)
{
	struct drm_memory_stats vram = {}, system = {};
	struct drm_gem_object *obj;
	int id;

	spin_lock(&file->table_lock);
	idr_for_each_entry(&file->object_idr, obj, id)
	{
		struct drm_memory_stats *in = to_bo(obj)->kind == STEL_BO_VRAM ? &vram : &system;

		if (drm_gem_object_is_shared_for_memory_stats(obj))
			in->shared += obj->size;
		else
			in->private += obj->size;
		in->resident += obj->size;
	}
	spin_unlock(&file->table_lock);
	drm_print_memory_stats(p, &vram, DRM_GEM_OBJECT_RESIDENT, "vram");
	drm_print_memory_stats(p, &system, DRM_GEM_OBJECT_RESIDENT, "memory");
}

/* Queues go first, so the unmapping after them suspends nothing. */
static int stel_release(struct inode *inode, struct file *filp)
{
	struct drm_file *file = filp->private_data;

	stel_open_quiesce(to_sd(file->minor->dev)->card, to_file(file)->open, file);
	return drm_release(inode, filp);
}

static unsigned long stel_get_unmapped_area(struct file *filp, unsigned long addr,
					    unsigned long len, unsigned long pgoff,
					    unsigned long flags)
{
	/* Align by the object's start, not by its fake offset. */
	return thp_get_unmapped_area(filp, addr, len, 0, flags);
}

static const struct file_operations stel_fops = {
	.owner = THIS_MODULE,
	.open = drm_open,
	.release = stel_release,
	.unlocked_ioctl = drm_ioctl,
	.compat_ioctl = drm_compat_ioctl,
	.poll = drm_poll,
	.read = drm_read,
	.llseek = noop_llseek,
	.mmap = drm_gem_mmap,
	.get_unmapped_area = stel_get_unmapped_area,
	.show_fdinfo = drm_show_fdinfo,
	.fop_flags = FOP_UNSIGNED_OFFSET,
};

extern const struct drm_ioctl_desc stel_ioctls[];
extern const int stel_num_ioctls;
extern const int stel_abi_major;
extern const int stel_abi_minor;

/*
 * A dumb buffer is one a display client draws with the cpu and shows: one
 * run of blocks, its rows starting on 256 bytes as the pipe reads them.
 */
static int stel_dumb_create(struct drm_file *file, struct drm_device *dev,
			    struct drm_mode_create_dumb *args)
{
	int r = drm_mode_size_dumb(dev, args, 256, stel_block_bytes);

	if (r)
		return r;
	return stel_glue_bo_create(file, args->size, false, true, false, &args->handle);
}

#ifdef CONFIG_DRM_FBDEV_EMULATION
static int stel_fbdev_probe(struct drm_fb_helper *helper, struct drm_fb_helper_surface_size *sizes);
#else
#define stel_fbdev_probe NULL
#endif

/* Not const: the ioctl count and version are Rust's, known at load. */
static struct drm_driver stel_driver = {
	.driver_features = DRIVER_GEM | DRIVER_MODESET | DRIVER_ATOMIC | DRIVER_RENDER,
	.open = stel_drm_open,
	.postclose = stel_drm_postclose,
	.ioctls = stel_ioctls,
	.dumb_create = stel_dumb_create,
	.fbdev_probe = stel_fbdev_probe,
	.gem_prime_import_sg_table = stel_prime_import_sg_table,
	.show_fdinfo = stel_show_fdinfo,
	.fops = &stel_fops,
	.name = "stel",
	.desc = "stel: an amd gpu driver",
};

/*
 * kms over the adopted pipe: one primary plane, one crtc, one encoder and
 * one connector, the mode fixed to the live one, linear framebuffers only.
 * The plane shows a surface of the firmware's size, which the pipe scales
 * to the mode.
 */
/*
 * The blanks after frames start being summed that tell of no frame's sums.
 * On the card the engine sums its first frame once a vertical blank has
 * begun under it: started early in a blank or before it, the second blank
 * tells of a frame, and started late in one, only the third does, the two
 * before it reading zero or what the sums last were. stel-drm's flip stage
 * starts it from all over a frame.
 */
#define STEL_CRC_WAIT 2

static const u64 stel_modifiers[] = {DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_MOD_INVALID};

static bool stel_bo_scanout(struct stel_bo *bo)
{
	u32 i;

	if (bo->kind != STEL_BO_VRAM || bo->vram.count == 0)
		return false;
	for (i = 1; i < bo->vram.count; i++)
		if (bo->vram.blocks[i] != bo->vram.blocks[0] + i)
			return false;
	return true;
}

static u64 stel_fb_vram(const struct drm_framebuffer *fb)
{
	return (u64)to_bo(fb->obj[0])->vram.blocks[0] * stel_block_bytes + fb->offsets[0];
}

static struct stel_surface stel_fb_surface(const struct drm_framebuffer *fb)
{
	return (struct stel_surface){
		.vram_offset = stel_fb_vram(fb),
		.pitch_bytes = fb->pitches[0],
		.format = fb->format->format,
	};
}

static bool stel_fb_stale(const struct drm_framebuffer *fb)
{
	return to_bo(fb->obj[0])->vram.gen != stel_card_gen(to_sd(fb->dev)->card);
}

static struct drm_framebuffer *stel_fb_create(struct drm_device *dev, struct drm_file *file,
					      const struct drm_format_info *info,
					      const struct drm_mode_fb_cmd2 *cmd)
{
	struct drm_framebuffer *fb;

	/* A framebuffer that names no modifier is linear, the one layout scanned. */
	if ((cmd->flags & DRM_MODE_FB_MODIFIERS) && cmd->modifier[0] != DRM_FORMAT_MOD_LINEAR)
		return ERR_PTR(-EINVAL);
	fb = drm_gem_fb_create(dev, file, info, cmd);
	if (IS_ERR(fb))
		return fb;
	if (!stel_bo_scanout(to_bo(fb->obj[0]))) {
		drm_framebuffer_put(fb);
		return ERR_PTR(-EINVAL);
	}
	return fb;
}

static const struct drm_mode_config_funcs stel_mode_config_funcs = {
	.fb_create = stel_fb_create,
	.atomic_check = drm_atomic_helper_check,
	.atomic_commit = drm_atomic_helper_commit,
};

static const struct drm_mode_config_helper_funcs stel_mode_config_helper_funcs = {
	.atomic_commit_tail = drm_atomic_helper_commit_tail_rpm,
};

static int stel_plane_atomic_check(struct drm_plane *plane, struct drm_atomic_commit *state)
{
	struct drm_plane_state *ps = drm_atomic_get_new_plane_state(state, plane);
	struct drm_crtc_state *cs;
	int r;

	if (!ps->crtc)
		return 0;
	cs = drm_atomic_get_new_crtc_state(state, ps->crtc);
	r = drm_atomic_helper_check_plane_state(ps, cs, DRM_PLANE_NO_SCALING, DRM_PLANE_NO_SCALING,
						false, false);
	if (r || !ps->visible)
		return r;
	/*
	 * The pipe scans a whole surface the mode's size, unscaled, from
	 * wherever it starts in its blocks; a linear surface's rows and start
	 * lie on 256 bytes.
	 */
	if (ps->src_x || ps->src_y || ps->src_w != cs->mode.hdisplay << 16 ||
	    ps->src_h != cs->mode.vdisplay << 16)
		return -EINVAL;
	if (ps->fb->pitches[0] % 256 || ps->fb->offsets[0] % 256)
		return -EINVAL;
	if (stel_fb_stale(ps->fb))
		return -EINVAL;
	return 0;
}

static void stel_plane_atomic_update(struct drm_plane *plane, struct drm_atomic_commit *state)
{
	struct drm_plane_state *ps = drm_atomic_get_new_plane_state(state, plane);
	struct stel_device *sd = to_sd(plane->dev);

	/*
	 * A lit crtc always has its plane (stel_crtc_atomic_check). The crtc's
	 * flush flips, once the commit's event waits for the pipe to say it has.
	 */
	if (!ps->fb || !ps->visible)
		return;
	sd->flip_to = stel_fb_surface(ps->fb);
	sd->flip = true;
}

static const struct drm_plane_helper_funcs stel_plane_helper_funcs = {
	.atomic_check = stel_plane_atomic_check,
	.atomic_update = stel_plane_atomic_update,
};

static int stel_cursor_atomic_check(struct drm_plane *plane, struct drm_atomic_commit *state)
{
	struct drm_plane_state *ps = drm_atomic_get_new_plane_state(state, plane);
	const struct drm_framebuffer *fb = ps->fb;
	u32 side = stel_cursor_side;

	if (!fb)
		return 0;
	if (fb->width != side || fb->height != side || ps->crtc_w != side || ps->crtc_h != side)
		return -EINVAL;
	if (ps->src_x || ps->src_y || ps->src_w != side << 16 || ps->src_h != side << 16)
		return -EINVAL;
	if (fb->pitches[0] != side * 4 || fb->offsets[0] % 4096 || stel_fb_stale(fb))
		return -EINVAL;
	return 0;
}

static void stel_cursor_atomic_update(struct drm_plane *plane, struct drm_atomic_commit *state)
{
	struct drm_plane_state *ps = drm_atomic_get_new_plane_state(state, plane);
	struct stel_device *sd = to_sd(plane->dev);
	struct drm_crtc_state *cs = drm_atomic_get_new_crtc_state(state, &sd->crtc);

	stel_card_cursor(sd->card, ps->fb, ps->fb ? stel_fb_vram(ps->fb) : 0, ps->crtc_x,
			 ps->crtc_y);
	/*
	 * The pipe takes the cursor when it takes a flip. Reflipping the current
	 * surface lets the event wait until the cursor is on screen.
	 */
	if (cs && cs->event)
		sd->flip = true;
}

static const struct drm_plane_helper_funcs stel_cursor_helper_funcs = {
	.atomic_check = stel_cursor_atomic_check,
	.atomic_update = stel_cursor_atomic_update,
};

static const u32 stel_cursor_formats[] = {DRM_FORMAT_ARGB8888};
/*
 * The widest and tallest a framebuffer may be. What the pipe can show is the
 * card's to say, mode by mode (stel_card_takes).
 */
static const u32 stel_max_side = 16384;

static const struct drm_plane_funcs stel_plane_funcs = {
	.update_plane = drm_atomic_helper_update_plane,
	.disable_plane = drm_atomic_helper_disable_plane,
	.destroy = drm_plane_cleanup,
	.atomic_create_state = drm_atomic_helper_plane_create_state,
	.atomic_duplicate_state = drm_atomic_helper_plane_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_plane_destroy_state,
};

static void stel_timing_of(const struct drm_display_mode *d, struct stel_mode *m)
{
	*m = (struct stel_mode){
		.clock_khz = d->clock,
		.hdisplay = d->hdisplay,
		.hsync_start = d->hsync_start,
		.hsync_end = d->hsync_end,
		.htotal = d->htotal,
		.vdisplay = d->vdisplay,
		.vsync_start = d->vsync_start,
		.vsync_end = d->vsync_end,
		.vtotal = d->vtotal,
		.hsync_low = d->flags & DRM_MODE_FLAG_NHSYNC,
		.vsync_low = d->flags & DRM_MODE_FLAG_NVSYNC,
	};
}

static enum drm_mode_status stel_mode_valid(struct stel_device *sd,
					    const struct drm_display_mode *mode)
{
	struct stel_mode m;

	if (mode->flags & (DRM_MODE_FLAG_INTERLACE | DRM_MODE_FLAG_DBLSCAN | DRM_MODE_FLAG_DBLCLK))
		return MODE_NO_INTERLACE;
	stel_timing_of(mode, &m);
	return stel_card_takes(sd->card, &m) ? MODE_BAD : MODE_OK;
}

static enum drm_mode_status stel_crtc_mode_valid(struct drm_crtc *crtc,
						 const struct drm_display_mode *mode)
{
	return stel_mode_valid(to_sd(crtc->dev), mode);
}

static int stel_crtc_atomic_check(struct drm_crtc *crtc, struct drm_atomic_commit *state)
{
	struct drm_crtc_state *cs = drm_atomic_get_new_crtc_state(state, crtc);

	/* drm checks the mode itself through .mode_valid, only as it changes. */
	if (!cs->enable)
		return 0;
	/* The pipe shows a surface whenever it is lit: nothing else is there to scan. */
	return drm_atomic_helper_check_crtc_primary_plane(cs);
}

static void stel_flipped(struct stel_device *sd)
{
	struct drm_pending_vblank_event *event;
	unsigned long flags;

	spin_lock_irqsave(&sd->drm.event_lock, flags);
	event = sd->flip_event;
	sd->flip_event = NULL;
	if (event) {
		/*
		 * The blank it was taken in is counted now, and its end timed:
		 * blanks need not have been watched since the last.
		 */
		drm_crtc_accurate_vblank_count(&sd->crtc);
		drm_crtc_send_vblank_event(&sd->crtc, event);
		drm_crtc_vblank_put(&sd->crtc);
	}
	spin_unlock_irqrestore(&sd->drm.event_lock, flags);
}

/*
 * The pipe takes a flip in a vertical blank and then says so, which is when
 * the flip's commit is done and the surface before may be reused. So the
 * commit's event waits before the pipe is asked, and a commit that flips
 * nothing has its event at the next blank. With no blanks to count, a crtc
 * off or a card reset, neither is waited on.
 */
static void stel_crtc_atomic_flush(struct drm_crtc *crtc, struct drm_atomic_commit *state)
{
	struct drm_crtc_state *cs = drm_atomic_get_new_crtc_state(state, crtc);
	struct drm_pending_vblank_event *event = cs->event;
	struct stel_device *sd = to_sd(crtc->dev);
	bool flip = sd->flip;
	bool counted = event && !drm_crtc_vblank_get(crtc);

	cs->event = NULL;
	sd->flip = false;
	spin_lock_irq(&crtc->dev->event_lock);
	if (counted && flip)
		sd->flip_event = event;
	else if (counted)
		drm_crtc_arm_vblank_event(crtc, event);
	spin_unlock_irq(&crtc->dev->event_lock);
	if (flip && stel_card_flip(sd->card, &sd->flip_to) && counted)
		stel_flipped(sd);
	if (event && !counted) {
		spin_lock_irq(&crtc->dev->event_lock);
		drm_crtc_send_vblank_event(crtc, event);
		spin_unlock_irq(&crtc->dev->event_lock);
	}
}

static irqreturn_t stel_irq(int irq, void *arg);

/*
 * The interrupt is held off while the card settles the display and rewrites
 * the scan it hears by, and what came meanwhile is heard after.
 */
static void stel_settle(struct stel_device *sd, const struct drm_display_mode *mode)
{
	struct stel_mode m;
	int idx;
	int r;

	if (!drm_dev_enter(&sd->drm, &idx))
		return;
	if (mode) {
		stel_timing_of(mode, &m);
		m.surface = stel_fb_surface(sd->plane.state->fb);
	}
	disable_irq(sd->irq);
	r = stel_card_settle(sd->card, mode ? &m : NULL);
	stel_irq(sd->irq, sd);
	enable_irq(sd->irq);
	if (r) {
		if (mode)
			drm_err(&sd->drm, "stel: settle to " DRM_MODE_FMT " failed: %d\n",
				DRM_MODE_ARG(mode), r);
		else
			drm_err(&sd->drm, "stel: settle off failed: %d\n", r);
	}
	drm_dev_exit(idx);
}

static void stel_crtc_atomic_enable(struct drm_crtc *crtc, struct drm_atomic_commit *state)
{
	struct drm_crtc_state *cs = drm_atomic_get_new_crtc_state(state, crtc);
	struct stel_device *sd = to_sd(crtc->dev);

	stel_settle(sd, &cs->mode);
	drm_crtc_vblank_on(crtc);
}

static void stel_crtc_atomic_disable(struct drm_crtc *crtc, struct drm_atomic_commit *state)
{
	struct drm_crtc_state *cs = drm_atomic_get_new_crtc_state(state, crtc);
	struct stel_device *sd = to_sd(crtc->dev);

	drm_crtc_vblank_off(crtc);
	if (cs->active)
		return;
	stel_settle(sd, NULL);
	/* Planes are flushed only on an active crtc, so its event is told here. */
	if (cs->event) {
		spin_lock_irq(&crtc->dev->event_lock);
		drm_crtc_send_vblank_event(crtc, cs->event);
		spin_unlock_irq(&crtc->dev->event_lock);
		cs->event = NULL;
	}
}

static int stel_crtc_watch_blanks(struct drm_crtc *crtc, bool on)
{
	struct stel_device *sd = to_sd(crtc->dev);
	unsigned long flags;
	int r;

	spin_lock_irqsave(&sd->blank_lock, flags);
	r = stel_card_watch_blanks(sd->card, on);
	spin_unlock_irqrestore(&sd->blank_lock, flags);
	return r;
}

static int stel_crtc_enable_vblank(struct drm_crtc *crtc)
{
	return stel_crtc_watch_blanks(crtc, true);
}

static void stel_crtc_disable_vblank(struct drm_crtc *crtc)
{
	stel_crtc_watch_blanks(crtc, false);
}

static u32 stel_crtc_get_vblank_counter(struct drm_crtc *crtc)
{
	return stel_card_blanks(to_sd(crtc->dev)->card);
}

static bool stel_crtc_get_scanout_position(struct drm_crtc *crtc, bool in_vblank_irq, int *vpos,
					   int *hpos, ktime_t *stime, ktime_t *etime,
					   const struct drm_display_mode *mode)
{
	u32 line, pixel;
	int r;

	if (stime)
		*stime = ktime_get();
	r = stel_card_position(to_sd(crtc->dev)->card, &line, &pixel);
	if (etime)
		*etime = ktime_get();
	if (r)
		return false;
	/* drm counts a line of the blank down to the first one shown. */
	*vpos = line < mode->crtc_vdisplay ? (int)line : (int)line - mode->crtc_vtotal;
	*hpos = pixel;
	return true;
}

static const char *const stel_crc_sources[] = {"auto"};

static const char *const *stel_crtc_get_crc_sources(struct drm_crtc *crtc, size_t *count)
{
	*count = ARRAY_SIZE(stel_crc_sources);
	return stel_crc_sources;
}

static int stel_crtc_verify_crc_source(struct drm_crtc *crtc, const char *source, size_t *count)
{
	if (source && strcmp(source, stel_crc_sources[0]))
		return -EINVAL;
	*count = 3;
	return 0;
}

/*
 * A blank is watched for as long as frames are summed: each tells of the
 * frame before it. drm may ask for no source without having asked for one.
 */
static int stel_crtc_set_crc_source(struct drm_crtc *crtc, const char *source)
{
	struct stel_device *sd = to_sd(crtc->dev);
	size_t count;
	int r;

	r = stel_crtc_verify_crc_source(crtc, source, &count);
	if (r || !source == !sd->summing)
		return r;
	if (source) {
		r = drm_crtc_vblank_get(crtc);
		if (r)
			return r;
		r = stel_card_watch_crc(sd->card, true);
		if (r) {
			drm_crtc_vblank_put(crtc);
			return r;
		}
	}
	spin_lock_irq(&sd->blank_lock);
	sd->crc_wait = source ? STEL_CRC_WAIT : -1;
	spin_unlock_irq(&sd->blank_lock);
	if (!source) {
		stel_card_watch_crc(sd->card, false);
		drm_crtc_vblank_put(crtc);
	}
	sd->summing = source;
	return 0;
}

static const struct drm_crtc_helper_funcs stel_crtc_helper_funcs = {
	.mode_valid = stel_crtc_mode_valid,
	.atomic_check = stel_crtc_atomic_check,
	.atomic_flush = stel_crtc_atomic_flush,
	.atomic_enable = stel_crtc_atomic_enable,
	.atomic_disable = stel_crtc_atomic_disable,
	.get_scanout_position = stel_crtc_get_scanout_position,
};

static const struct drm_crtc_funcs stel_crtc_funcs = {
	.atomic_create_state = drm_atomic_helper_crtc_create_state,
	.destroy = drm_crtc_cleanup,
	.set_config = drm_atomic_helper_set_config,
	.page_flip = drm_atomic_helper_page_flip,
	.atomic_duplicate_state = drm_atomic_helper_crtc_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_crtc_destroy_state,
	.enable_vblank = stel_crtc_enable_vblank,
	.disable_vblank = stel_crtc_disable_vblank,
	.get_vblank_counter = stel_crtc_get_vblank_counter,
	.get_vblank_timestamp = drm_crtc_vblank_helper_get_vblank_timestamp,
	.set_crc_source = stel_crtc_set_crc_source,
	.verify_crc_source = stel_crtc_verify_crc_source,
	.get_crc_sources = stel_crtc_get_crc_sources,
};

#define STEL_EDID_BYTES (256 * EDID_LENGTH)

static int stel_connector_get_modes(struct drm_connector *connector)
{
	struct stel_device *sd = to_sd(connector->dev);
	const struct drm_edid *edid = NULL;
	int count, n;
	u8 *buf;

	buf = kvmalloc(STEL_EDID_BYTES, GFP_KERNEL);
	n = buf ? stel_card_edid(sd->card, buf, STEL_EDID_BYTES) : -ENOMEM;
	if (n > 0)
		edid = drm_edid_alloc(buf, n);
	else
		drm_warn(&sd->drm, "stel: the monitor's edid unread: %d\n", n);
	kvfree(buf);
	drm_edid_connector_update(connector, edid);
	count = drm_edid_connector_add_modes(connector);
	drm_edid_free(edid);
	return count;
}

static enum drm_mode_status stel_connector_mode_valid(struct drm_connector *connector,
						      const struct drm_display_mode *mode)
{
	return stel_mode_valid(to_sd(connector->dev), mode);
}

static const struct drm_connector_helper_funcs stel_connector_helper_funcs = {
	.get_modes = stel_connector_get_modes,
	.mode_valid = stel_connector_mode_valid,
};

static enum drm_connector_status stel_connector_detect(struct drm_connector *connector, bool force)
{
	int r = stel_card_plugged(to_sd(connector->dev)->card);

	if (r < 0)
		return connector_status_unknown;
	return r ? connector_status_connected : connector_status_disconnected;
}

static void stel_plug_work_fn(struct work_struct *work)
{
	struct stel_device *sd = container_of(work, struct stel_device, plug_work);

	drm_connector_helper_hpd_irq_event(&sd->connector);
}

static void stel_pulse_work_fn(struct work_struct *work)
{
	struct stel_device *sd = container_of(work, struct stel_device, pulse_work);

	drm_modeset_lock_all(&sd->drm);
	if (sd->crtc.state && sd->crtc.state->active)
		stel_settle(sd, &sd->crtc.state->mode);
	drm_modeset_unlock_all(&sd->drm);
}

static const struct drm_encoder_funcs stel_encoder_funcs = {
	.destroy = drm_encoder_cleanup,
};

static const struct drm_connector_funcs stel_connector_funcs = {
	.detect = stel_connector_detect,
	.fill_modes = drm_helper_probe_single_connector_modes,
	.destroy = drm_connector_cleanup,
	.reset = drm_atomic_helper_connector_reset,
	.atomic_duplicate_state = drm_atomic_helper_connector_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_connector_destroy_state,
};

/* Turn the pipe off, leaving no client's framebuffer on it. */
static int stel_darken(struct stel_device *sd)
{
	struct drm_device *dev = &sd->drm;
	struct drm_modeset_acquire_ctx ctx;
	int r;

	DRM_MODESET_LOCK_ALL_BEGIN(dev, ctx, 0, r);
	r = drm_atomic_helper_disable_all(dev, &ctx);
	DRM_MODESET_LOCK_ALL_END(dev, ctx, r);
	return r;
}

static int stel_kms_init(struct stel_device *sd)
{
	struct drm_device *dev = &sd->drm;
	int r;

	r = drmm_mode_config_init(dev);
	if (r)
		return r;
	dev->mode_config.funcs = &stel_mode_config_funcs;
	dev->mode_config.helper_private = &stel_mode_config_helper_funcs;
	/*
	 * The largest framebuffer also bounds the modes a connector lists, so
	 * it reaches the mode's size.
	 */
	dev->mode_config.max_width = stel_max_side;
	dev->mode_config.max_height = stel_max_side;
	dev->mode_config.cursor_width = stel_cursor_side;
	dev->mode_config.cursor_height = stel_cursor_side;
	dev->mode_config.preferred_depth = 24;

	r = drm_universal_plane_init(dev, &sd->plane, 1, &stel_plane_funcs, stel_formats,
				     stel_format_count, stel_modifiers, DRM_PLANE_TYPE_PRIMARY,
				     NULL);
	if (r)
		return r;
	drm_plane_helper_add(&sd->plane, &stel_plane_helper_funcs);
	/* Over nothing but black, the two show the same. */
	r = drm_plane_create_blend_mode_property(&sd->plane, BIT(DRM_MODE_BLEND_PIXEL_NONE) |
								     BIT(DRM_MODE_BLEND_PREMULTI));
	if (r)
		return r;
	r = drm_universal_plane_init(dev, &sd->cursor, 1, &stel_plane_funcs, stel_cursor_formats,
				     ARRAY_SIZE(stel_cursor_formats), stel_modifiers,
				     DRM_PLANE_TYPE_CURSOR, NULL);
	if (r)
		return r;
	drm_plane_helper_add(&sd->cursor, &stel_cursor_helper_funcs);
	r = drm_plane_create_blend_mode_property(&sd->cursor, BIT(DRM_MODE_BLEND_PREMULTI));
	if (r)
		return r;
	r = drm_crtc_init_with_planes(dev, &sd->crtc, &sd->plane, &sd->cursor, &stel_crtc_funcs,
				      NULL);
	if (r)
		return r;
	drm_crtc_helper_add(&sd->crtc, &stel_crtc_helper_funcs);
	r = drm_encoder_init(dev, &sd->encoder, &stel_encoder_funcs, DRM_MODE_ENCODER_TMDS, NULL);
	if (r)
		return r;
	sd->encoder.possible_crtcs = 1;
	r = drm_connector_init(dev, &sd->connector, &stel_connector_funcs,
			       DRM_MODE_CONNECTOR_DisplayPort);
	if (r)
		return r;
	drm_connector_helper_add(&sd->connector, &stel_connector_helper_funcs);
	sd->connector.polled = DRM_CONNECTOR_POLL_HPD;
	r = drm_connector_attach_encoder(&sd->connector, &sd->encoder);
	if (r)
		return r;
	/*
	 * The card counts its blanks and says where its scan is, so a blank
	 * unwatched is counted and timed all the same, and none is watched
	 * for longer than something waits on one.
	 */
	dev->vblank_disable_immediate = true;
	dev->max_vblank_count = stel_blanks - 1;
	r = drm_vblank_init(dev, 1);
	if (r)
		return r;
	WRITE_ONCE(sd->scans, true);
	drm_mode_config_reset(dev);
	return 0;
}

/*
 * When the last file closes, the pipe shows the console, or goes dark with
 * none: a client that closed its framebuffers and left one on the pipe
 * would otherwise hold it, and its blocks, until unload.
 */
/* drm exports these to its clients, and declares them only in its own headers. */
bool drm_master_internal_acquire(struct drm_device *dev);
void drm_master_internal_release(struct drm_device *dev);

static int stel_client_restore(struct drm_client_dev *client, bool force)
{
	int r;

	if (client->dev->fb_helper && client->dev->fb_helper->fb)
		return -EAGAIN;
	if (!drm_master_internal_acquire(client->dev))
		return -EBUSY;
	r = stel_darken(to_sd(client->dev));
	drm_master_internal_release(client->dev);
	return r;
}

/* The client lives in the device, which drm frees with its last reference. */
static void stel_client_unregister(struct drm_client_dev *client)
{
	drm_client_release(client);
}

static const struct drm_client_funcs stel_client_funcs = {
	.owner = THIS_MODULE,
	.restore = stel_client_restore,
	.unregister = stel_client_unregister,
};

#ifdef CONFIG_DRM_FBDEV_EMULATION
static int stel_fbdev_dirty(struct drm_fb_helper *helper, struct drm_clip_rect *clip)
{
	struct stel_device *sd = to_sd(helper->dev);
	struct drm_framebuffer *fb = helper->fb;
	u32 pitch = fb->pitches[0];
	u32 cpp = fb->format->cpp[0];
	size_t at, len;
	const u8 *src;
	u8 __iomem *dst;
	int idx;
	u32 y;

	if (clip->x1 >= clip->x2 || clip->y1 >= clip->y2 || !drm_dev_enter(helper->dev, &idx))
		return 0;
	at = (size_t)clip->y1 * pitch + clip->x1 * cpp;
	len = (size_t)(clip->x2 - clip->x1) * cpp;
	src = (const u8 *)helper->info->screen_buffer + at;
	down_read(&sd->reset_rw);
	if (!stel_fb_stale(fb)) {
		dst = sd->bars.vram + stel_fb_vram(fb) + at;
		for (y = clip->y1; y < clip->y2; y++, src += pitch, dst += pitch)
			memcpy_toio(dst, src, len);
		stel_card_flush_hdp(sd->card);
	}
	up_read(&sd->reset_rw);
	drm_dev_exit(idx);
	return 0;
}

static const struct drm_fb_helper_funcs stel_fbdev_helper_funcs = {
	.fb_dirty = stel_fbdev_dirty,
};

/* No owner, which fbcon would pin: only an open file holds stel loaded. */
static int stel_fbdev_open(struct fb_info *info, int user)
{
	if (user && !try_module_get(THIS_MODULE))
		return -ENODEV;
	return 0;
}

static int stel_fbdev_release(struct fb_info *info, int user)
{
	if (user)
		module_put(THIS_MODULE);
	return 0;
}

FB_GEN_DEFAULT_DEFERRED_SYSMEM_OPS(stel_fbdev, drm_fb_helper_damage_range,
				   drm_fb_helper_damage_area);

static void stel_fbdev_destroy(struct fb_info *info)
{
	struct drm_fb_helper *helper = info->par;
	void *shadow = info->screen_buffer;

	if (!helper->dev)
		return;
	fb_deferred_io_cleanup(info);
	drm_fb_helper_fini(helper);
	vfree(shadow);
	drm_client_buffer_delete(helper->buffer);
	drm_client_release(&helper->client);
}

static const struct fb_ops stel_fbdev_ops = {
	.fb_open = stel_fbdev_open,
	.fb_release = stel_fbdev_release,
	FB_DEFAULT_DEFERRED_OPS(stel_fbdev),
	DRM_FB_HELPER_DEFAULT_OPS,
	.fb_destroy = stel_fbdev_destroy,
};

static int stel_fbdev_probe(struct drm_fb_helper *helper, struct drm_fb_helper_surface_size *sizes)
{
	struct fb_info *info = helper->info;
	u32 format =
		drm_driver_legacy_fb_format(helper->dev, sizes->surface_bpp, sizes->surface_depth);
	struct drm_client_buffer *buffer = drm_client_buffer_create_dumb(
		&helper->client, sizes->surface_width, sizes->surface_height, format);
	size_t size;
	void *shadow;
	int r;

	if (IS_ERR(buffer))
		return PTR_ERR(buffer);
	size = (size_t)buffer->fb->pitches[0] * buffer->fb->height;
	shadow = vzalloc(size);
	if (!shadow) {
		drm_client_buffer_delete(buffer);
		return -ENOMEM;
	}
	helper->funcs = &stel_fbdev_helper_funcs;
	helper->buffer = buffer;
	helper->fb = buffer->fb;
	drm_fb_helper_fill_info(info, helper, sizes);
	info->fbops = &stel_fbdev_ops;
	info->flags |= FBINFO_VIRTFB | FBINFO_READS_FAST;
	info->screen_buffer = shadow;
	info->fix.smem_len = size;
	helper->fbdefio.delay = HZ / 20;
	helper->fbdefio.deferred_io = drm_fb_helper_deferred_io;
	info->fbdefio = &helper->fbdefio;
	r = fb_deferred_io_init(info);
	if (r) {
		vfree(shadow);
		helper->fb = NULL;
		helper->buffer = NULL;
		drm_client_buffer_delete(buffer);
	}
	return r;
}

static void stel_fbdev_reback(struct stel_device *sd)
{
	struct drm_fb_helper *helper = sd->drm.fb_helper;
	struct drm_framebuffer *fb = helper ? helper->fb : NULL;
	struct stel_bo *bo;

	if (!fb)
		return;
	bo = to_bo(fb->obj[0]);
	down_write(&sd->reset_rw);
	if (stel_blocks_alloc(sd->card, bo->vram.blocks, bo->vram.count, true, &bo->vram.gen))
		bo->vram.gen = 0;
	up_write(&sd->reset_rw);
	stel_fbdev_dirty(helper, &(struct drm_clip_rect){.x2 = fb->width, .y2 = fb->height});
}
#else
static void stel_fbdev_reback(struct stel_device *sd)
{
}
#endif

/* Also runs at once if registering it fails, while the card is still up. */
static void stel_card_release(struct drm_device *dev, void *card)
{
	struct stel_device *sd = to_sd(dev);

	if (stel_card_shut_down(card))
		stel_retire_drain(sd, U64_MAX);
	stel_card_free(card);
}

/* Also called with the interrupt disabled, from where interrupts are on. */
static irqreturn_t stel_irq(int irq, void *arg)
{
	struct stel_device *sd = arg;
	unsigned long flags;
	bool summed = false;
	u32 sums[3];
	u32 seen;

	spin_lock_irqsave(&sd->blank_lock, flags);
	seen = stel_card_irq(sd->card);
	/* The frame before this blank is summed by now, and the next not yet begun. */
	if (seen & STEL_IRQ_BLANK && sd->crc_wait >= 0) {
		if (sd->crc_wait)
			sd->crc_wait--;
		else
			summed = !stel_card_crc(sd->card, sums);
	}
	spin_unlock_irqrestore(&sd->blank_lock, flags);
	if (seen & STEL_IRQ_FENCE)
		stel_wake(sd);
	/* A ring that lost entries tells of blanks and flips whatever it held. */
	if (READ_ONCE(sd->scans)) {
		if (seen & STEL_IRQ_BLANK)
			drm_crtc_handle_vblank(&sd->crtc);
		if (summed)
			drm_crtc_add_crc_entry(&sd->crtc, true,
					       drm_crtc_accurate_vblank_count(&sd->crtc), sums);
		if (seen & STEL_IRQ_FLIP)
			stel_flipped(sd);
		if (seen & STEL_IRQ_PLUG)
			schedule_work(&sd->plug_work);
		if (seen & STEL_IRQ_PULSE)
			schedule_work(&sd->pulse_work);
	}
	if (seen & STEL_IRQ_VIDEO)
		schedule_work(&sd->video_work);
	/* A client's fault ends its queues, and only the card's own the card. */
	if (seen & STEL_IRQ_FAULT) {
		if (stel_card_faulting(sd->card))
			schedule_work(&sd->reset_work);
		else
			mod_delayed_work(system_percpu_wq, &sd->watch_work, 0);
	}
	return seen ? IRQ_HANDLED : IRQ_NONE;
}

static void stel_reset_work_fn(struct work_struct *work)
{
	struct stel_device *sd = container_of(work, struct stel_device, reset_work);
	struct drm_file *file;
	bool reset_ok = false;
	u64 retired;
	int idx;
	int r;

	if (!drm_dev_enter(&sd->drm, &idx))
		return;
	disable_irq(sd->irq);
	retired = stel_card_begin_reset(sd->card);
	if (!retired) {
		enable_irq(sd->irq);
		drm_dev_exit(idx);
		return;
	}
	/* Wait out every cpu write that saw the generation just ended. */
	down_write(&sd->reset_rw);
	up_write(&sd->reset_rw);
	mutex_lock(&sd->drm.filelist_mutex);
	list_for_each_entry(file, &sd->drm.filelist, lhead)
		stel_open_note_end(sd->card, to_file(file)->open);
	mutex_unlock(&sd->drm.filelist_mutex);
	stel_wake(sd);
	/*
	 * The reset will leave nothing lit: the pipe takes no flip a commit
	 * may be waiting on, and no blank is counted after the last the card
	 * can still tell of.
	 */
	stel_flipped(sd);
	drm_crtc_vblank_off(&sd->crtc);
	/* No cpu may reach the card's memory as it shuts down, nor fresh blocks after. */
	unmap_mapping_range(sd->drm.anon_inode->i_mapping, 0, 0, 1);

	r = stel_card_finish_reset(sd->card, &reset_ok);
	if (reset_ok)
		stel_retire_drain(sd, retired);
	if (r) {
		drm_err(&sd->drm, "stel: mode1 recovery failed (%d)\n", r);
	} else {
		/* Drain what bring-up raised and rearm the msi before enabling. */
		stel_irq(sd->irq, sd);
		drm_info(&sd->drm, "stel: mode1 recovery complete\n");
	}
	enable_irq(sd->irq);
	stel_wake(sd);
	/* kms still thinks the pipe lit; say it is dark and let clients relight it. */
	if (!r) {
		stel_fbdev_reback(sd);
		stel_darken(sd);
		drm_kms_helper_hotplug_event(&sd->drm);
	}
	drm_dev_exit(idx);
}

static int stel_debugfs_state(struct seq_file *m, void *data)
{
	struct drm_debugfs_entry *entry = m->private;
	struct stel_device *sd = to_sd(entry->dev);
	struct drm_file *file;

	stel_card_show(sd->card, m);
	mutex_lock(&sd->drm.filelist_mutex);
	list_for_each_entry(file, &sd->drm.filelist, lhead)
		stel_open_show(sd->card, to_file(file)->open, m);
	mutex_unlock(&sd->drm.filelist_mutex);
	return 0;
}

static int stel_debugfs_last_end(struct seq_file *m, void *data)
{
	struct drm_debugfs_entry *entry = m->private;

	stel_card_show_last_end(to_sd(entry->dev)->card, m);
	return 0;
}

static ssize_t stel_debugfs_reset(struct file *file, const char __user *buf, size_t len, loff_t *at)
{
	struct stel_device *sd = file->private_data;
	int idx;

	if (!drm_dev_enter(&sd->drm, &idx))
		return -ENODEV;
	stel_card_fault(sd->card);
	stel_glue_schedule_reset(&sd->drm);
	drm_dev_exit(idx);
	return len;
}

static const struct file_operations stel_reset_fops = {
	.owner = THIS_MODULE,
	.open = simple_open,
	.write = stel_debugfs_reset,
};

static s64 stel_sensed_at(const struct stel_sensed *now, size_t at)
{
	return *(const s64 *)((const u8 *)now + at);
}

static ssize_t stel_sensed_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct stel_device *sd = dev_get_drvdata(dev);
	struct stel_sensed now;
	int r = stel_card_sense(sd->card, &now);

	return r
		       ?: sysfs_emit(buf, "%lld\n",
				     stel_sensed_at(&now, to_sensor_dev_attr(attr)->index));
}

/* Named as amdgpu names them, for the tools that read those. */
static SENSOR_DEVICE_ATTR_RO(gpu_busy_percent, stel_sensed,
			     offsetof(struct stel_sensed, gfx_busy_percent));
static SENSOR_DEVICE_ATTR_RO(mem_info_vram_total, stel_sensed,
			     offsetof(struct stel_sensed, vram_total));
static SENSOR_DEVICE_ATTR_RO(mem_info_vram_used, stel_sensed,
			     offsetof(struct stel_sensed, vram_used));

static struct attribute *stel_attrs[] = {
	&sensor_dev_attr_gpu_busy_percent.dev_attr.attr,
	&sensor_dev_attr_mem_info_vram_total.dev_attr.attr,
	&sensor_dev_attr_mem_info_vram_used.dev_attr.attr,
	NULL,
};
ATTRIBUTE_GROUPS(stel);

/* hwmon has no type for a clock, only the names its files go by. */
static SENSOR_DEVICE_ATTR_RO(freq1_input, stel_sensed, offsetof(struct stel_sensed, gfx_hz));
static SENSOR_DEVICE_ATTR_RO(freq2_input, stel_sensed, offsetof(struct stel_sensed, memory_hz));
static DEVICE_STRING_ATTR_RO(freq1_label, 0444, "sclk");
static DEVICE_STRING_ATTR_RO(freq2_label, 0444, "mclk");

static struct attribute *stel_clock_attrs[] = {
	&sensor_dev_attr_freq1_input.dev_attr.attr,
	&dev_attr_freq1_label.attr.attr,
	&sensor_dev_attr_freq2_input.dev_attr.attr,
	&dev_attr_freq2_label.attr.attr,
	NULL,
};
ATTRIBUTE_GROUPS(stel_clock);

static const struct stel_sensor {
	enum hwmon_sensor_types type;
	int channel;
	size_t at;
	const char *label;
} stel_sensors[] = {
	{hwmon_power, 0, offsetof(struct stel_sensed, socket_uw), "PPT"},
	{hwmon_energy, 0, offsetof(struct stel_sensed, energy_uj)},
	{hwmon_temp, 0, offsetof(struct stel_sensed, edge_mc), "edge"},
	{hwmon_temp, 1, offsetof(struct stel_sensed, hotspot_mc), "junction"},
	{hwmon_temp, 2, offsetof(struct stel_sensed, memory_mc), "mem"},
	{hwmon_fan, 0, offsetof(struct stel_sensed, fan_rpm)},
	{hwmon_in, 0, offsetof(struct stel_sensed, gfx_mv), "vddgfx"},
};

static const struct hwmon_channel_info *const stel_channels[] = {
	HWMON_CHANNEL_INFO(power, HWMON_P_AVERAGE | HWMON_P_LABEL),
	HWMON_CHANNEL_INFO(energy, HWMON_E_INPUT),
	HWMON_CHANNEL_INFO(temp, HWMON_T_INPUT | HWMON_T_LABEL, HWMON_T_INPUT | HWMON_T_LABEL,
			   HWMON_T_INPUT | HWMON_T_LABEL),
	HWMON_CHANNEL_INFO(fan, HWMON_F_INPUT),
	HWMON_CHANNEL_INFO(in, HWMON_I_INPUT | HWMON_I_LABEL),
	NULL,
};

static const struct stel_sensor *stel_sensor_of(enum hwmon_sensor_types type, int channel)
{
	const struct stel_sensor *s = stel_sensors;

	while (s->type != type || s->channel != channel)
		s++;
	return s;
}

static umode_t stel_sensor_visible(const void *data, enum hwmon_sensor_types type, u32 attr,
				   int channel)
{
	const struct stel_device *sd = data;

	return type != hwmon_energy || stel_card_counts_energy(sd->card) ? 0444 : 0;
}

static int stel_sensor_read(struct device *dev, enum hwmon_sensor_types type, u32 attr, int channel,
			    long *val)
{
	struct stel_device *sd = dev_get_drvdata(dev);
	struct stel_sensed now;
	int r = stel_card_sense(sd->card, &now);

	if (r)
		return r;
	*val = stel_sensed_at(&now, stel_sensor_of(type, channel)->at);
	return 0;
}

static int stel_sensor_label(struct device *dev, enum hwmon_sensor_types type, u32 attr,
			     int channel, const char **label)
{
	*label = stel_sensor_of(type, channel)->label;
	return 0;
}

static const struct hwmon_ops stel_hwmon_ops = {
	.is_visible = stel_sensor_visible,
	.read = stel_sensor_read,
	.read_string = stel_sensor_label,
};

static const struct hwmon_chip_info stel_chip = {
	.ops = &stel_hwmon_ops,
	.info = stel_channels,
};

static void stel_energy_work_fn(struct work_struct *work)
{
	struct stel_device *sd =
		container_of(to_delayed_work(work), struct stel_device, energy_work);
	struct stel_sensed now;

	/* One the card refuses is made up by the next. */
	stel_card_sense(sd->card, &now);
	queue_delayed_work(system_power_efficient_wq, &sd->energy_work,
			   round_jiffies_relative(stel_energy_tick_s * HZ));
}

static void stel_watch_power(struct stel_device *sd)
{
	struct device *dev = sd->drm.dev;
	struct device *chip = devm_hwmon_device_register_with_info(dev, "stel", sd, &stel_chip,
								   stel_clock_groups);

	if (IS_ERR(chip))
		drm_warn(&sd->drm, "stel: no sensors: %pe\n", chip);
	else if (stel_card_counts_energy(sd->card) &&
		 !devm_delayed_work_autocancel(dev, &sd->energy_work, stel_energy_work_fn))
		queue_delayed_work(system_power_efficient_wq, &sd->energy_work, 0);
}

static int stel_map_bars(struct pci_dev *pdev, struct stel_bars *b)
{
	b->vram_len = pci_resource_len(pdev, 0);
	b->vram_bus = pci_resource_start(pdev, 0);
	/* Write-combined, as every process maps it; write_barrier drains it. */
	b->vram = devm_ioremap_wc(&pdev->dev, b->vram_bus, b->vram_len);
	b->doorbells = pcim_iomap(pdev, 2, 0);
	b->regs = pcim_iomap(pdev, 5, 0);
	if (!b->vram || !b->doorbells || !b->regs)
		return -ENOMEM;
	b->doorbells_len = pci_resource_len(pdev, 2);
	b->doorbells_bus = pci_resource_start(pdev, 2);
	b->regs_len = pci_resource_len(pdev, 5);
	return 0;
}

/*
 * Work can queue other work, so it is refused and not only cancelled. The
 * interrupt goes last, since a reset under way still masks it.
 */
static void stel_quiet(struct stel_device *sd)
{
	disable_work_sync(&sd->reset_work);
	disable_work_sync(&sd->video_work);
	disable_work_sync(&sd->plug_work);
	disable_work_sync(&sd->pulse_work);
	disable_delayed_work_sync(&sd->watch_work);
	free_irq(sd->irq, sd);
}

static uint host_mib;
module_param(host_mib, uint, 0444);
MODULE_PARM_DESC(host_mib, "host memory the card may pin, in MiB; 0 is half of RAM");

static int stel_probe(struct pci_dev *pdev, const struct pci_device_id *id)
{
	struct stel_device *sd;
	int r;

	/* simpledrm holds the firmware's framebuffer; the pipe stays lit. */
	r = aperture_remove_conflicting_pci_devices(pdev, stel_driver.name);
	if (r)
		return r;
	r = pcim_enable_device(pdev);
	if (r)
		return r;
	pci_set_master(pdev);
	r = dma_set_mask_and_coherent(&pdev->dev, DMA_BIT_MASK(44));
	if (r)
		return r;
	dma_set_max_seg_size(&pdev->dev, UINT_MAX);
	r = pcim_request_all_regions(pdev, stel_driver.name);
	if (r)
		return r;

	stel_driver.num_ioctls = stel_num_ioctls;
	stel_driver.major = stel_abi_major;
	stel_driver.minor = stel_abi_minor;
	sd = devm_drm_dev_alloc(&pdev->dev, &stel_driver, struct stel_device, drm);
	if (IS_ERR(sd))
		return PTR_ERR(sd);
	init_waitqueue_head(&sd->fence_wq);
	atomic64_set(&sd->turns, 0);
	spin_lock_init(&sd->points_lock);
	spin_lock_init(&sd->blank_lock);
	spin_lock_init(&sd->retire_lock);
	spin_lock_init(&sd->maps_lock);
	INIT_LIST_HEAD(&sd->files);
	init_rwsem(&sd->reset_rw);
	INIT_LIST_HEAD(&sd->retiring_bos);
	{
		u64 ram = (u64)totalram_pages() * PAGE_SIZE;
		u64 host_cap =
			min3(host_mib ? (u64)host_mib << 20 : ram / 2, ram, stel_va_window_bytes);

		if (host_cap >= stel_block_bytes)
			host_cap &= ~(stel_block_bytes - 1);
		sd->host_limit_pages = host_cap >> PAGE_SHIFT;
		atomic64_set(&sd->host_used_pages, 0);
	}
	sd->crc_wait = -1;
	INIT_LIST_HEAD(&sd->pending);
	INIT_WORK(&sd->reset_work, stel_reset_work_fn);
	INIT_DELAYED_WORK(&sd->watch_work, stel_watch_work_fn);
	INIT_WORK(&sd->video_work, stel_video_work_fn);
	INIT_WORK(&sd->plug_work, stel_plug_work_fn);
	INIT_WORK(&sd->pulse_work, stel_pulse_work_fn);
	r = stel_map_bars(pdev, &sd->bars);
	if (r)
		return r;
	pci_set_drvdata(pdev, sd);

	sd->card = stel_card_bring_up(pdev, &sd->drm, &sd->bars);
	if (!sd->card)
		return -EIO;
	/* Files may outlive the card's hardware; its memory goes with the last. */
	r = drmm_add_action_or_reset(&sd->drm, stel_card_release, sd->card);
	if (r)
		return r;

	r = pci_alloc_irq_vectors(pdev, 1, 1, PCI_IRQ_MSI);
	if (r < 0)
		goto err_card;
	sd->irq = pci_irq_vector(pdev, 0);
	r = request_irq(sd->irq, stel_irq, 0, stel_driver.name, sd);
	if (r)
		goto err_vectors;
	/*
	 * Bring-up enabled the ring before any handler existed; drain what it
	 * raised then, which also rearms the msi. Never beside the handler.
	 */
	disable_irq(sd->irq);
	stel_irq(sd->irq, sd);
	enable_irq(sd->irq);

	r = stel_kms_init(sd);
	if (r)
		goto err_irq;
	drm_debugfs_add_file(&sd->drm, "stel_state", stel_debugfs_state, NULL);
	drm_debugfs_add_file(&sd->drm, "stel_last_end", stel_debugfs_last_end, NULL);
	debugfs_create_file("stel_reset", 0200, sd->drm.debugfs_root, sd, &stel_reset_fops);
	r = drm_dev_register(&sd->drm, 0);
	if (r)
		goto err_irq;
	r = drm_client_init(&sd->drm, &sd->client, "stel", &stel_client_funcs);
	if (r) {
		drm_dev_unregister(&sd->drm);
		goto err_irq;
	}
	drm_client_register(&sd->client);
	drm_client_setup(&sd->drm, NULL);
	stel_watch_power(sd);
	drm_info(&sd->drm, "stel: card up\n");
	return 0;

err_irq:
	stel_quiet(sd);
err_vectors:
	pci_free_irq_vectors(pdev);
err_card:
	stel_card_shut_down(sd->card);
	return r;
}

static bool handoff;
module_param(handoff, bool, 0644);
MODULE_PARM_DESC(handoff, "hand the card off on remove, without a reset");

static void stel_remove(struct pci_dev *pdev)
{
	struct stel_device *sd = pci_get_drvdata(pdev);
	const bool warm = READ_ONCE(handoff);

	drm_dev_unplug(&sd->drm);
	stel_wake(sd);
	stel_quiet(sd);
	if (!warm)
		drm_atomic_helper_shutdown(&sd->drm);
	pci_free_irq_vectors(pdev);
	if (warm ? stel_card_hand_off(sd->card) : stel_card_shut_down(sd->card))
		stel_retire_drain(sd, U64_MAX);
	drm_info(&sd->drm, "stel: card %s\n", warm ? "handed off" : "down");
}

/* Only the card that has been run: navi 48. */
static const struct pci_device_id stel_ids[] = {{PCI_DEVICE(PCI_VENDOR_ID_ATI, 0x7550)}, {}};
MODULE_DEVICE_TABLE(pci, stel_ids);

/*
 * The card's state does not survive a suspend, and stel cannot yet bring it
 * back after one, so a system suspend is refused while stel holds the card.
 */
static int stel_suspend(struct device *dev)
{
	dev_err(dev, "stel: the card cannot suspend yet; unload stel to suspend\n");
	return -EBUSY;
}

static DEFINE_SIMPLE_DEV_PM_OPS(stel_pm, stel_suspend, NULL);

static void stel_shutdown(struct pci_dev *pdev)
{
	struct stel_device *sd = pci_get_drvdata(pdev);

	stel_quiet(sd);
	stel_card_halt(sd->card);
}

static struct pci_driver stel_pci_driver = {
	.name = "stel",
	.id_table = stel_ids,
	.probe = stel_probe,
	.remove = stel_remove,
	.shutdown = stel_shutdown,
	.dev_groups = stel_groups,
	.driver.pm = pm_sleep_ptr(&stel_pm),
};
module_pci_driver(stel_pci_driver);

MODULE_DESCRIPTION("stel: an amd gpu driver");
MODULE_LICENSE("Dual MIT/GPL");
MODULE_IMPORT_NS("DMA_BUF");
