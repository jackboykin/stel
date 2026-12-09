use core::ffi::c_void;

use super::cmd::cb;
use super::format_caps_defs::caps;
use super::handle::{drop_handle, handle, new_handle, slice};
use super::instance::find_in_chain;
use super::render::{begin_rendering_on, end_rendering_on};
use super::vk_defs::{
    VK_ATTACHMENT_LOAD_OP_LOAD, VK_ATTACHMENT_STORE_OP_STORE, VK_ATTACHMENT_UNUSED,
    VK_ERROR_UNKNOWN, VK_FRAMEBUFFER_CREATE_IMAGELESS_BIT, VK_RESOLVE_MODE_AVERAGE_BIT,
    VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_STENCIL_LAYOUT,
    VK_STRUCTURE_TYPE_RENDER_PASS_ATTACHMENT_BEGIN_INFO,
    VK_STRUCTURE_TYPE_RENDER_PASS_MULTIVIEW_CREATE_INFO,
    VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, VK_STRUCTURE_TYPE_RENDERING_INFO,
    VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_DEPTH_STENCIL_RESOLVE, VK_SUCCESS, VkAllocationCallbacks,
    VkAttachmentDescription, VkAttachmentReference, VkAttachmentReference2,
    VkAttachmentReferenceStencilLayout, VkClearValue, VkCommandBuffer, VkDevice, VkExtent2D,
    VkFramebuffer, VkFramebufferCreateInfo, VkImageLayout, VkImageView, VkRect2D, VkRenderPass,
    VkRenderPassAttachmentBeginInfo, VkRenderPassBeginInfo, VkRenderPassCreateInfo,
    VkRenderPassCreateInfo2, VkRenderPassMultiviewCreateInfo, VkRenderingAreaInfo,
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

const MAX_PASS_CLEARS: usize = 16;
const MAX_PASS_VIEWS: usize = 32;

#[derive(Clone, Copy)]
pub(crate) struct InPass {
    pass: *const RenderPass,
    framebuffer: *const Framebuffer,
    subpass: u32,
    area: VkRect2D,
    clear_values: [VkClearValue; MAX_PASS_CLEARS],
    clear_count: u32,
    views: [VkImageView; MAX_PASS_VIEWS],
    view_count: u32,
}

fn render_pass(
    attachments: Vec<VkAttachmentDescription>,
    subpasses: Vec<(Subpass, Vec<u32>)>,
) -> RenderPass {
    let mut first_use = vec![u32::MAX; attachments.len()];
    for (i, (s, inputs)) in subpasses.iter().enumerate() {
        let ds_resolve = s.depth_resolve.map(|r| r.attachment);
        let used = s
            .colors
            .iter()
            .chain(&s.resolves)
            .chain([&s.depth])
            .chain(ds_resolve.as_ref())
            .chain(inputs);
        for &a in used.filter(|&&a| a != VK_ATTACHMENT_UNUSED) {
            let f = &mut first_use[a as usize];
            *f = (*f).min(i as u32);
        }
    }
    RenderPass {
        attachments,
        subpasses: subpasses.into_iter().map(|(s, _)| s).collect(),
        first_use,
    }
}

pub(crate) unsafe extern "system" fn create_render_pass(
    _h: VkDevice,
    info: *const VkRenderPassCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkRenderPass,
) -> VkResult {
    // SAFETY: valid info and out pointer; its arrays hold their counts.
    unsafe {
        let info = &*info;
        let refs = |p, n| {
            slice(p, n)
                .iter()
                .map(|r: &VkAttachmentReference| r.attachment)
                .collect::<Vec<u32>>()
        };
        let views = find_in_chain(
            info.pNext as *mut c_void,
            VK_STRUCTURE_TYPE_RENDER_PASS_MULTIVIEW_CREATE_INFO,
        )
        .map(|m| &*m.cast::<VkRenderPassMultiviewCreateInfo>())
        .map_or(&[][..], |m| slice(m.pViewMasks, m.subpassCount));
        let subpasses = slice(info.pSubpasses, info.subpassCount)
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let sub = Subpass {
                    view_mask: views.get(i).copied().unwrap_or(0),
                    colors: refs(s.pColorAttachments, s.colorAttachmentCount),
                    resolves: if s.pResolveAttachments.is_null() {
                        Vec::new()
                    } else {
                        refs(s.pResolveAttachments, s.colorAttachmentCount)
                    },
                    depth: s
                        .pDepthStencilAttachment
                        .as_ref()
                        .map_or(VK_ATTACHMENT_UNUSED, |r| r.attachment),
                    depth_resolve: None,
                    depth_layout: s.pDepthStencilAttachment.as_ref().map_or(0, |r| r.layout),
                    stencil_layout: s.pDepthStencilAttachment.as_ref().map_or(0, |r| r.layout),
                };
                (sub, refs(s.pInputAttachments, s.inputAttachmentCount))
            })
            .collect();
        let attachments = slice(info.pAttachments, info.attachmentCount).to_vec();
        *out = new_handle(render_pass(attachments, subpasses));
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn create_render_pass2(
    _h: VkDevice,
    info: *const VkRenderPassCreateInfo2,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkRenderPass,
) -> VkResult {
    // SAFETY: valid info and out pointer; its arrays hold their counts.
    unsafe {
        let info = &*info;
        let refs = |p, n| {
            slice(p, n)
                .iter()
                .map(|r: &VkAttachmentReference2| r.attachment)
                .collect::<Vec<u32>>()
        };
        let mut subpasses = Vec::new();
        for s in slice(info.pSubpasses, info.subpassCount) {
            let depth_resolve = find_in_chain(
                s.pNext as *mut c_void,
                VK_STRUCTURE_TYPE_SUBPASS_DESCRIPTION_DEPTH_STENCIL_RESOLVE,
            )
            .and_then(|p| {
                let r = &*p.cast::<VkSubpassDescriptionDepthStencilResolve>();
                let att = r.pDepthStencilResolveAttachment.as_ref()?.attachment;
                (att != VK_ATTACHMENT_UNUSED).then_some(DepthResolve {
                    attachment: att,
                    depth_mode: r.depthResolveMode,
                    stencil_mode: r.stencilResolveMode,
                })
            });
            let sub = Subpass {
                view_mask: s.viewMask,
                colors: refs(s.pColorAttachments, s.colorAttachmentCount),
                resolves: if s.pResolveAttachments.is_null() {
                    Vec::new()
                } else {
                    refs(s.pResolveAttachments, s.colorAttachmentCount)
                },
                depth: s
                    .pDepthStencilAttachment
                    .as_ref()
                    .map_or(VK_ATTACHMENT_UNUSED, |r| r.attachment),
                depth_resolve,
                depth_layout: s.pDepthStencilAttachment.as_ref().map_or(0, |r| r.layout),
                stencil_layout: s.pDepthStencilAttachment.as_ref().map_or(0, |r| {
                    find_in_chain(
                        r.pNext as *mut c_void,
                        VK_STRUCTURE_TYPE_ATTACHMENT_REFERENCE_STENCIL_LAYOUT,
                    )
                    .map_or(r.layout, |sl| {
                        (*sl.cast::<VkAttachmentReferenceStencilLayout>()).stencilLayout
                    })
                }),
            };
            subpasses.push((sub, refs(s.pInputAttachments, s.inputAttachmentCount)));
        }
        let attachments = slice(info.pAttachments, info.attachmentCount)
            .iter()
            .map(|a| VkAttachmentDescription {
                flags: a.flags,
                format: a.format,
                samples: a.samples,
                loadOp: a.loadOp,
                storeOp: a.storeOp,
                stencilLoadOp: a.stencilLoadOp,
                stencilStoreOp: a.stencilStoreOp,
                initialLayout: a.initialLayout,
                finalLayout: a.finalLayout,
            })
            .collect();
        *out = new_handle(render_pass(attachments, subpasses));
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_render_pass(
    _h: VkDevice,
    p: VkRenderPass,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's render pass.
    unsafe { drop_handle::<RenderPass>(p) };
}

/// Any render area is as fast as any other.
pub(crate) unsafe extern "system" fn get_render_area_granularity(
    _h: VkDevice,
    _p: VkRenderPass,
    out: *mut VkExtent2D,
) {
    // SAFETY: valid out pointer.
    unsafe {
        *out = VkExtent2D {
            width: 1,
            height: 1,
        }
    };
}

pub(crate) unsafe extern "system" fn get_rendering_area_granularity(
    _h: VkDevice,
    _info: *const VkRenderingAreaInfo,
    out: *mut VkExtent2D,
) {
    // SAFETY: valid out pointer.
    unsafe {
        *out = VkExtent2D {
            width: 1,
            height: 1,
        }
    };
}

pub(crate) unsafe extern "system" fn create_framebuffer(
    _h: VkDevice,
    info: *const VkFramebufferCreateInfo,
    _alloc: *const VkAllocationCallbacks,
    out: *mut VkFramebuffer,
) -> VkResult {
    // SAFETY: valid info and out pointer; `pAttachments` holds the count unless imageless.
    unsafe {
        let info = &*info;
        let views = if info.flags & VK_FRAMEBUFFER_CREATE_IMAGELESS_BIT != 0 {
            Vec::new()
        } else {
            slice(info.pAttachments, info.attachmentCount).to_vec()
        };
        *out = new_handle(Framebuffer {
            views,
            layers: info.layers.max(1),
        });
    }
    VK_SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_framebuffer(
    _h: VkDevice,
    f: VkFramebuffer,
    _alloc: *const VkAllocationCallbacks,
) {
    // SAFETY: this driver's framebuffer.
    unsafe { drop_handle::<Framebuffer>(f) };
}

fn attachment(at: &InPass, a: u32, stencil: bool) -> VkRenderingAttachmentInfo {
    let mut info: VkRenderingAttachmentInfo = zeroed();
    info.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO;
    info.loadOp = VK_ATTACHMENT_LOAD_OP_LOAD;
    info.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
    if a == VK_ATTACHMENT_UNUSED {
        return info;
    }
    // SAFETY: a pass and framebuffer outlive the recording inside them.
    let (pass, fb) = unsafe { (&*at.pass, &*at.framebuffer) };
    let d = &pass.attachments[a as usize];
    info.imageView = if at.view_count > 0 {
        at.views[a as usize]
    } else {
        fb.views[a as usize]
    };
    if pass.first_use[a as usize] == at.subpass {
        info.loadOp = if stencil { d.stencilLoadOp } else { d.loadOp };
        if a < at.clear_count && (a as usize) < MAX_PASS_CLEARS {
            info.clearValue = at.clear_values[a as usize];
        }
    }
    info
}

fn begin_subpass(h: VkCommandBuffer, at: InPass) {
    // SAFETY: this driver's command buffer; the pass outlives the recording.
    let (c, pass) = unsafe { (cb(h), &*at.pass) };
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
    info.sType = VK_STRUCTURE_TYPE_RENDERING_INFO;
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
    c.state.pass = Some(at);
}

pub(crate) unsafe extern "system" fn cmd_begin_render_pass(
    h: VkCommandBuffer,
    info: *const VkRenderPassBeginInfo,
    _contents: VkSubpassContents,
) {
    // SAFETY: valid begin info naming this driver's pass and framebuffer.
    let at = unsafe {
        let info = &*info;
        let mut clear_values: [VkClearValue; MAX_PASS_CLEARS] = zeroed();
        let clear_count = if info.pClearValues.is_null() {
            0
        } else {
            let n = (info.clearValueCount as usize).min(MAX_PASS_CLEARS);
            clear_values[..n].copy_from_slice(slice(info.pClearValues, n as u32));
            n as u32
        };
        let mut views = [0 as VkImageView; MAX_PASS_VIEWS];
        let view_count = if let Some(p) = find_in_chain(
            info.pNext as *mut c_void,
            VK_STRUCTURE_TYPE_RENDER_PASS_ATTACHMENT_BEGIN_INFO,
        ) {
            let att = &*p.cast::<VkRenderPassAttachmentBeginInfo>();
            let n = (att.attachmentCount as usize).min(MAX_PASS_VIEWS);
            views[..n].copy_from_slice(slice(att.pAttachments, n as u32));
            n as u32
        } else {
            0
        };
        InPass {
            pass: handle::<RenderPass>(info.renderPass),
            framebuffer: handle::<Framebuffer>(info.framebuffer),
            subpass: 0,
            area: info.renderArea,
            clear_values,
            clear_count,
            views,
            view_count,
        }
    };
    begin_subpass(h, at);
}

pub(crate) unsafe extern "system" fn cmd_next_subpass(
    h: VkCommandBuffer,
    _contents: VkSubpassContents,
) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    match c.state.pass {
        Some(at) => {
            end_rendering_on(c);
            begin_subpass(
                h,
                InPass {
                    subpass: at.subpass + 1,
                    ..at
                },
            );
        }
        None => c.fail(VK_ERROR_UNKNOWN, "next subpass outside a render pass"),
    }
}

pub(crate) unsafe extern "system" fn cmd_end_render_pass(h: VkCommandBuffer) {
    // SAFETY: this driver's command buffer.
    let c = unsafe { cb(h) };
    c.state.pass = None;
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
        let (mut pass, fb) = (
            0,
            Framebuffer {
                views: vec![0x77],
                layers: 1,
            },
        );
        // SAFETY: valid info; the handle is dropped below.
        unsafe { create_render_pass(core::ptr::null_mut(), &info, core::ptr::null(), &mut pass) };
        let at = |subpass| InPass {
            // SAFETY: the handle just made.
            pass: unsafe { handle::<RenderPass>(pass) },
            framebuffer: &fb,
            subpass,
            area: zeroed(),
            clear_values: zeroed(),
            clear_count: 0,
            views: [0; MAX_PASS_VIEWS],
            view_count: 0,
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
        // SAFETY: this test's pass.
        unsafe { destroy_render_pass(core::ptr::null_mut(), pass, core::ptr::null()) };
    }
}
