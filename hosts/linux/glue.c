// SPDX-License-Identifier: MIT
/*
 * The C half of the kernel host: the kernel objects Rust has no abstraction
 * for in v7.3. The pci driver binds the card and maps its bars; the drm
 * driver (gem, modeset, atomic, render node) owns the device file, its gem
 * objects and their mappings; the interrupt wakes fence waiters; kms adopts
 * the pipe the firmware left lit. Card logic is Rust's (stel.h).
 */
#include <linux/aperture.h>
#include <linux/interrupt.h>
#include <linux/io.h>
#include <linux/mm.h>
#include <linux/module.h>
#include <linux/pci.h>
#include <linux/wait.h>
#include <linux/workqueue.h>

#include <drm/drm_atomic.h>
#include <drm/drm_atomic_helper.h>
#include <drm/drm_atomic_uapi.h>
#include <drm/drm_drv.h>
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
#include <drm/drm_simple_kms_helper.h>
#include <drm/drm_vblank.h>
#include <drm/drm_vblank_helper.h>

#include "stel.h"

struct stel_device {
	struct drm_device drm;
	struct stel_card *card;
	struct stel_bars bars;
	wait_queue_head_t fence_wq;
	struct work_struct reset_work;
	int irq;
	bool lit;
	struct stel_mode mode;
	u32 format;
	struct drm_plane plane;
	struct drm_crtc crtc;
	struct drm_encoder encoder;
	struct drm_connector connector;
};

static struct stel_device *to_sd(struct drm_device *dev)
{
	return container_of(dev, struct stel_device, drm);
}

/* Memory: whole blocks, which never move. */
struct stel_bo {
	struct drm_gem_object base;
	/* The firmware's scanout, or a leaked block: not ours to free. */
	bool borrowed;
	bool contiguous;
	/* Backing block for a queue: exposes only the 4 KiB fence page RO. */
	bool fence_only;
	/* Set on queue destroy so sleeping fence waiters wake at once. */
	bool queue_dead;
	/* Card generation whose allocator handed out `blocks`. */
	u64 gen;
	u32 count;
	u32 blocks[] __counted_by(count);
};

static struct stel_bo *to_bo(struct drm_gem_object *obj)
{
	return container_of(obj, struct stel_bo, base);
}

static void stel_bo_free(struct drm_gem_object *obj)
{
	struct stel_bo *bo = to_bo(obj);

	if (!bo->borrowed)
		stel_blocks_free(to_sd(obj->dev)->card, bo->blocks, bo->count,
				 bo->gen);
	drm_gem_object_release(obj);
	kfree(bo);
}

static int stel_bo_open(struct drm_gem_object *obj, struct drm_file *file)
{
	struct stel_bo *bo = to_bo(obj);

	return stel_open_map(to_sd(obj->dev)->card, file->driver_priv,
			     (u64)(uintptr_t)obj, bo->blocks, bo->count,
			     bo->gen);
}

static void stel_bo_close(struct drm_gem_object *obj, struct drm_file *file)
{
	if (stel_open_unmap(to_sd(obj->dev)->card, file->driver_priv,
			    (u64)(uintptr_t)obj))
		to_bo(obj)->borrowed = true;
}

static const struct file_operations stel_fops;

static int stel_bo_mmap(struct drm_gem_object *obj, struct vm_area_struct *vma)
{
	struct stel_bo *bo = to_bo(obj);
	struct drm_device *dev = obj->dev;
	struct stel_device *sd = to_sd(dev);
	u64 vram_bus = sd->bars.vram_bus;
	unsigned long len = vma->vm_end - vma->vm_start;
	int idx;
	u32 i;
	int r;

	/*
	 * Only through our own file: unplugging and reset zap those mappings,
	 * while one made through a dma-buf's file would outlive the card.
	 */
	if (vma->vm_file->f_op != &stel_fops)
		return -EINVAL;
	if (!drm_dev_enter(dev, &idx))
		return -ENODEV;
	if (stel_card_faulting(sd->card) || bo->gen != stel_card_gen(sd->card)) {
		r = -EIO;
		goto out;
	}

	if (bo->fence_only) {
		if ((vma->vm_flags & VM_WRITE) ||
		    vma->vm_pgoff - drm_vma_node_start(&obj->vma_node) != 0 ||
		    len != PAGE_SIZE) {
			r = -EINVAL;
			goto out;
		}
		vm_flags_clear(vma, VM_MAYWRITE);
		vm_flags_set(vma, VM_IO | VM_PFNMAP | VM_DONTEXPAND | VM_DONTDUMP);
		vma->vm_page_prot = pgprot_noncached(vm_get_page_prot(vma->vm_flags));
		r = io_remap_pfn_range(vma, vma->vm_start,
				       (vram_bus + (u64)bo->blocks[0] * stel_block_bytes +
					stel_off_fence) >> PAGE_SHIFT,
				       PAGE_SIZE, vma->vm_page_prot);
		goto out;
	}

	if (vma->vm_pgoff - drm_vma_node_start(&obj->vma_node) != 0 ||
	    len != (u64)bo->count * stel_block_bytes) {
		r = -EINVAL;
		goto out;
	}
	vm_flags_set(vma, VM_IO | VM_PFNMAP | VM_DONTEXPAND | VM_DONTDUMP);
	vma->vm_page_prot = pgprot_writecombine(vm_get_page_prot(vma->vm_flags));
	for (i = 0; i < bo->count; i++) {
		r = io_remap_pfn_range(vma, vma->vm_start + i * stel_block_bytes,
				       (vram_bus + (u64)bo->blocks[i] * stel_block_bytes) >> PAGE_SHIFT,
				       stel_block_bytes, vma->vm_page_prot);
		if (r)
			goto out;
	}
	r = 0;
out:
	drm_dev_exit(idx);
	return r;
}

static const struct vm_operations_struct stel_bo_vm_ops = {
	.open = drm_gem_vm_open,
	.close = drm_gem_vm_close,
};

static const struct drm_gem_object_funcs stel_bo_funcs = {
	.free = stel_bo_free,
	.open = stel_bo_open,
	.close = stel_bo_close,
	.mmap = stel_bo_mmap,
	.vm_ops = &stel_bo_vm_ops,
};

static struct stel_bo *stel_bo_new(struct stel_device *sd, u32 count,
				   size_t gem_size)
{
	struct stel_bo *bo = kzalloc(struct_size(bo, blocks, count), GFP_KERNEL);

	if (!bo)
		return NULL;
	bo->count = count;
	bo->base.funcs = &stel_bo_funcs;
	drm_gem_private_object_init(&sd->drm, &bo->base, gem_size);
	return bo;
}

/* No process sees what another left: blocks are cleared before anyone holds them. */
static void stel_blocks_zero(struct stel_device *sd, const u32 *blocks, u32 count)
{
	u32 i;

	for (i = 0; i < count; i++) {
		memset_io(sd->bars.vram + (u64)blocks[i] * stel_block_bytes, 0, stel_block_bytes);
		cond_resched();
	}
	wmb();
}

int stel_glue_bo_create(struct drm_file *file, u32 count, bool contiguous,
			u32 *handle)
{
	struct stel_device *sd = to_sd(file->minor->dev);
	struct stel_bo *bo;
	int r;

	if (count == 0 || (u64)count * stel_block_bytes > sd->bars.vram_len)
		return -ENOMEM;
	bo = stel_bo_new(sd, count, (size_t)count * stel_block_bytes);
	if (!bo)
		return -ENOMEM;
	r = stel_blocks_alloc(sd->card, bo->blocks, count, contiguous, &bo->gen);
	if (r) {
		bo->borrowed = true;
		drm_gem_object_put(&bo->base);
		return r;
	}
	stel_blocks_zero(sd, bo->blocks, count);
	bo->contiguous = contiguous;
	r = drm_gem_create_mmap_offset(&bo->base);
	if (!r)
		r = drm_gem_handle_create(file, &bo->base, handle);
	drm_gem_object_put(&bo->base);
	return r;
}

int stel_glue_fence_bo_create(struct drm_file *file, u32 *block_out,
			      u64 *map_offset, void **bo_out)
{
	struct stel_device *sd = to_sd(file->minor->dev);
	struct stel_bo *bo = stel_bo_new(sd, 1, PAGE_SIZE);
	int r;

	if (!bo)
		return -ENOMEM;
	bo->fence_only = true;
	r = stel_blocks_alloc(sd->card, bo->blocks, 1, false, &bo->gen);
	if (r) {
		bo->borrowed = true;
		drm_gem_object_put(&bo->base);
		return r;
	}
	stel_blocks_zero(sd, bo->blocks, 1);
	r = drm_gem_create_mmap_offset(&bo->base);
	if (!r)
		r = drm_vma_node_allow(&bo->base.vma_node, file);
	if (r) {
		drm_gem_object_put(&bo->base);
		return r;
	}
	*block_out = bo->blocks[0];
	*map_offset = drm_vma_node_offset_addr(&bo->base.vma_node);
	*bo_out = bo;
	return 0;
}

void stel_glue_fence_bo_get(void *bo_ptr)
{
	drm_gem_object_get(&((struct stel_bo *)bo_ptr)->base);
}

void stel_glue_fence_bo_put(void *bo_ptr)
{
	drm_gem_object_put(&((struct stel_bo *)bo_ptr)->base);
}

void stel_glue_fence_bo_release(struct drm_file *file, void *bo_ptr, bool leak)
{
	struct stel_bo *bo = bo_ptr;
	struct stel_device *sd = to_sd(bo->base.dev);

	WRITE_ONCE(bo->queue_dead, true);
	wake_up_all(&sd->fence_wq);
	drm_vma_node_revoke(&bo->base.vma_node, file);
	if (leak)
		bo->borrowed = true;
	drm_gem_object_put(&bo->base);
}

int stel_glue_bo_lookup(struct drm_file *file, u32 handle, u64 *key,
			u64 *map_offset, u32 *count)
{
	struct drm_gem_object *obj = drm_gem_object_lookup(file, handle);
	int r;

	if (!obj)
		return -ENOENT;
	r = drm_gem_create_mmap_offset(obj);
	*key = (u64)(uintptr_t)obj;
	*map_offset = drm_vma_node_offset_addr(&obj->vma_node);
	*count = to_bo(obj)->count;
	drm_gem_object_put(obj);
	return r;
}

struct stel_card *stel_glue_card(struct drm_device *dev)
{
	return to_sd(dev)->card;
}

struct stel_open *stel_glue_open(struct drm_file *file)
{
	return file->driver_priv;
}

void stel_glue_schedule_reset(struct drm_device *dev)
{
	struct stel_device *sd = to_sd(dev);

	wake_up_all(&sd->fence_wq);
	schedule_work(&sd->reset_work);
}

static bool stel_fence_word_reached(struct stel_device *sd, u64 fence_vram,
				    u64 value)
{
	bool reached;
	int idx;

	if (!drm_dev_enter(&sd->drm, &idx))
		return false;
	reached = readq(sd->bars.vram + fence_vram) >= value;
	drm_dev_exit(idx);
	return reached;
}

/* Unplug, fault/reset, or queue destruction all wake waiters immediately. */
static bool stel_wait_done(struct stel_device *sd, struct stel_bo *bo,
			   u64 fence_vram, u64 value)
{
	bool done;
	int idx;

	if (!drm_dev_enter(&sd->drm, &idx))
		return true;
	if (READ_ONCE(bo->queue_dead) ||
	    stel_card_faulting(sd->card) ||
	    bo->gen != stel_card_gen(sd->card)) {
		drm_dev_exit(idx);
		return true;
	}
	done = readq(sd->bars.vram + fence_vram) >= value;
	drm_dev_exit(idx);
	return done;
}

long stel_glue_wait(struct drm_device *dev, void *fence_bo, u64 fence_vram,
		    u64 value, u64 timeout_ns)
{
	struct stel_device *sd = to_sd(dev);
	struct stel_bo *bo = fence_bo;
	u64 jiffies_wait;
	long r;

	if (fence_vram + 8 > sd->bars.vram_len)
		return -EINVAL;
	if (timeout_ns == 0) {
		if (drm_dev_is_unplugged(dev))
			return -ENODEV;
		if (stel_card_faulting(sd->card) ||
		    bo->gen != stel_card_gen(sd->card))
			return -EIO;
		if (stel_fence_word_reached(sd, fence_vram, value))
			return 1;
		return READ_ONCE(bo->queue_dead) ? -EINVAL : 0;
	}
	jiffies_wait = nsecs_to_jiffies64(timeout_ns);
	if (jiffies_wait == 0)
		jiffies_wait = 1;
	if (jiffies_wait > MAX_SCHEDULE_TIMEOUT)
		jiffies_wait = MAX_SCHEDULE_TIMEOUT;

	r = wait_event_interruptible_timeout(
		sd->fence_wq, stel_wait_done(sd, bo, fence_vram, value),
		(long)jiffies_wait);
	if (r == -ERESTARTSYS)
		return -ERESTARTSYS;
	if (drm_dev_is_unplugged(dev))
		return -ENODEV;
	if (stel_card_faulting(sd->card) || bo->gen != stel_card_gen(sd->card))
		return -EIO;
	if (stel_fence_word_reached(sd, fence_vram, value))
		return 1;
	if (READ_ONCE(bo->queue_dead))
		return -EINVAL;
	return r > 0 ? 1 : r;
}

static int stel_drm_open(struct drm_device *dev, struct drm_file *file)
{
	file->driver_priv = stel_open_new(to_sd(dev)->card);
	return file->driver_priv ? 0 : -ENOMEM;
}

static void stel_drm_postclose(struct drm_device *dev, struct drm_file *file)
{
	stel_open_free(to_sd(dev)->card, file->driver_priv, file);
}

/* Queues go first, so the handles closing after them suspend nothing. */
static int stel_release(struct inode *inode, struct file *filp)
{
	struct drm_file *file = filp->private_data;

	stel_open_quiesce(to_sd(file->minor->dev)->card, file->driver_priv, file);
	return drm_release(inode, filp);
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
	.fop_flags = FOP_UNSIGNED_OFFSET,
};

extern const struct drm_ioctl_desc stel_ioctls[];
extern const int stel_num_ioctls;

/* Not const: the ioctl count is Rust's, known at load. */
static struct drm_driver stel_driver = {
	.driver_features = DRIVER_GEM | DRIVER_MODESET | DRIVER_ATOMIC | DRIVER_RENDER,
	.open = stel_drm_open,
	.postclose = stel_drm_postclose,
	.ioctls = stel_ioctls,
	.fops = &stel_fops,
	.name = "stel",
	.desc = "stel: an amd gpu driver",
	.major = 1,
	.minor = 0,
};

/*
 * kms over the adopted pipe: one primary plane, one crtc, one encoder and
 * one connector, the mode fixed to the live one, linear framebuffers only.
 */
static const u64 stel_modifiers[] = { DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_MOD_INVALID };

static bool stel_bo_scanout(struct stel_bo *bo)
{
	u32 i;

	for (i = 1; i < bo->count; i++)
		if (bo->blocks[i] != bo->blocks[0] + i)
			return false;
	return true;
}

static struct drm_framebuffer *stel_fb_create(struct drm_device *dev,
					      struct drm_file *file,
					      const struct drm_format_info *info,
					      const struct drm_mode_fb_cmd2 *cmd)
{
	struct drm_framebuffer *fb;

	if (!(cmd->flags & DRM_MODE_FB_MODIFIERS) ||
	    cmd->modifier[0] != DRM_FORMAT_MOD_LINEAR)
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

static int stel_plane_atomic_check(struct drm_plane *plane,
				   struct drm_atomic_commit *state)
{
	struct drm_plane_state *ps = drm_atomic_get_new_plane_state(state, plane);
	struct drm_crtc_state *cs;
	int r;

	if (!ps->crtc)
		return 0;
	cs = drm_atomic_get_new_crtc_state(state, ps->crtc);
	r = drm_atomic_helper_check_plane_state(ps, cs, DRM_PLANE_NO_SCALING,
						DRM_PLANE_NO_SCALING, false, false);
	if (r || !ps->visible)
		return r;
	/* The pipe scans the whole surface, from wherever it starts in its blocks. */
	if (ps->src_x || ps->src_y)
		return -EINVAL;
	return 0;
}

static void stel_plane_atomic_update(struct drm_plane *plane,
				     struct drm_atomic_commit *state)
{
	struct drm_plane_state *ps = drm_atomic_get_new_plane_state(state, plane);
	struct stel_device *sd = to_sd(plane->dev);
	struct stel_bo *bo;

	if (!ps->fb || !ps->visible)
		return;
	bo = to_bo(ps->fb->obj[0]);
	stel_card_flip(sd->card, (u64)bo->blocks[0] * stel_block_bytes + ps->fb->offsets[0],
		       ps->fb->pitches[0]);
}

static const struct drm_plane_helper_funcs stel_plane_helper_funcs = {
	.atomic_check = stel_plane_atomic_check,
	.atomic_update = stel_plane_atomic_update,
};

static const struct drm_plane_funcs stel_plane_funcs = {
	.update_plane = drm_atomic_helper_update_plane,
	.disable_plane = drm_atomic_helper_disable_plane,
	.destroy = drm_plane_cleanup,
	.reset = drm_atomic_helper_plane_reset,
	.atomic_duplicate_state = drm_atomic_helper_plane_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_plane_destroy_state,
};

static void stel_fill_mode(const struct stel_mode *m, struct drm_display_mode *d)
{
	d->hdisplay = m->width;
	d->hsync_start = m->width;
	d->hsync_end = m->htotal;
	d->htotal = m->htotal;
	d->vdisplay = m->height;
	d->vsync_start = m->height;
	d->vsync_end = m->vtotal;
	d->vtotal = m->vtotal;
	d->clock = m->clock_khz;
	d->type = DRM_MODE_TYPE_DRIVER | DRM_MODE_TYPE_PREFERRED;
	drm_mode_set_name(d);
	/* The vblank timer and its timestamps read the crtc_ timings. */
	drm_mode_set_crtcinfo(d, 0);
}

static enum drm_mode_status stel_crtc_mode_valid(struct drm_crtc *crtc,
						 const struct drm_display_mode *mode)
{
	struct drm_display_mode live = {};

	stel_fill_mode(&to_sd(crtc->dev)->mode, &live);
	return drm_mode_match(&live, mode, DRM_MODE_MATCH_TIMINGS) ? MODE_OK : MODE_BAD;
}

/* The pipe is never reprogrammed: a modeset must ask for what it already is. */
static int stel_crtc_atomic_check(struct drm_crtc *crtc,
				  struct drm_atomic_commit *state)
{
	struct drm_crtc_state *cs = drm_atomic_get_new_crtc_state(state, crtc);

	if (cs->enable && stel_crtc_mode_valid(crtc, &cs->mode) != MODE_OK)
		return -EINVAL;
	if (!cs->active && cs->enable)
		return -EINVAL;
	return 0;
}

static const struct drm_crtc_helper_funcs stel_crtc_helper_funcs = {
	.mode_valid = stel_crtc_mode_valid,
	.atomic_check = stel_crtc_atomic_check,
	DRM_CRTC_HELPER_VBLANK_FUNCS,
};

static const struct drm_crtc_funcs stel_crtc_funcs = {
	.reset = drm_atomic_helper_crtc_reset,
	.destroy = drm_crtc_cleanup,
	.set_config = drm_atomic_helper_set_config,
	.page_flip = drm_atomic_helper_page_flip,
	.atomic_duplicate_state = drm_atomic_helper_crtc_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_crtc_destroy_state,
	DRM_CRTC_VBLANK_TIMER_FUNCS,
};

static int stel_connector_get_modes(struct drm_connector *connector)
{
	struct drm_display_mode *d = drm_mode_create(connector->dev);

	if (!d)
		return 0;
	stel_fill_mode(&to_sd(connector->dev)->mode, d);
	drm_mode_probed_add(connector, d);
	return 1;
}

static const struct drm_connector_helper_funcs stel_connector_helper_funcs = {
	.get_modes = stel_connector_get_modes,
};

static const struct drm_connector_funcs stel_connector_funcs = {
	.fill_modes = drm_helper_probe_single_connector_modes,
	.destroy = drm_connector_cleanup,
	.reset = drm_atomic_helper_connector_reset,
	.atomic_duplicate_state = drm_atomic_helper_connector_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_connector_destroy_state,
};

static struct drm_framebuffer *stel_firmware_fb(struct stel_device *sd)
{
	const struct stel_mode *m = &sd->mode;
	u32 first = m->fb_offset / stel_block_bytes;
	u32 count = DIV_ROUND_UP(m->fb_offset + m->fb_bytes, stel_block_bytes) - first;
	struct drm_mode_fb_cmd2 cmd = {
		.width = m->width,
		.height = m->height,
		.pixel_format = m->fourcc,
		.flags = DRM_MODE_FB_MODIFIERS,
		.pitches = { m->pitch_bytes },
		.offsets = { m->fb_offset - (u64)first * stel_block_bytes },
		.modifier = { DRM_FORMAT_MOD_LINEAR },
	};
	static const struct drm_framebuffer_funcs funcs = {
		.destroy = drm_gem_fb_destroy,
		.create_handle = drm_gem_fb_create_handle,
	};
	struct drm_framebuffer *fb;
	struct stel_bo *bo;
	u32 i;
	int r;

	bo = stel_bo_new(sd, count, (size_t)count * stel_block_bytes);
	if (!bo)
		return ERR_PTR(-ENOMEM);
	bo->borrowed = true;
	bo->contiguous = true;
	bo->gen = stel_card_gen(sd->card);
	for (i = 0; i < count; i++)
		bo->blocks[i] = first + i;
	fb = kzalloc(sizeof(*fb), GFP_KERNEL);
	if (!fb) {
		drm_gem_object_put(&bo->base);
		return ERR_PTR(-ENOMEM);
	}
	fb->obj[0] = &bo->base;
	drm_helper_mode_fill_fb_struct(&sd->drm, fb, drm_format_info(m->fourcc), &cmd);
	r = drm_framebuffer_init(&sd->drm, fb, &funcs);
	if (r) {
		drm_gem_object_put(&bo->base);
		kfree(fb);
		return ERR_PTR(r);
	}
	return fb;
}

static int stel_adopt(struct stel_device *sd)
{
	struct drm_device *dev = &sd->drm;
	struct drm_modeset_acquire_ctx ctx;
	struct drm_atomic_commit *state;
	struct drm_crtc_state *cs;
	struct drm_plane_state *ps;
	struct drm_connector_state *ns;
	struct drm_display_mode mode = {};
	struct drm_framebuffer *fb;
	int r;

	fb = stel_firmware_fb(sd);
	if (IS_ERR(fb))
		return PTR_ERR(fb);
	stel_fill_mode(&sd->mode, &mode);
	state = drm_atomic_commit_alloc(dev);
	if (!state) {
		drm_framebuffer_put(fb);
		return -ENOMEM;
	}
	DRM_MODESET_LOCK_ALL_BEGIN(dev, ctx, 0, r);
	/* A retry after a deadlock backoff starts from no stale states. */
	drm_atomic_commit_clear(state);
	state->acquire_ctx = &ctx;
	cs = drm_atomic_get_crtc_state(state, &sd->crtc);
	ps = drm_atomic_get_plane_state(state, &sd->plane);
	ns = drm_atomic_get_connector_state(state, &sd->connector);
	if (IS_ERR(cs) || IS_ERR(ps) || IS_ERR(ns)) {
		r = -EINVAL;
		goto out;
	}
	r = drm_atomic_set_mode_for_crtc(cs, &mode);
	if (r)
		goto out;
	cs->active = true;
	r = drm_atomic_set_crtc_for_plane(ps, &sd->crtc);
	if (r)
		goto out;
	drm_atomic_set_fb_for_plane(ps, fb);
	ps->crtc_w = ps->fb->width;
	ps->crtc_h = ps->fb->height;
	ps->src_w = ps->fb->width << 16;
	ps->src_h = ps->fb->height << 16;
	r = drm_atomic_set_crtc_for_connector(ns, &sd->crtc);
	if (!r)
		r = drm_atomic_commit(state);
out:
	DRM_MODESET_LOCK_ALL_END(dev, ctx, r);
	drm_atomic_commit_put(state);
	drm_framebuffer_put(fb);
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
	dev->mode_config.min_width = sd->mode.width;
	dev->mode_config.max_width = sd->mode.width;
	dev->mode_config.min_height = sd->mode.height;
	dev->mode_config.max_height = sd->mode.height;
	dev->mode_config.preferred_depth = 24;

	sd->format = sd->mode.fourcc;
	r = drm_universal_plane_init(dev, &sd->plane, 1, &stel_plane_funcs,
				     &sd->format, 1, stel_modifiers,
				     DRM_PLANE_TYPE_PRIMARY, NULL);
	if (r)
		return r;
	drm_plane_helper_add(&sd->plane, &stel_plane_helper_funcs);
	r = drm_crtc_init_with_planes(dev, &sd->crtc, &sd->plane, NULL,
				      &stel_crtc_funcs, NULL);
	if (r)
		return r;
	drm_crtc_helper_add(&sd->crtc, &stel_crtc_helper_funcs);
	r = drm_simple_encoder_init(dev, &sd->encoder, DRM_MODE_ENCODER_TMDS);
	if (r)
		return r;
	sd->encoder.possible_crtcs = 1;
	r = drm_connector_init(dev, &sd->connector, &stel_connector_funcs,
			       DRM_MODE_CONNECTOR_DisplayPort);
	if (r)
		return r;
	drm_connector_helper_add(&sd->connector, &stel_connector_helper_funcs);
	r = drm_connector_attach_encoder(&sd->connector, &sd->encoder);
	if (r)
		return r;
	r = drm_vblank_init(dev, 1);
	if (r)
		return r;
	drm_mode_config_reset(dev);
	return stel_adopt(sd);
}

/* Also runs at once if registering it fails, while the card is still up. */
static void stel_card_release(struct drm_device *dev, void *card)
{
	stel_card_shut_down(card);
	stel_card_free(card);
}

static irqreturn_t stel_irq(int irq, void *arg)
{
	struct stel_device *sd = arg;
	u32 seen = stel_card_irq(sd->card);

	if (seen & STEL_IRQ_FENCE)
		wake_up_all(&sd->fence_wq);
	if (seen & STEL_IRQ_FAULT)
		schedule_work(&sd->reset_work);
	return seen ? IRQ_HANDLED : IRQ_NONE;
}

static void stel_reset_work_fn(struct work_struct *work)
{
	struct stel_device *sd = container_of(work, struct stel_device, reset_work);
	int idx;
	int r;

	if (!drm_dev_enter(&sd->drm, &idx))
		return;
	disable_irq(sd->irq);
	if (!stel_card_quiesce_for_reset(sd->card)) {
		enable_irq(sd->irq);
		drm_dev_exit(idx);
		return;
	}
	wake_up_all(&sd->fence_wq);
	/* Zap every pre-reset CPU mapping before fresh blocks can be handed out. */
	unmap_mapping_range(sd->drm.anon_inode->i_mapping, 0, 0, 1);

	r = stel_card_rebring_up(sd->card);
	if (r) {
		drm_err(&sd->drm, "stel: mode1 recovery failed (%d)\n", r);
	} else {
		/* Drain what bring-up raised and rearm the msi before enabling. */
		stel_irq(sd->irq, sd);
		drm_info(&sd->drm, "stel: mode1 recovery complete\n");
	}
	enable_irq(sd->irq);
	wake_up_all(&sd->fence_wq);
	drm_dev_exit(idx);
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
	b->regs_bus = pci_resource_start(pdev, 5);
	return 0;
}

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
	r = pcim_request_all_regions(pdev, stel_driver.name);
	if (r)
		return r;

	stel_driver.num_ioctls = stel_num_ioctls;
	sd = devm_drm_dev_alloc(&pdev->dev, &stel_driver, struct stel_device, drm);
	if (IS_ERR(sd))
		return PTR_ERR(sd);
	init_waitqueue_head(&sd->fence_wq);
	INIT_WORK(&sd->reset_work, stel_reset_work_fn);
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

	sd->lit = stel_card_mode(sd->card, &sd->mode) == 0;
	if (sd->lit) {
		r = stel_kms_init(sd);
		if (r)
			goto err_irq;
	} else {
		sd->drm.driver_features &= ~(DRIVER_MODESET | DRIVER_ATOMIC);
	}
	r = drm_dev_register(&sd->drm, 0);
	if (r)
		goto err_irq;
	drm_info(&sd->drm, "stel: card up%s\n", sd->lit ? ", pipe adopted" : "");
	return 0;

err_irq:
	free_irq(sd->irq, sd);
err_vectors:
	pci_free_irq_vectors(pdev);
err_card:
	stel_card_shut_down(sd->card);
	return r;
}

static void stel_remove(struct pci_dev *pdev)
{
	struct stel_device *sd = pci_get_drvdata(pdev);

	drm_dev_unplug(&sd->drm);
	wake_up_all(&sd->fence_wq);
	free_irq(sd->irq, sd);
	cancel_work_sync(&sd->reset_work);
	if (sd->lit)
		drm_atomic_helper_shutdown(&sd->drm);
	pci_free_irq_vectors(pdev);
	stel_card_shut_down(sd->card);
}

/* Only the card that has been run: navi 48. */
static const struct pci_device_id stel_ids[] = {
	{ PCI_DEVICE(PCI_VENDOR_ID_ATI, 0x7550) },
	{}
};
MODULE_DEVICE_TABLE(pci, stel_ids);

static struct pci_driver stel_pci_driver = {
	.name = "stel",
	.id_table = stel_ids,
	.probe = stel_probe,
	.remove = stel_remove,
};
module_pci_driver(stel_pci_driver);

MODULE_DESCRIPTION("stel: an amd gpu driver");
MODULE_LICENSE("Dual MIT/GPL");
