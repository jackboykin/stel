//! Image views, buffer views and samplers: each is the hardware descriptor a
//! descriptor write copies into a set, built once when the object is made.

use stel_core::gc::v12_0_cb::ColorEncoding;
use stel_core::gc::v12_0_rsrc::{
    self as rsrc, SQ_BUF_RSRC_DWORDS, SQ_IMG_RSRC_DWORDS, SQ_IMG_SAMP_DWORDS,
};
use stel_core::iface::Memory;

use super::device::Device;
use super::format::format;
use super::gfx12::view::{border_of, image_view, sampler};
use super::handle::{dispatchable, drop_handle, handle, new_handle};
use super::instance::find_in_chain;
use super::memory::write_words;
use super::resource::{Buffer, Image};
use super::vk_defs::{
    VK_BORDER_COLOR_FLOAT_CUSTOM_EXT, VK_BORDER_COLOR_INT_CUSTOM_EXT, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_ERROR_FORMAT_NOT_SUPPORTED, VK_ERROR_TOO_MANY_OBJECTS,
    VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE,
    VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT,
    VK_STRUCTURE_TYPE_SAMPLER_REDUCTION_MODE_CREATE_INFO, VK_SUCCESS, VK_WHOLE_SIZE,
    VkAllocationCallbacks, VkBufferView, VkBufferViewCreateInfo, VkDevice, VkFormat, VkImage,
    VkImageView, VkImageViewCreateInfo, VkResult, VkSampler, VkSamplerCreateInfo,
    VkSamplerCustomBorderColorCreateInfoEXT, VkSamplerReductionModeCreateInfo,
    VkSamplerYcbcrConversion, VkSamplerYcbcrConversionCreateInfo,
};

pub(crate) struct ImageView {
    pub image: VkImage,
    pub vk_format: VkFormat,
    pub base_level: u32,
    pub base_layer: u32,
    pub last_layer: u32,
    /// How a colour target holds the view's format, when it can be one. An
    /// attachment is drawn in its view's format, not its image's: a mutable
    /// image's views may differ from it (radv's `radv_initialise_color_surface`
    /// takes `iview->vk.format`).
    pub color: Option<ColorEncoding>,
    pub sampled: [u32; SQ_IMG_RSRC_DWORDS],
    pub storage: [u32; SQ_IMG_RSRC_DWORDS],
}

pub(crate) struct BufferView {
    pub desc: [u32; SQ_BUF_RSRC_DWORDS],
}

pub(crate) struct Sampler {
    pub desc: [u32; SQ_IMG_SAMP_DWORDS],
    /// Its colour's slot in the border colour table, if it gave one.
    pub border: Option<u16>,
}

/// The border colours samplers gave themselves: a table in the open's
/// memory that every queue's preamble points the card at, 16 bytes a colour,
/// and which of its slots are held. A sampler names its slot in 12 bits.
///
/// Every process's compute queues share the one register that names it, so
/// it has to be at the same address in all of them. An open's first memory
/// is.
pub(crate) struct Borders {
    pub table: Memory,
    /// Slots never held start here; ones given back wait in `free`.
    fresh: u16,
    free: Vec<u16>,
}

impl Borders {
    pub(crate) const SLOTS: u16 = 1 << 12;
    pub(crate) const BYTES: u64 = Self::SLOTS as u64 * 16;

    pub(crate) const fn new(table: Memory) -> Self {
        Self {
            table,
            fresh: 0,
            free: Vec::new(),
        }
    }

    pub(crate) const fn va(&self) -> u64 {
        self.table.va
    }

    /// Hold a slot: one given back before one never held, and nothing
    /// when every slot is held.
    fn slot(&mut self) -> Option<u16> {
        self.free.pop().or_else(|| {
            let fresh = self.fresh;
            (fresh < Self::SLOTS).then(|| {
                self.fresh += 1;
                fresh
            })
        })
    }

    /// Hold a slot and put `colour` in it.
    fn take(&mut self, colour: [u32; 4]) -> Option<u16> {
        let slot = self.slot()?;
        // SAFETY: the slot's 16 bytes lie in the table's `BYTES`.
        unsafe { write_words(self.table.cpu.add(usize::from(slot) * 16), &colour) };
        Some(slot)
    }

    fn give(&mut self, slot: u16) {
        self.free.push(slot);
    }
}

pub(crate) unsafe extern "system" fn create_image_view(
    _h: VkDevice,
    info: *const VkImageViewCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkImageView,
) -> VkResult {
    // SAFETY: valid info naming this driver's bound image; valid out pointer.
    unsafe {
        let info = &*info;
        match image_view(handle::<Image>(info.image), info) {
            Ok(v) => *out = new_handle(v),
            Err(why) => {
                eprintln!("[stel-vk] vkCreateImageView: {why}");
                return VK_ERROR_FORMAT_NOT_SUPPORTED;
            }
        }
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_image_view(
    _h: VkDevice,
    v: VkImageView,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's view.
    unsafe { drop_handle::<ImageView>(v) };
}

pub(crate) unsafe extern "system" fn create_buffer_view(
    _h: VkDevice,
    info: *const VkBufferViewCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkBufferView,
) -> VkResult {
    // SAFETY: valid info naming this driver's bound buffer; valid out pointer.
    unsafe {
        let info = &*info;
        let Some(f) = format(info.format).filter(|f| f.block == (1, 1)) else {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        };
        let buf = handle::<Buffer>(info.buffer);
        let range = if info.range == VK_WHOLE_SIZE {
            (buf.size - info.offset) / f.bytes as u64 * f.bytes as u64
        } else {
            info.range
        };
        let Ok(range) = u32::try_from(range) else {
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        };
        let desc = rsrc::texel_buffer(buf.va + info.offset, range, f.bytes, f.img, f.swizzle);
        *out = new_handle(BufferView { desc });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_buffer_view(
    _h: VkDevice,
    v: VkBufferView,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's view.
    unsafe { drop_handle::<BufferView>(v) };
}

pub(crate) unsafe extern "system" fn create_sampler(
    h: VkDevice,
    info: *const VkSamplerCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkSampler,
) -> VkResult {
    // SAFETY: this driver's device; valid info, chain and out pointer.
    unsafe {
        let info = &*info;
        let reduction = find_in_chain(
            info.pNext as *mut _,
            VK_STRUCTURE_TYPE_SAMPLER_REDUCTION_MODE_CREATE_INFO,
        )
        .map_or(VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE, |c| {
            (*c.cast::<VkSamplerReductionModeCreateInfo>()).reductionMode
        });
        let dev = dispatchable::<Device>(h);
        let conformant = dev.shared.props.gc.conformant_trunc_coord;
        // A colour of the sampler's own takes a slot of the table, the
        // four words as they are given, floats and integers alike.
        let custom = matches!(
            border_of(info),
            VK_BORDER_COLOR_FLOAT_CUSTOM_EXT | VK_BORDER_COLOR_INT_CUSTOM_EXT
        );
        let colour = find_in_chain(
            info.pNext as *mut _,
            VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT,
        )
        .filter(|_| custom)
        .map(|c| {
            (*c.cast::<VkSamplerCustomBorderColorCreateInfoEXT>())
                .customBorderColor
                .uint32
        });
        let border = match colour {
            Some(colour) => match dev.shared.borders().take(colour) {
                Some(slot) => Some(slot),
                None => return VK_ERROR_TOO_MANY_OBJECTS,
            },
            None => None,
        };
        let desc = rsrc::sampler(&sampler(info, reduction, conformant, border));
        *out = new_handle(Sampler { desc, border });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_sampler(
    h: VkDevice,
    s: VkSampler,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's device and sampler.
    unsafe {
        if let Some(slot) = drop_handle::<Sampler>(s).and_then(|s| s.border) {
            dispatchable::<Device>(h).shared.borders().give(slot);
        }
    }
}

/// `samplerYcbcrConversion` is not offered, so no conversion is ever asked
/// for; Vulkan 1.1 still names the commands.
pub(crate) unsafe extern "system" fn create_ycbcr_conversion(
    _h: VkDevice,
    _info: *const VkSamplerYcbcrConversionCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    _out: *mut VkSamplerYcbcrConversion,
) -> VkResult {
    VK_ERROR_FEATURE_NOT_PRESENT
}

pub(crate) unsafe extern "system" fn destroy_ycbcr_conversion(
    _h: VkDevice,
    _c: VkSamplerYcbcrConversion,
    _alloc: *const VkAllocationCallbacks,
) {
}

#[cfg(test)]
mod tests {
    use stel_core::iface::MemoryKind;

    use super::*;

    /// Slots go out in order, one given back goes out again before a new
    /// one, and the table's 4096 are all there are.
    #[test]
    fn border_slots_are_held_once_each() {
        let mut b = Borders::new(Memory {
            va: 0,
            bytes: Borders::BYTES,
            cpu: core::ptr::null_mut(),
            handle: 0,
            kind: MemoryKind::Vram,
        });
        assert_eq!((b.slot(), b.slot(), b.slot()), (Some(0), Some(1), Some(2)));
        b.give(1);
        assert_eq!((b.slot(), b.slot()), (Some(1), Some(3)));
        let rest = (4..Borders::SLOTS).all(|n| b.slot() == Some(n));
        assert!(rest && b.slot().is_none());
        b.give(4095);
        assert_eq!((b.slot(), b.slot()), (Some(4095), None));
    }
}
