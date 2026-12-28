use super::cmd::{CommandBuffer, cb};
use super::format_caps_defs::caps;
use super::handle::{Create, Versioned, firsts, handle, slice};
use super::instance::chained;
use super::render::{begin_rendering_on, end_rendering_on};
use super::vk_defs::{
    VK_ATTACHMENT_LOAD_OP_LOAD, VK_ATTACHMENT_STORE_OP_STORE, VK_ATTACHMENT_UNUSED,
    VK_ERROR_UNKNOWN, VK_FRAMEBUFFER_CREATE_IMAGELESS_BIT, VK_RESOLVE_MODE_AVERAGE_BIT,
    VkAttachmentDescription, VkAttachmentReference, VkAttachmentReferenceStencilLayout,
    VkClearValue, VkCommandBuffer, VkDevice, VkExtent2D, VkFramebufferCreateInfo, VkImageLayout,
    VkImageView, VkRect2D, VkRenderPassAttachmentBeginInfo, VkRenderPassBeginInfo,
    VkRenderPassCreateInfo, VkRenderPassCreateInfo2, VkRenderPassMultiviewCreateInfo,
    VkRenderingAttachmentInfo, VkRenderingInfo, VkResolveModeFlagBits, VkResult,
    VkSubpassBeginInfo, VkSubpassContents, VkSubpassDescriptionDepthStencilResolve,
    VkSubpassEndInfo, zeroed,
};

#[derive(Clone, Copy)]
struct DepthResolve {
    attachment: u32,
    depth_mode: VkResolveModeFlagBits,
    stencil_mode: VkResolveModeFlagBits,
}

struct Subpass {
    inputs: Vec<u32>,
    colors: Vec<u32>,
    resolves: Vec<u32>,
    depth: u32,
    depth_resolve: Option<DepthResolve>,
    depth_layout: VkImageLayout,
    stencil_layout: VkImageLayout,
    view_mask: u32,
}

pub(crate) struct RenderPass {
    attachments: Vec<VkAttachmentDescription>,
    subpasses: Vec<Subpass>,
    first_use: Vec<u32>,
}

pub(crate) struct Framebuffer {
    views: Vec<VkImageView>,
    layers: u32,
}

pub(crate) struct InPass {
    pass: *const RenderPass,
    framebuffer: *const Framebuffer,
    subpass: u32,
    area: VkRect2D,
    clears: Vec<VkClearValue>,
    views: Vec<VkImageView>,
}

impl RenderPass {
    fn new(attachments: Vec<VkAttachmentDescription>, subpasses: Vec<Subpass>) -> Self {
        let mut first_use = vec![u32::MAX; attachments.len()];
        for (i, s) in subpasses.iter().enumerate() {
            let ds_resolve = s.depth_resolve.map(|r| r.attachment);
            let used = s.colors.iter().chain(&s.resolves).chain(&s.inputs);
            let used = used.chain([&s.depth]).chain(ds_resolve.as_ref());
            for &a in used.filter(|&&a| a != VK_ATTACHMENT_UNUSED) {
                let f = &mut first_use[a as usize];
                *f = (*f).min(i as u32);
            }
        }
        Self {
            attachments,
            subpasses,
            first_use,
        }
    }
}

macro_rules! subpass {
    ($s:expr) => {{
        let s = $s;
        let depth = firsts(s.pDepthStencilAttachment, 1).next();
        let layout = depth.map_or(0, |r| r.layout);
        Subpass {
            inputs: named(s.pInputAttachments, s.inputAttachmentCount),
            colors: named(s.pColorAttachments, s.colorAttachmentCount),
            resolves: named(s.pResolveAttachments, s.colorAttachmentCount),
            depth: depth.map_or(VK_ATTACHMENT_UNUSED, |r| r.attachment),
            depth_resolve: None,
            depth_layout: layout,
            stencil_layout: layout,
            view_mask: 0,
        }
    }};
}

/// The attachments `n` references name.
///
/// # Safety
/// As `slice`.
unsafe fn named<R: Versioned<First = VkAttachmentReference>>(p: *const R, n: u32) -> Vec<u32> {
    // SAFETY: per the contract above.
    unsafe { firsts(p, n) }.map(|r| r.attachment).collect()
}

impl Create<VkRenderPassCreateInfo> for RenderPass {
    unsafe fn create(_h: VkDevice, info: &VkRenderPassCreateInfo) -> Result<Self, VkResult> {
        // SAFETY: a valid info, whose arrays hold their counts.
        unsafe {
            let views = chained::<VkRenderPassMultiviewCreateInfo>(info.pNext)
                .map_or(&[][..], |m| slice(m.pViewMasks, m.subpassCount));
            let subpasses = slice(info.pSubpasses, info.subpassCount).iter();
            let subpasses = subpasses.enumerate().map(|(i, s)| Subpass {
                view_mask: views.get(i).copied().unwrap_or(0),
                ..subpass!(s)
            });
            let attachments = slice(info.pAttachments, info.attachmentCount);
            Ok(Self::new(attachments.to_vec(), subpasses.collect()))
        }
    }
}

impl Create<VkRenderPassCreateInfo2> for RenderPass {
    unsafe fn create(_h: VkDevice, info: &VkRenderPassCreateInfo2) -> Result<Self, VkResult> {
        // SAFETY: a valid info, whose arrays hold their counts.
        unsafe {
            let subpasses = slice(info.pSubpasses, info.subpassCount).iter();
            let subpasses = subpasses.map(|s| {
                let resolve = chained::<VkSubpassDescriptionDepthStencilResolve>(s.pNext);
                let depth_resolve = resolve.and_then(|r| {
                    let attachment = r.pDepthStencilResolveAttachment.as_ref()?.attachment;
                    (attachment != VK_ATTACHMENT_UNUSED).then_some(DepthResolve {
                        attachment,
                        depth_mode: r.depthResolveMode,
                        stencil_mode: r.stencilResolveMode,
                    })
                });
                let stencil = s.pDepthStencilAttachment.as_ref();
                let stencil =
                    stencil.and_then(|r| chained::<VkAttachmentReferenceStencilLayout>(r.pNext));
                let both = subpass!(s);
                Subpass {
                    view_mask: s.viewMask,
                    depth_resolve,
                    stencil_layout: stencil.map_or(both.stencil_layout, |l| l.stencilLayout),
                    ..both
                }
            });
            let attachments = firsts(info.pAttachments, info.attachmentCount).copied();
            Ok(Self::new(attachments.collect(), subpasses.collect()))
        }
    }
}

pub(crate) unsafe extern "system" fn get_area_granularity<P>(
    _h: VkDevice,
    _p: P,
    out: *mut VkExtent2D,
) {
    let (width, height) = (1, 1);
    // SAFETY: valid out pointer.
    unsafe { *out = VkExtent2D { width, height } };
}

impl Create<VkFramebufferCreateInfo> for Framebuffer {
    unsafe fn create(_h: VkDevice, info: &VkFramebufferCreateInfo) -> Result<Self, VkResult> {
        let views = if info.flags & VK_FRAMEBUFFER_CREATE_IMAGELESS_BIT != 0 {
            Vec::new()
        } else {
            // SAFETY: one that is not imageless holds the views it counts.
            unsafe { slice(info.pAttachments, info.attachmentCount) }.to_vec()
        };
        Ok(Self {
            views,
            layers: info.layers.max(1),
        })
    }
}

fn attachment(at: &InPass, a: u32, stencil: bool) -> VkRenderingAttachmentInfo {
    let mut info: VkRenderingAttachmentInfo = zeroed();
    info.loadOp = VK_ATTACHMENT_LOAD_OP_LOAD;
    info.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
    if a == VK_ATTACHMENT_UNUSED {
        return info;
    }
    // SAFETY: a pass and framebuffer outlive the recording inside them.
    let (pass, fb) = unsafe { (&*at.pass, &*at.framebuffer) };
    let d = &pass.attachments[a as usize];
    let views = if at.views.is_empty() {
        &fb.views
    } else {
        &at.views
    };
    info.imageView = views[a as usize];
    if pass.first_use[a as usize] == at.subpass {
        info.loadOp = if stencil { d.stencilLoadOp } else { d.loadOp };
        if let Some(&value) = at.clears.get(a as usize) {
            info.clearValue = value;
        }
    }
    info
}

fn begin_subpass(c: &mut CommandBuffer, at: InPass) {
    // SAFETY: the pass outlives the recording.
    let pass = unsafe { &*at.pass };
    let s = &pass.subpasses[at.subpass as usize];
    let colors: Vec<VkRenderingAttachmentInfo> = s
        .colors
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            let mut info = attachment(&at, a, false);
            let resolve = s.resolves.get(i).copied().unwrap_or(VK_ATTACHMENT_UNUSED);
            if resolve != VK_ATTACHMENT_UNUSED {
                info.resolveMode = VK_RESOLVE_MODE_AVERAGE_BIT;
                info.resolveImageView = attachment(&at, resolve, false).imageView;
            }
            info
        })
        .collect();
    let aspects_of = |a: u32| {
        (a != VK_ATTACHMENT_UNUSED)
            .then(|| caps(pass.attachments[a as usize].format))
            .flatten()
            .map_or((false, false), |c| (c.depth.is_some(), c.stencil))
    };
    let (has_depth, has_stencil) = aspects_of(s.depth);
    let mut depth = attachment(&at, s.depth, false);
    depth.imageLayout = s.depth_layout;
    let mut stencil = attachment(&at, s.depth, true);
    stencil.imageLayout = s.stencil_layout;
    if let Some(res) = s.depth_resolve {
        let (res_depth, res_stencil) = aspects_of(res.attachment);
        let resolve_view = attachment(&at, res.attachment, false).imageView;
        if res_depth && res.depth_mode != 0 {
            depth.resolveMode = res.depth_mode;
            depth.resolveImageView = resolve_view;
        }
        if res_stencil && res.stencil_mode != 0 {
            stencil.resolveMode = res.stencil_mode;
            stencil.resolveImageView = resolve_view;
        }
    }
    let mut info: VkRenderingInfo = zeroed();
    info.renderArea = at.area;
    // SAFETY: framebuffer outlives the recording.
    let fb_layers = unsafe { (*at.framebuffer).layers };
    info.layerCount = if s.view_mask != 0 { 1 } else { fb_layers };
    info.viewMask = s.view_mask;
    info.colorAttachmentCount = colors.len() as u32;
    info.pColorAttachments = colors.as_ptr();
    if has_depth {
        info.pDepthAttachment = &depth;
    }
    if has_stencil {
        info.pStencilAttachment = &stencil;
    }
    // SAFETY: the info names this driver's views, alive while it records.
    unsafe { begin_rendering_on(c, &info) };
    c.pass = Some(at);
}

pub(crate) unsafe extern "system" fn cmd_begin_render_pass(
    h: VkCommandBuffer,
    info: *const VkRenderPassBeginInfo,
    _contents: VkSubpassContents,
) {
    // SAFETY: valid begin info naming this driver's pass and framebuffer.
    let at = unsafe {
        let info = &*info;
        let views = chained::<VkRenderPassAttachmentBeginInfo>(info.pNext)
            .map_or(&[][..], |a| slice(a.pAttachments, a.attachmentCount))
            .to_vec();
        InPass {
            pass: handle::<RenderPass>(info.renderPass),
            framebuffer: handle::<Framebuffer>(info.framebuffer),
            subpass: 0,
            area: info.renderArea,
            clears: slice(info.pClearValues, info.clearValueCount).to_vec(),
            views,
        }
    };
    // SAFETY: this driver's command buffer.
    begin_subpass(unsafe { cb(h) }, at);
}

pub(crate) unsafe extern "system" fn cmd_next_subpass(
    h: VkCommandBuffer,
    _contents: VkSubpassContents,
) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    match c.pass.take() {
        Some(mut at) => {
            end_rendering_on(c);
            at.subpass += 1;
            begin_subpass(c, at);
        }
        None => c.fail(VK_ERROR_UNKNOWN, "next subpass outside a render pass"),
    }
}

pub(crate) unsafe extern "system" fn cmd_end_render_pass(h: VkCommandBuffer) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    c.pass = None;
    end_rendering_on(c);
}

pub(crate) unsafe extern "system" fn cmd_begin_render_pass2(
    h: VkCommandBuffer,
    begin: *const VkRenderPassBeginInfo,
    sub: *const VkSubpassBeginInfo,
) {
    // SAFETY: forwarded; `sub` is valid.
    unsafe { cmd_begin_render_pass(h, begin, (*sub).contents) }
}

pub(crate) unsafe extern "system" fn cmd_next_subpass2(
    h: VkCommandBuffer,
    begin: *const VkSubpassBeginInfo,
    _end: *const VkSubpassEndInfo,
) {
    // SAFETY: forwarded; `begin` is valid.
    unsafe { cmd_next_subpass(h, (*begin).contents) }
}

pub(crate) unsafe extern "system" fn cmd_end_render_pass2(
    h: VkCommandBuffer,
    _end: *const VkSubpassEndInfo,
) {
    // SAFETY: forwarded.
    unsafe { cmd_end_render_pass(h) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE, VkSubpassDescription,
    };

    #[test]
    fn subpasses_load_with_the_attachments_own_op_once() {
        let mut d: VkAttachmentDescription = zeroed();
        d.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
        d.stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
        let r = VkAttachmentReference {
            attachment: 0,
            layout: 0,
        };
        let mut s: VkSubpassDescription = zeroed();
        s.colorAttachmentCount = 1;
        s.pColorAttachments = &r;
        let subpasses = [s, s];
        let mut info: VkRenderPassCreateInfo = zeroed();
        info.attachmentCount = 1;
        info.pAttachments = &d;
        info.subpassCount = 2;
        info.pSubpasses = subpasses.as_ptr();
        let fb = Framebuffer {
            views: vec![0x77],
            layers: 1,
        };
        // SAFETY: a valid info.
        let made = unsafe { RenderPass::create(core::ptr::null_mut(), &info) };
        let pass = made.unwrap();
        let at = |subpass| InPass {
            pass: &pass,
            framebuffer: &fb,
            subpass,
            area: zeroed(),
            clears: Vec::new(),
            views: Vec::new(),
        };
        let first = attachment(&at(0), 0, false);
        assert_eq!(
            (first.imageView, first.loadOp),
            (0x77, VK_ATTACHMENT_LOAD_OP_CLEAR)
        );
        assert_eq!(
            attachment(&at(0), 0, true).loadOp,
            VK_ATTACHMENT_LOAD_OP_DONT_CARE
        );
        assert_eq!(
            attachment(&at(1), 0, false).loadOp,
            VK_ATTACHMENT_LOAD_OP_LOAD
        );
        assert_eq!(attachment(&at(1), VK_ATTACHMENT_UNUSED, false).imageView, 0);
    }
}
