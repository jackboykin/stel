use std::sync::Arc;

use stel_compiler::{BindingDesc, BindingKind, DESCRIPTOR_SLOT_BYTES, SetLayoutDesc};
use stel_core::gc::v12_0_rsrc::{
    SQ_BUF_RSRC_DWORDS, SQ_IMG_RSRC_DWORDS, SQ_IMG_SAMP_DWORDS, raw_buffer, raw_buffer_va,
};

use super::device::Device;
use super::handle::{dispatchable, drop_handle, handle, handle_mut, new_handle, slice};
use super::instance::find_in_chain;
use super::memory::{Chunk, PAGE, free_run, mark};
use super::resource::Buffer;
use super::view::{BufferView, ImageView, Sampler};
use super::vk_defs::{
    VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK,
    VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE,
    VK_DESCRIPTOR_TYPE_SAMPLER, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
    VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
    VK_DESCRIPTOR_TYPE_STORAGE_TEXEL_BUFFER, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,
    VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC, VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER,
    VK_DESCRIPTOR_UPDATE_TEMPLATE_TYPE_DESCRIPTOR_SET, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_ERROR_FRAGMENTED_POOL, VK_ERROR_OUT_OF_POOL_MEMORY,
    VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_INLINE_UNIFORM_BLOCK_CREATE_INFO,
    VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
    VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK, VK_SUCCESS, VK_WHOLE_SIZE,
    VkAllocationCallbacks, VkCopyDescriptorSet, VkDescriptorBufferInfo, VkDescriptorImageInfo,
    VkDescriptorPool, VkDescriptorPoolCreateInfo, VkDescriptorPoolInlineUniformBlockCreateInfo,
    VkDescriptorPoolResetFlags, VkDescriptorSet, VkDescriptorSetAllocateInfo,
    VkDescriptorSetLayout, VkDescriptorSetLayoutCreateInfo, VkDescriptorSetLayoutSupport,
    VkDescriptorType, VkDescriptorUpdateTemplate, VkDescriptorUpdateTemplateCreateInfo,
    VkDescriptorUpdateTemplateEntry, VkDevice, VkResult, VkSampler, VkWriteDescriptorSet,
    VkWriteDescriptorSetInlineUniformBlock,
};

pub(crate) const SLOT: u64 = DESCRIPTOR_SLOT_BYTES as u64;
const SLOT_DWORDS: usize = SQ_IMG_RSRC_DWORDS;
const _: () = assert!(SLOT_DWORDS * 4 == SLOT as usize);

fn kind(ty: VkDescriptorType) -> BindingKind {
    if ty == VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER {
        BindingKind::CombinedImageSampler
    } else {
        BindingKind::SingleSlot
    }
}

pub(crate) fn stride(ty: VkDescriptorType) -> u64 {
    kind(ty).stride_bytes() as u64
}

fn is_dynamic(ty: VkDescriptorType) -> bool {
    ty == VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC
        || ty == VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC
}

pub(crate) struct Binding {
    pub binding: u32,
    pub ty: VkDescriptorType,
    pub count: u32,
    pub offset: u64,
    pub inline_offset: Option<u64>,
    pub immutable: bool,
}

impl Binding {
    fn at(&self, i: u32) -> u64 {
        self.offset + i as u64 * stride(self.ty)
    }

    fn sampler_offset(&self) -> u64 {
        if self.ty == VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER {
            SLOT
        } else {
            0
        }
    }

    /// Dwords a write or copy may overwrite in one element; an immutable
    /// sampler stays as the layout placed it.
    fn writable_dwords(&self) -> usize {
        let bytes = if self.immutable {
            self.sampler_offset()
        } else {
            stride(self.ty)
        };
        (bytes / 4) as usize
    }
}

#[derive(Clone, Copy)]
pub(crate) struct InlineBlock {
    pub slot_offset: u64,
    pub data_offset: u64,
    pub bytes: u32,
}

/// Shared by the layout's handle, the sets made from it and the pipeline
/// layouts naming it, so any of them may be destroyed first.
pub(crate) struct SetLayout {
    pub desc: SetLayoutDesc,
    pub bindings: Vec<Binding>,
    pub bytes: u64,
    /// Byte offsets of the dynamic buffer elements, in the order
    /// `vkCmdBindDescriptorSets` gives their offsets: binding, then element.
    pub dynamic: Vec<u64>,
    pub samplers: Vec<(u64, [u32; SQ_IMG_SAMP_DWORDS])>,
    /// Inline uniform blocks laid out after the regular descriptor slots.
    pub inlines: Vec<InlineBlock>,
}

pub(crate) struct LayoutBinding {
    pub binding: u32,
    pub ty: VkDescriptorType,
    pub count: u32,
    pub immutable: Vec<[u32; SQ_IMG_SAMP_DWORDS]>,
}

/// What a free set record is laid out as: nothing.
static NO_LAYOUT: SetLayout = SetLayout {
    desc: SetLayoutDesc {
        bindings: Vec::new(),
    },
    bindings: Vec::new(),
    bytes: 0,
    dynamic: Vec::new(),
    samplers: Vec::new(),
    inlines: Vec::new(),
};

impl SetLayout {
    pub(crate) fn new(mut list: Vec<LayoutBinding>) -> Self {
        list.sort_by_key(|b| b.binding);
        let desc = SetLayoutDesc {
            bindings: list
                .iter()
                .map(|l| BindingDesc {
                    binding: l.binding,
                    kind: kind(l.ty),
                    count: if l.ty == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK {
                        1
                    } else {
                        l.count
                    },
                })
                .collect(),
        };
        let mut bytes = 0;
        let mut dynamic = Vec::new();
        let mut samplers = Vec::new();
        let mut bindings: Vec<Binding> = list
            .into_iter()
            .map(|l| {
                let slots = if l.ty == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK {
                    1
                } else {
                    l.count
                };
                let b = Binding {
                    binding: l.binding,
                    ty: l.ty,
                    count: l.count,
                    offset: desc.binding_offset(l.binding).unwrap_or(0) as u64,
                    inline_offset: None,
                    immutable: !l.immutable.is_empty(),
                };
                if is_dynamic(l.ty) {
                    dynamic.extend((0..l.count).map(|i| b.at(i)));
                }
                let past = b.sampler_offset();
                samplers.extend(
                    l.immutable
                        .iter()
                        .enumerate()
                        .map(|(i, &d)| (b.at(i as u32) + past, d)),
                );
                bytes = b.at(slots);
                b
            })
            .collect();
        let mut inlines = Vec::new();
        for b in &mut bindings {
            if b.ty == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK {
                let data_offset = bytes;
                b.inline_offset = Some(data_offset);
                inlines.push(InlineBlock {
                    slot_offset: b.offset,
                    data_offset,
                    bytes: b.count,
                });
                bytes += u64::from(b.count).div_ceil(SLOT) * SLOT;
            }
        }
        Self {
            desc,
            bindings,
            bytes,
            dynamic,
            samplers,
            inlines,
        }
    }

    fn binding(&self, n: u32) -> Option<&Binding> {
        self.bindings.iter().find(|b| b.binding == n)
    }

    fn slots(&self) -> usize {
        (self.bytes / SLOT) as usize
    }
}

pub(crate) struct Pool {
    device: *const Device,
    mem: Option<Chunk>,
    mirror: Box<[u32]>,
    used: Box<[u64]>,
    /// Set records, `maxSets` of them; they never move, so a record's
    /// address is a stable handle.
    sets: Box<[Set]>,
    free: Vec<u32>,
}

pub(crate) struct Set {
    pub va: u64,
    first: usize,
    layout: Option<Arc<SetLayout>>,
    cpu: *mut u32,
    mirror: *mut u32,
}

impl Set {
    const FREE: Set = Set {
        va: 0,
        first: 0,
        layout: None,
        cpu: core::ptr::null_mut(),
        mirror: core::ptr::null_mut(),
    };

    fn layout(&self) -> &SetLayout {
        self.layout.as_deref().unwrap_or(&NO_LAYOUT)
    }

    /// Write `words` at dword `at` of the set, to vram and the host copy.
    ///
    /// # Safety
    /// `at + words.len()` lies inside the set.
    unsafe fn put(&self, at: usize, words: &[u32]) {
        for (k, &w) in words.iter().enumerate() {
            // SAFETY: per the contract above; vram is written volatile.
            unsafe {
                self.cpu.add(at + k).write_volatile(w);
                self.mirror.add(at + k).write(w);
            }
        }
    }

    fn words(&self) -> &[u32] {
        let n = (self.layout().bytes / 4) as usize;
        // SAFETY: the set's run of slots inside its pool's host copy.
        unsafe { slice(self.mirror, n) }
    }

    /// One element's dword offset and binding, rolling across consecutive
    /// bindings as Vulkan writes and copies allow.
    fn slot(&self, binding: u32, mut index: u32) -> Option<(usize, &Binding)> {
        let bindings = &self.layout().bindings;
        let start = bindings.iter().position(|b| b.binding == binding)?;
        for b in &bindings[start..] {
            if index < b.count {
                return Some(((b.at(index) / 4) as usize, b));
            }
            index -= b.count;
        }
        None
    }

    /// The set with every dynamic buffer moved on by its offset, written to
    /// `out` (the set's size in dwords). The set's other descriptors cannot
    /// change after it is bound: a layout with dynamic buffers may not be
    /// updated after bind, so the copy is the set as the gpu would read it.
    pub(crate) fn with_offsets(
        &self,
        offsets: &[u32],
        out: &mut [u32],
    ) -> Result<(), &'static str> {
        out.copy_from_slice(self.words());
        for (&at, &off) in self.layout().dynamic.iter().zip(offsets) {
            let d = out
                .get_mut((at / 4) as usize..)
                .and_then(<[u32]>::first_chunk_mut::<SQ_BUF_RSRC_DWORDS>)
                .ok_or("a dynamic buffer past its set")?;
            *d = raw_buffer(raw_buffer_va(d) + off as u64, d[2]);
        }
        Ok(())
    }

    pub(crate) fn dynamic_count(&self) -> usize {
        self.layout().dynamic.len()
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.layout().bytes
    }
}

impl Pool {
    fn slots(&self) -> usize {
        self.mirror.len() / SLOT_DWORDS
    }

    fn allocate(&mut self, layout: &Arc<SetLayout>) -> Result<VkDescriptorSet, VkResult> {
        let count = layout.slots();
        let first = if count == 0 {
            0
        } else {
            match free_run(&self.used, self.slots(), count, 1) {
                Some(f) => f,
                None => {
                    let free = (0..self.slots())
                        .filter(|&s| self.used[s / 64] & (1 << (s % 64)) == 0)
                        .count();
                    return Err(if free >= count {
                        VK_ERROR_FRAGMENTED_POOL
                    } else {
                        VK_ERROR_OUT_OF_POOL_MEMORY
                    });
                }
            }
        };
        let Some(record) = self.free.pop() else {
            return Err(VK_ERROR_OUT_OF_POOL_MEMORY);
        };
        mark(&mut self.used, first, count, true);
        let dw = first * SLOT_DWORDS;
        let (va, cpu) = match self.mem {
            Some(m) => (m.va + first as u64 * SLOT, m.cpu.cast::<u32>()),
            None => (0, core::ptr::null_mut()),
        };
        let set = &mut self.sets[record as usize];
        *set = Set {
            va,
            first,
            layout: Some(Arc::clone(layout)),
            // SAFETY: the run lies inside the pool's memory.
            cpu: unsafe { cpu.add(dw) },
            // SAFETY: the run lies inside the pool's host copy.
            mirror: unsafe { self.mirror.as_mut_ptr().add(dw) },
        };
        // A descriptor never written reads as all zeros: no memory at all.
        for k in 0..count {
            // SAFETY: the set's own run.
            unsafe { set.put(k * SLOT_DWORDS, &[0; SLOT_DWORDS]) };
        }
        for &(at, d) in &layout.samplers {
            // SAFETY: inside the set, which its layout sized.
            unsafe { set.put((at / 4) as usize, &d) };
        }
        for &block in &layout.inlines {
            let desc = raw_buffer(set.va + block.data_offset, block.bytes);
            // SAFETY: inside the set, which its layout sized.
            unsafe { set.put((block.slot_offset / 4) as usize, &desc) };
        }
        Ok(set as *mut Set as u64)
    }

    fn release(&mut self, h: VkDescriptorSet) {
        let base = self.sets.as_ptr() as u64;
        let record = ((h - base) / size_of::<Set>() as u64) as usize;
        let set = core::mem::replace(&mut self.sets[record], Set::FREE);
        if let Some(l) = set.layout {
            mark(&mut self.used, set.first, l.slots(), false);
            self.free.push(record as u32);
        }
    }

    fn reset(&mut self) {
        self.sets.iter_mut().for_each(|s| *s = Set::FREE);
        self.used.fill(0);
        self.free = (0..self.sets.len() as u32).rev().collect();
    }
}

pub(crate) unsafe extern "system" fn create_set_layout(
    _h: VkDevice,
    info: *const VkDescriptorSetLayoutCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkDescriptorSetLayout,
) -> VkResult {
    // SAFETY: valid info holding `bindingCount` bindings; valid out pointer.
    unsafe {
        let info = &*info;
        let list = (0..info.bindingCount as usize)
            .map(|i| {
                let b = &*info.pBindings.add(i);
                let fixed = matches!(
                    b.descriptorType,
                    VK_DESCRIPTOR_TYPE_SAMPLER | VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER
                ) && !b.pImmutableSamplers.is_null();
                let immutable = (0..b.descriptorCount as usize)
                    .filter(|_| fixed)
                    .map(|k| handle::<Sampler>(*b.pImmutableSamplers.add(k)).desc)
                    .collect();
                LayoutBinding {
                    binding: b.binding,
                    ty: b.descriptorType,
                    count: b.descriptorCount,
                    immutable,
                }
            })
            .collect();
        *out = new_handle(Arc::new(SetLayout::new(list)));
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_set_layout(
    _h: VkDevice,
    l: VkDescriptorSetLayout,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's layout.
    unsafe { drop_handle::<Arc<SetLayout>>(l) };
}

pub(crate) unsafe extern "system" fn create_pool(
    h: VkDevice,
    info: *const VkDescriptorPoolCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkDescriptorPool,
) -> VkResult {
    // SAFETY: this driver's device; valid info and out pointer.
    unsafe {
        let info = &*info;
        let inline_bindings = find_in_chain(
            info.pNext as *mut _,
            VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_INLINE_UNIFORM_BLOCK_CREATE_INFO,
        )
        .map_or(0u64, |p| {
            u64::from(
                (*p.cast::<VkDescriptorPoolInlineUniformBlockCreateInfo>())
                    .maxInlineUniformBlockBindings,
            )
        });
        let mut bytes: u64 = (0..info.poolSizeCount as usize)
            .map(|i| {
                let s = &*info.pPoolSizes.add(i);
                if s.type_ == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK {
                    u64::from(s.descriptorCount).div_ceil(SLOT) * SLOT
                } else {
                    u64::from(s.descriptorCount) * stride(s.type_)
                }
            })
            .sum();
        // Each inline uniform block binding takes one descriptor slot plus up to
        // one rounding slot when its payload is not a multiple of `SLOT`.
        bytes += inline_bindings * 2 * SLOT;
        let dev = dispatchable::<Device>(h);
        let mem = if bytes == 0 {
            None
        } else {
            match dev.alloc(bytes, PAGE) {
                Ok(c) => Some(c),
                Err(r) => return r,
            }
        };
        let slots = (bytes / SLOT) as usize;
        let mut pool = Pool {
            device: dev,
            mem,
            mirror: vec![0; slots * SLOT_DWORDS].into_boxed_slice(),
            used: vec![0; slots.div_ceil(64)].into_boxed_slice(),
            sets: (0..info.maxSets).map(|_| Set::FREE).collect(),
            free: Vec::new(),
        };
        pool.reset();
        *out = new_handle(pool);
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_pool(
    _h: VkDevice,
    p: VkDescriptorPool,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's pool, no longer in use by the gpu; its sets'
    // handles die with it.
    unsafe {
        if let Some(pool) = drop_handle::<Pool>(p)
            && let Some(mem) = pool.mem
        {
            (*pool.device).free(mem);
        }
    }
}

pub(crate) unsafe extern "system" fn reset_pool(
    _h: VkDevice,
    p: VkDescriptorPool,
    _flags: VkDescriptorPoolResetFlags,
) -> VkResult {
    // SAFETY: this driver's pool.
    unsafe { handle_mut::<Pool>(p).reset() };
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn allocate_sets(
    _h: VkDevice,
    info: *const VkDescriptorSetAllocateInfo,
    out: *mut VkDescriptorSet,
) -> VkResult {
    // SAFETY: valid info naming this driver's pool and layouts; `out` holds the count.
    unsafe {
        let info = &*info;
        let pool = handle_mut::<Pool>(info.descriptorPool);
        let n = info.descriptorSetCount as usize;
        for i in 0..n {
            let layout = handle::<Arc<SetLayout>>(*info.pSetLayouts.add(i));
            match pool.allocate(layout) {
                Ok(h) => *out.add(i) = h,
                Err(r) => {
                    // A failed call leaves nothing allocated and every handle null.
                    for k in 0..i {
                        pool.release(*out.add(k));
                    }
                    (0..n).for_each(|k| *out.add(k) = 0);
                    return r;
                }
            }
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn free_sets(
    _h: VkDevice,
    p: VkDescriptorPool,
    n: u32,
    sets: *const VkDescriptorSet,
) -> VkResult {
    // SAFETY: this driver's pool; `sets` holds `n` of its sets or nulls.
    unsafe {
        let pool = handle_mut::<Pool>(p);
        for i in 0..n as usize {
            let s = *sets.add(i);
            if s != 0 {
                pool.release(s);
            }
        }
    }
    VK_SUCCESS
}

/// The descriptor a buffer write puts in its slot: a raw buffer descriptor
/// for the range, or zeros for a null buffer.
///
/// # Safety
/// `info` names this driver's buffer or none.
unsafe fn buffer_descriptor(info: &VkDescriptorBufferInfo) -> Result<[u32; 4], &'static str> {
    if info.buffer == 0 {
        return Ok([0; 4]);
    }
    // SAFETY: per the contract above.
    let buf = unsafe { handle::<Buffer>(info.buffer) };
    let range = if info.range == VK_WHOLE_SIZE {
        buf.size - info.offset
    } else {
        info.range
    };
    let range = u32::try_from(range).map_err(|_| "buffer range over 4 GiB")?;
    Ok(raw_buffer(buf.va + info.offset, range))
}

/// The descriptor words one element of a write puts in its slot. A null
/// handle writes zeros, which read as no memory.
///
/// # Safety
/// `w` is a valid write naming this driver's objects, `i` one of its elements.
unsafe fn element(
    w: &VkWriteDescriptorSet,
    i: usize,
    immutable: bool,
) -> Result<Vec<u32>, &'static str> {
    // SAFETY: per the contract above.
    unsafe {
        let image = |info: &VkDescriptorImageInfo, storage: bool| match info.imageView {
            0 => [0; SQ_IMG_RSRC_DWORDS],
            v if storage => handle::<ImageView>(v).storage,
            v => handle::<ImageView>(v).sampled,
        };
        let sampler = |s: VkSampler| {
            if s == 0 {
                [0; SQ_IMG_SAMP_DWORDS]
            } else {
                handle::<Sampler>(s).desc
            }
        };
        Ok(match w.descriptorType {
            VK_DESCRIPTOR_TYPE_STORAGE_BUFFER
            | VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER
            | VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC
            | VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC => {
                buffer_descriptor(&*w.pBufferInfo.add(i))?.to_vec()
            }
            VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER | VK_DESCRIPTOR_TYPE_STORAGE_TEXEL_BUFFER => {
                match *w.pTexelBufferView.add(i) {
                    0 => vec![0; SQ_BUF_RSRC_DWORDS],
                    v => handle::<BufferView>(v).desc.to_vec(),
                }
            }
            VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE | VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT => {
                image(&*w.pImageInfo.add(i), false).to_vec()
            }
            VK_DESCRIPTOR_TYPE_STORAGE_IMAGE => image(&*w.pImageInfo.add(i), true).to_vec(),
            VK_DESCRIPTOR_TYPE_SAMPLER if immutable => vec![],
            VK_DESCRIPTOR_TYPE_SAMPLER => sampler((*w.pImageInfo.add(i)).sampler).to_vec(),
            VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER => {
                let info = &*w.pImageInfo.add(i);
                let mut v = image(info, false).to_vec();
                if !immutable {
                    v.extend(sampler(info.sampler));
                }
                v
            }
            _ => return Err("a descriptor type not built"),
        })
    }
}

/// # Safety
/// `w` is a valid write naming this driver's set and objects.
unsafe fn write(w: &VkWriteDescriptorSet) -> Result<(), &'static str> {
    // SAFETY: per the contract above.
    unsafe {
        let set = handle::<Set>(w.dstSet);
        if w.descriptorType == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK {
            let b = set
                .layout()
                .binding(w.dstBinding)
                .ok_or("descriptor past its binding")?;
            let data_off = b
                .inline_offset
                .filter(|_| b.ty == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK)
                .ok_or("write's type differs from its binding's")?;
            let p = find_in_chain(
                w.pNext as *mut _,
                VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK,
            )
            .ok_or("inline uniform block write missing data")?;
            let inline = &*p.cast::<VkWriteDescriptorSetInlineUniformBlock>();
            if u64::from(w.dstArrayElement) + u64::from(inline.dataSize) > u64::from(b.count) {
                return Err("inline uniform block write past its binding");
            }
            let src = slice(inline.pData.cast::<u8>(), inline.dataSize);
            let words: Vec<u32> = src
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect();
            let at = ((data_off + u64::from(w.dstArrayElement)) / 4) as usize;
            set.put(at, &words);
            return Ok(());
        }
        for i in 0..w.descriptorCount {
            let (at, b) = set
                .slot(w.dstBinding, w.dstArrayElement + i)
                .ok_or("descriptor past its binding")?;
            if b.ty != w.descriptorType {
                return Err("write's type differs from its binding's");
            }
            set.put(at, &element(w, i as usize, b.immutable)?);
        }
        Ok(())
    }
}

/// # Safety
/// `c` names this driver's sets.
unsafe fn copy(c: &VkCopyDescriptorSet) -> Result<(), &'static str> {
    // SAFETY: per the contract above.
    let (src, dst) = unsafe { (handle::<Set>(c.srcSet), handle::<Set>(c.dstSet)) };
    if let (Some(sb), Some(db)) = (
        src.layout().binding(c.srcBinding),
        dst.layout().binding(c.dstBinding),
    ) && sb.ty == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK
    {
        let (Some(so), Some(do_)) = (sb.inline_offset, db.inline_offset) else {
            return Err("copy past its binding");
        };
        let from = ((so + u64::from(c.srcArrayElement)) / 4) as usize;
        let to = ((do_ + u64::from(c.dstArrayElement)) / 4) as usize;
        let n = (c.descriptorCount / 4) as usize;
        let words = src.words()[from..from + n].to_vec();
        // SAFETY: validated inside inline uniform block bounds.
        unsafe { dst.put(to, &words) };
        return Ok(());
    }
    for k in 0..c.descriptorCount {
        let from = src.slot(c.srcBinding, c.srcArrayElement + k);
        let to = dst.slot(c.dstBinding, c.dstArrayElement + k);
        let (Some((from, _)), Some((to, dst_b))) = (from, to) else {
            return Err("copy past its binding");
        };
        let n = dst_b.writable_dwords();
        let words = src.words()[from..from + n].to_vec();
        // SAFETY: source and destination have the same type, and `n <= stride / 4`.
        unsafe { dst.put(to, &words) };
    }
    Ok(())
}

pub(crate) unsafe extern "system" fn update_sets(
    _h: VkDevice,
    nw: u32,
    writes: *const VkWriteDescriptorSet,
    nc: u32,
    copies: *const VkCopyDescriptorSet,
) {
    // SAFETY: `writes` and `copies` hold `nw` and `nc` entries naming this driver's objects.
    unsafe {
        for i in 0..nw as usize {
            if let Err(why) = write(&*writes.add(i)) {
                eprintln!("[stel-vk] vkUpdateDescriptorSets: {why}");
            }
        }
        for i in 0..nc as usize {
            if let Err(why) = copy(&*copies.add(i)) {
                eprintln!("[stel-vk] vkUpdateDescriptorSets: {why}");
            }
        }
    }
}

pub(crate) unsafe extern "system" fn get_set_layout_support(
    _h: VkDevice,
    _info: *const VkDescriptorSetLayoutCreateInfo,
    out: *mut VkDescriptorSetLayoutSupport,
) {
    // SAFETY: valid out pointer.
    unsafe { (*out).supported = 1 };
}

pub(crate) struct Template {
    entries: Vec<VkDescriptorUpdateTemplateEntry>,
}

pub(crate) unsafe extern "system" fn create_update_template(
    _h: VkDevice,
    info: *const VkDescriptorUpdateTemplateCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkDescriptorUpdateTemplate,
) -> VkResult {
    // SAFETY: valid info holding its entries; valid out pointer.
    unsafe {
        let info = &*info;
        // Push descriptors are not offered, so a template updates a set.
        if info.templateType != VK_DESCRIPTOR_UPDATE_TEMPLATE_TYPE_DESCRIPTOR_SET {
            return VK_ERROR_FEATURE_NOT_PRESENT;
        }
        let entries = (0..info.descriptorUpdateEntryCount as usize)
            .map(|i| *info.pDescriptorUpdateEntries.add(i))
            .collect();
        *out = new_handle(Template { entries });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_update_template(
    _h: VkDevice,
    t: VkDescriptorUpdateTemplate,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's template.
    unsafe { drop_handle::<Template>(t) };
}

pub(crate) unsafe extern "system" fn update_set_with_template(
    _h: VkDevice,
    set: VkDescriptorSet,
    t: VkDescriptorUpdateTemplate,
    data: *const core::ffi::c_void,
) {
    // SAFETY: this driver's set and template; `data` holds what the
    // template's entries describe.
    unsafe {
        for e in &handle::<Template>(t).entries {
            if e.descriptorType == VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK {
                let inline = VkWriteDescriptorSetInlineUniformBlock {
                    sType: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK,
                    pNext: core::ptr::null(),
                    dataSize: e.descriptorCount,
                    pData: data.cast::<u8>().add(e.offset).cast(),
                };
                let w = VkWriteDescriptorSet {
                    sType: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    pNext: (&raw const inline).cast(),
                    dstSet: set,
                    dstBinding: e.dstBinding,
                    dstArrayElement: e.dstArrayElement,
                    descriptorCount: e.descriptorCount,
                    descriptorType: e.descriptorType,
                    pImageInfo: core::ptr::null(),
                    pBufferInfo: core::ptr::null(),
                    pTexelBufferView: core::ptr::null(),
                };
                if let Err(why) = write(&w) {
                    eprintln!("[stel-vk] vkUpdateDescriptorSetWithTemplate: {why}");
                }
                continue;
            }
            for i in 0..e.descriptorCount as usize {
                let at = data.cast::<u8>().add(e.offset + i * e.stride);
                let w = VkWriteDescriptorSet {
                    sType: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
                    pNext: core::ptr::null(),
                    dstSet: set,
                    dstBinding: e.dstBinding,
                    dstArrayElement: e.dstArrayElement + i as u32,
                    descriptorCount: 1,
                    descriptorType: e.descriptorType,
                    pImageInfo: at.cast(),
                    pBufferInfo: at.cast(),
                    pTexelBufferView: at.cast(),
                };
                if let Err(why) = write(&w) {
                    eprintln!("[stel-vk] vkUpdateDescriptorSetWithTemplate: {why}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lb(binding: u32, ty: VkDescriptorType, count: u32) -> LayoutBinding {
        LayoutBinding {
            binding,
            ty,
            count,
            immutable: Vec::new(),
        }
    }

    fn pool(slots: usize, sets: u32, vram: &mut Vec<u32>) -> Pool {
        vram.resize(slots * SLOT_DWORDS, 0xdead_beef);
        let mut p = Pool {
            device: core::ptr::null(),
            mem: Some(Chunk::host(0x10_0000, vram.as_mut_ptr().cast())),
            mirror: vec![0; slots * SLOT_DWORDS].into_boxed_slice(),
            used: vec![0; slots.div_ceil(64)].into_boxed_slice(),
            sets: (0..sets).map(|_| Set::FREE).collect(),
            free: Vec::new(),
        };
        p.reset();
        p
    }

    fn write_buffer(
        set: VkDescriptorSet,
        binding: u32,
        element: u32,
        ty: VkDescriptorType,
        info: &VkDescriptorBufferInfo,
    ) {
        let mut w: VkWriteDescriptorSet = crate::vk_defs::zeroed();
        w.dstSet = set;
        w.dstBinding = binding;
        w.dstArrayElement = element;
        w.descriptorCount = 1;
        w.descriptorType = ty;
        w.pBufferInfo = info;
        // SAFETY: the write names live objects.
        unsafe { write(&w) }.unwrap();
    }

    #[test]
    fn layout_places_bindings_in_order() {
        let l = SetLayout::new(vec![
            lb(3, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC, 1),
            lb(2, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 2),
            lb(0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER_DYNAMIC, 2),
        ]);
        assert_eq!(l.binding(0).map(|b| b.offset), Some(0));
        assert_eq!(l.binding(2).map(|b| b.offset), Some(64));
        assert_eq!(l.binding(3).map(|b| b.offset), Some(192));
        assert_eq!(l.bytes, 224);
        assert_eq!(l.dynamic, [0, 32, 192]);
    }

    #[test]
    fn update_writes_the_raw_buffer_descriptor_at_its_slot() {
        let mut vram = Vec::new();
        let mut p = pool(4, 1, &mut vram);
        let layout = Arc::new(SetLayout::new(vec![lb(
            1,
            VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            2,
        )]));
        let set = p.allocate(&layout).unwrap();
        let buf = new_handle(Buffer {
            size: 0x3000,
            align: 4,
            video: false,
            va: 0x80_1234_5000,
            cpu: core::ptr::null_mut(),
        });
        let info = VkDescriptorBufferInfo {
            buffer: buf,
            offset: 0x100,
            range: VK_WHOLE_SIZE,
        };
        write_buffer(set, 1, 1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, &info);
        let s = SLOT_DWORDS;
        assert_eq!(vram[s..s + 4], raw_buffer(0x80_1234_5100, 0x2f00));
        assert!(vram[..s].iter().chain(&vram[s + 4..2 * s]).all(|&d| d == 0));
        assert_eq!(&p.mirror[..2 * s], &vram[..2 * s]);
        // SAFETY: the handle made above.
        unsafe { drop_handle::<Buffer>(buf) };
    }

    #[test]
    fn template_reads_elements_at_their_stride() {
        let mut vram = Vec::new();
        let mut p = pool(4, 1, &mut vram);
        let ty = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
        let layout = Arc::new(SetLayout::new(vec![lb(0, ty, 2)]));
        let set = p.allocate(&layout).unwrap();
        let buf = new_handle(Buffer {
            size: 0x10000,
            align: 4,
            video: false,
            va: 0x80_0000_0000,
            cpu: core::ptr::null_mut(),
        });
        let info = |offset| VkDescriptorBufferInfo {
            buffer: buf,
            offset,
            range: 0x100,
        };
        #[repr(C)]
        struct Data {
            head: u64,
            a: VkDescriptorBufferInfo,
            pad: [u8; 40],
            b: VkDescriptorBufferInfo,
        }
        let data = Data {
            head: 0,
            a: info(0x1000),
            pad: [0; 40],
            b: info(0x2000),
        };
        let t = new_handle(Template {
            entries: vec![VkDescriptorUpdateTemplateEntry {
                dstBinding: 0,
                dstArrayElement: 0,
                descriptorCount: 2,
                descriptorType: ty,
                offset: 8,
                stride: 64,
            }],
        });
        // SAFETY: live objects; `data` holds what the template describes.
        unsafe {
            update_set_with_template(core::ptr::null_mut(), set, t, (&raw const data).cast())
        };
        let s = SLOT_DWORDS;
        assert_eq!(vram[..4], raw_buffer(0x80_0000_1000, 0x100));
        assert_eq!(vram[s..s + 4], raw_buffer(0x80_0000_2000, 0x100));
        // SAFETY: the handles made above.
        unsafe {
            drop_handle::<Template>(t);
            drop_handle::<Buffer>(buf);
        }
    }

    #[test]
    fn freeing_returns_slots_and_records() {
        let mut vram = Vec::new();
        let mut p = pool(4, 3, &mut vram);
        let one = Arc::new(SetLayout::new(vec![lb(
            0,
            VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            1,
        )]));
        let two = Arc::new(SetLayout::new(vec![lb(
            0,
            VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            2,
        )]));
        let a = p.allocate(&one).unwrap();
        let b = p.allocate(&two).unwrap();
        let c = p.allocate(&one).unwrap();
        assert_eq!(p.allocate(&one), Err(VK_ERROR_OUT_OF_POOL_MEMORY));
        p.release(a);
        p.release(c);
        assert_eq!(p.allocate(&two), Err(VK_ERROR_FRAGMENTED_POOL));
        p.release(b);
        let d = p.allocate(&two).unwrap();
        // SAFETY: a live set.
        assert_eq!(unsafe { handle::<Set>(d) }.va, 0x10_0000);
    }

    #[test]
    fn dynamic_offsets_move_only_dynamic_buffers() {
        let mut vram = Vec::new();
        let mut p = pool(4, 1, &mut vram);
        let layout = Arc::new(SetLayout::new(vec![
            lb(0, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC, 1),
            lb(1, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1),
        ]));
        let set = p.allocate(&layout).unwrap();
        let buf = new_handle(Buffer {
            size: 0x1_0000,
            align: 4,
            video: false,
            va: 0x7f_ffff_ff00,
            cpu: core::ptr::null_mut(),
        });
        let info = |offset, range| VkDescriptorBufferInfo {
            buffer: buf,
            offset,
            range,
        };
        write_buffer(
            set,
            0,
            0,
            VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC,
            &info(0x40, 0x100),
        );
        write_buffer(set, 1, 0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, &info(0, 0x80));
        let mut out = vec![0; 2 * SLOT_DWORDS];
        // SAFETY: a live set.
        let moved = unsafe { handle::<Set>(set) }.with_offsets(&[0x200], &mut out);
        assert_eq!(moved, Ok(()));
        assert_eq!(out[..4], raw_buffer(0x80_0000_0140, 0x100));
        assert_eq!(
            out[SLOT_DWORDS..SLOT_DWORDS + 4],
            raw_buffer(0x7f_ffff_ff00, 0x80)
        );
        // SAFETY: the handle made above.
        unsafe { drop_handle::<Buffer>(buf) };
    }

    #[test]
    fn image_writes_place_views_and_keep_immutable_samplers() {
        let mut vram = Vec::new();
        let mut p = pool(4, 1, &mut vram);
        let fixed = [0x51, 0x52, 0x53, 0x54];
        let layout = Arc::new(SetLayout::new(vec![
            LayoutBinding {
                binding: 0,
                ty: VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
                count: 1,
                immutable: vec![fixed],
            },
            lb(1, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1),
        ]));
        let set = p.allocate(&layout).unwrap();
        let s = SLOT_DWORDS;
        assert_eq!(vram[s..s + 4], fixed);
        let view = new_handle(ImageView {
            image: 0,
            vk_format: 0,
            base_level: 0,
            base_layer: 0,
            last_layer: 0,
            color: None,
            sampled: [1, 2, 3, 4, 5, 6, 7, 8],
            storage: [9, 10, 11, 12, 13, 14, 15, 16],
        });
        let other = new_handle(Sampler {
            desc: [0xee; 4],
            border: None,
        });
        let info = VkDescriptorImageInfo {
            sampler: other,
            imageView: view,
            imageLayout: 0,
        };
        for (binding, ty) in [
            (0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER),
            (1, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE),
        ] {
            let mut w: VkWriteDescriptorSet = crate::vk_defs::zeroed();
            w.dstSet = set;
            w.dstBinding = binding;
            w.descriptorCount = 1;
            w.descriptorType = ty;
            w.pImageInfo = &info;
            // SAFETY: the write names live objects.
            unsafe { write(&w) }.unwrap();
        }
        assert_eq!(vram[..s], [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(vram[s..s + 4], fixed);
        assert_eq!(vram[2 * s..3 * s], [9, 10, 11, 12, 13, 14, 15, 16]);
        // SAFETY: the handles made above.
        unsafe {
            drop_handle::<ImageView>(view);
            drop_handle::<Sampler>(other);
        }
    }

    #[test]
    fn inline_uniform_block_writes_and_copies_into_the_sets_own_storage() {
        let mut vram = Vec::new();
        let mut p = pool(4, 2, &mut vram);
        let layout = Arc::new(SetLayout::new(vec![lb(
            0,
            VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK,
            16,
        )]));
        let a = p.allocate(&layout).unwrap();
        let b = p.allocate(&layout).unwrap();
        assert_eq!(vram[..4], raw_buffer(0x10_0020, 16));
        let payload = [0x1122_3344u32, 0x5566_7788];
        let inline = VkWriteDescriptorSetInlineUniformBlock {
            sType: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK,
            pNext: core::ptr::null(),
            dataSize: 8,
            pData: payload.as_ptr().cast(),
        };
        let mut w: VkWriteDescriptorSet = crate::vk_defs::zeroed();
        w.pNext = (&raw const inline).cast();
        w.dstSet = a;
        w.dstBinding = 0;
        w.dstArrayElement = 4;
        w.descriptorCount = 8;
        w.descriptorType = VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK;
        // SAFETY: valid write into `a`.
        unsafe { write(&w) }.unwrap();
        assert_eq!(vram[SLOT_DWORDS + 1..SLOT_DWORDS + 3], payload);
        let mut c: VkCopyDescriptorSet = crate::vk_defs::zeroed();
        c.srcSet = a;
        c.srcBinding = 0;
        c.srcArrayElement = 4;
        c.dstSet = b;
        c.dstBinding = 0;
        c.dstArrayElement = 8;
        c.descriptorCount = 8;
        // SAFETY: valid copy from `a` to `b`.
        unsafe { copy(&c) }.unwrap();
        assert_eq!(vram[3 * SLOT_DWORDS + 2..3 * SLOT_DWORDS + 4], payload);
    }
}
