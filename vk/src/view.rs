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
use super::handle::{Create, dispatchable, drop_handle, handle};
use super::instance::chained;
use super::memory::write_words;
use super::resource::{Buffer, Image};
use super::vk_defs::{
    VK_BORDER_COLOR_FLOAT_CUSTOM_EXT, VK_BORDER_COLOR_INT_CUSTOM_EXT, VK_ERROR_FEATURE_NOT_PRESENT,
    VK_ERROR_FORMAT_NOT_SUPPORTED, VK_ERROR_TOO_MANY_OBJECTS,
    VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE, VK_WHOLE_SIZE, VkAllocationCallbacks,
    VkBufferViewCreateInfo, VkDevice, VkFormat, VkImage, VkImageViewCreateInfo, VkResult,
    VkSampler, VkSamplerCreateInfo, VkSamplerCustomBorderColorCreateInfoEXT,
    VkSamplerReductionModeCreateInfo, VkSamplerYcbcrConversion, VkSamplerYcbcrConversionCreateInfo,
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

impl Create<VkImageViewCreateInfo> for ImageView {
    unsafe fn create(_h: VkDevice, info: &VkImageViewCreateInfo) -> Result<Self, VkResult> {
        // SAFETY: a valid info naming this driver's bound image.
        image_view(unsafe { handle::<Image>(info.image) }, info).map_err(|why| {
            eprintln!("[stel-vk] vkCreateImageView: {why}");
            VK_ERROR_FORMAT_NOT_SUPPORTED
        })
    }
}

impl Create<VkBufferViewCreateInfo> for BufferView {
    unsafe fn create(_h: VkDevice, info: &VkBufferViewCreateInfo) -> Result<Self, VkResult> {
        let f = format(info.format).filter(|f| f.block == (1, 1));
        let f = f.ok_or(VK_ERROR_FORMAT_NOT_SUPPORTED)?;
        // SAFETY: a valid info naming this driver's bound buffer.
        let buf = unsafe { handle::<Buffer>(info.buffer) };
        let range = if info.range == VK_WHOLE_SIZE {
            (buf.size - info.offset) / f.bytes as u64 * f.bytes as u64
        } else {
            info.range
        };
        let range = u32::try_from(range).map_err(|_| VK_ERROR_FORMAT_NOT_SUPPORTED)?;
        let desc = rsrc::texel_buffer(buf.va + info.offset, range, f.bytes, f.img, f.swizzle);
        Ok(Self { desc })
    }
}

impl Create<VkSamplerCreateInfo> for Sampler {
    unsafe fn create(h: VkDevice, info: &VkSamplerCreateInfo) -> Result<Self, VkResult> {
        // SAFETY: this driver's device.
        let dev = unsafe { dispatchable::<Device>(h) };
        // SAFETY: a valid info, with its chain.
        let mode = unsafe { chained::<VkSamplerReductionModeCreateInfo>(info.pNext) };
        // SAFETY: as above.
        let own = unsafe { chained::<VkSamplerCustomBorderColorCreateInfoEXT>(info.pNext) };
        let reduction = mode.map_or(VK_SAMPLER_REDUCTION_MODE_WEIGHTED_AVERAGE, |m| {
            m.reductionMode
        });
        let conformant = dev.shared.props.gc.conformant_trunc_coord;
        // A colour of the sampler's own takes a slot of the table, the
        // four words as they are given, floats and integers alike.
        let custom = matches!(
            border_of(info),
            VK_BORDER_COLOR_FLOAT_CUSTOM_EXT | VK_BORDER_COLOR_INT_CUSTOM_EXT
        );
        let mut border = None;
        if let Some(own) = own.filter(|_| custom) {
            // SAFETY: each member of the union is its four words.
            let slot = dev
                .shared
                .borders()
                .take(unsafe { own.customBorderColor.uint32 });
            border = Some(slot.ok_or(VK_ERROR_TOO_MANY_OBJECTS)?);
        }
        let desc = rsrc::sampler(&sampler(info, reduction, conformant, border));
        Ok(Self { desc, border })
    }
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
