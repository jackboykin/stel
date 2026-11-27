//! The debt lists. Each starts as what the tree held the day its rule
//! arrived, and only shrinks: the lint fails when the tree holds something a
//! list does not allow, and when a list allows something the tree no longer
//! holds.

use std::collections::BTreeMap;

pub(crate) struct List {
    /// The constant that holds the entries, and its file.
    pub name: &'static str,
    /// What an entry counts, as the failure message says it.
    pub what: &'static str,
    /// What to do instead of growing the list.
    pub instead: &'static str,
}

/// A list of names allows each once.
pub(crate) fn once(names: &[&'static str]) -> BTreeMap<&'static str, usize> {
    names.iter().map(|&n| (n, 1)).collect()
}

/// Kbuild compiles this file as the kernel module's crate root; cargo never sees it.
pub(crate) const KBUILD_ROOT: &str = "hosts/linux/host.rs";

pub(crate) const UNSAFE: List = List {
    name: "UNSAFE_FILES in tools/lint/src/debt.rs",
    what: "`unsafe`",
    instead: "Decode the raw thing once in a file already on the list and pass safe values from there.",
};
pub(crate) const UNSAFE_FILES: &[&str] = &[
    "core/src/device.rs",
    "core/src/iface.rs",
    "core/src/mes/v12_0.rs",
    "core/src/mock.rs",
    "core/src/platform.rs",
    "core/src/tests.rs",
    "core/src/vm.rs",
    "diff/src/runner.rs",
    "hosts/drm/src/lib.rs",
    "hosts/drm/src/main.rs",
    "hosts/drm/src/uapi.rs",
    "hosts/linux/card.rs",
    "hosts/linux/ioctl.rs",
    "hosts/linux/platform.rs",
    "hosts/mock/src/lib.rs",
    "hosts/vfio/src/lib.rs",
    "hosts/vfio/src/main.rs",
    "hosts/vfio/src/vfio.rs",
    "vk/check/src/main.rs",
    "vk/src/advert.rs",
    "vk/src/cmd.rs",
    "vk/src/descriptor.rs",
    "vk/src/device.rs",
    "vk/src/draw.rs",
    "vk/src/event.rs",
    "vk/src/handle.rs",
    "vk/src/icd.rs",
    "vk/src/instance.rs",
    "vk/src/internal.rs",
    "vk/src/lib.rs",
    "vk/src/memory.rs",
    "vk/src/pass.rs",
    "vk/src/physical.rs",
    "vk/src/pipeline_cache.rs",
    "vk/src/query.rs",
    "vk/src/render.rs",
    "vk/src/resource.rs",
    "vk/src/shader.rs",
    "vk/src/surface.rs",
    "vk/src/swapchain.rs",
    "vk/src/sync.rs",
    "vk/defs/src/defs.rs",
    "vk/src/view.rs",
    "vk/src/wayland.rs",
];

pub(crate) const OS: List = List {
    name: "OS_FILES in tools/lint/src/debt.rs",
    what: "a touch of the OS outside tests (std's env, fs, io, net, os, process, thread or time, or an extern block)",
    instead: "Take what is needed as an argument, or go through a file already on the list.",
};
pub(crate) const OS_FILES: &[&str] = &[
    "core/src/mock.rs",
    "diff/src/case.rs",
    "diff/src/compare.rs",
    "diff/src/main.rs",
    "diff/src/runner.rs",
    "diff/src/simrun.rs",
    "diff/src/stage.rs",
    "hosts/drm/src/lib.rs",
    "hosts/drm/src/main.rs",
    "hosts/drm/src/uapi.rs",
    "hosts/linux/card.rs",
    "hosts/linux/ioctl.rs",
    "hosts/mock/src/lib.rs",
    "hosts/vfio/src/lib.rs",
    "hosts/vfio/src/main.rs",
    "hosts/vfio/src/vfio.rs",
    "tools/lint/src/main.rs",
    "vk/check/src/main.rs",
    "vk/src/advert.rs",
    "vk/src/cmd.rs",
    "vk/src/lib.rs",
    "vk/src/swapchain.rs",
    "vk/src/sync.rs",
    "vk/src/wayland.rs",
];

pub(crate) const TRANSMUTE: List = List {
    name: "TRANSMUTES in tools/lint/src/debt.rs",
    what: "`transmute`",
    instead: "Convert through a function that names both types: `from_bits`, `from_ne_bytes`, a pointer cast.",
};
pub(crate) const TRANSMUTES: &[(&str, usize)] = &[
    ("diff/src/runner.rs", 3),
    ("vk/check/src/main.rs", 4),
    ("vk/src/wayland.rs", 1),
];

pub(crate) const DEEP: List = List {
    name: "DEEPS in tools/lint/src/debt.rs",
    what: "a level of control flow past the fourth in one function",
    instead: "Leave the outer levels early, or give the inner ones a function that names what they do.",
};
pub(crate) const DEEPS: &[(&str, usize)] = &[
    ("compiler/src/gfx12/emit.rs: emit_function", 1),
    ("compiler/src/gfx12/emit.rs: new", 1),
    (
        "compiler/src/gfx12/hazardcheck.rs: check_and_step_valu_read_sgpr",
        1,
    ),
    ("compiler/src/opt.rs: fold_constants_and_offsets", 2),
    ("compiler/src/opt.rs: widen_buffer_ops", 1),
    ("compiler/src/regalloc.rs: linear_scan", 1),
    ("compiler/src/regcheck.rs: build_cfg", 1),
    ("compiler/src/regcheck.rs: verify_edges", 1),
    ("core/src/mock/model.rs: exec_packets", 1),
    ("core/src/mock/model.rs: process_mes_ring", 1),
    ("vk/src/shader.rs: create_graphics_pipelines", 2),
];

pub(crate) const ASK: List = List {
    name: "ASKS in tools/lint/src/debt.rs",
    what: "a symbol the module's Rust half leaves undefined",
    instead: "If the driver has to ask the kernel, the glue or `core` for it, add it to the list. If it is a panic, make the code that reaches it total.",
};
pub(crate) const ASKS: &[&str] = &[
    "<core::ffi::c_str::CStr>::from_bytes_with_nul",
    "<core::fmt::Arguments as kernel::fmt::Display>::fmt",
    "<core::fmt::Formatter>::write_str",
    "<kernel::firmware::Firmware as core::ops::drop::Drop>::drop",
    "<kernel::firmware::Firmware>::request",
    "<kernel::uaccess::UserSliceReader>::read_slice",
    "<kernel::uaccess::UserSliceWriter>::write_slice",
    "<str as core::fmt::Display>::fmt",
    "<u16 as core::fmt::Display>::fmt",
    "<u16 as kernel::fmt::Display>::fmt",
    "<u32 as core::fmt::LowerHex>::fmt",
    "<u64 as core::fmt::Display>::fmt",
    "<u64 as core::fmt::LowerHex>::fmt",
    "<u8 as core::fmt::Display>::fmt",
    "<u8 as kernel::fmt::Display>::fmt",
    "__x86_return_thunk",
    "core::fmt::write",
    "core::slice::memchr::memchr_aligned",
    "core::str::converts::from_utf8",
    "dma_alloc_attrs",
    "dma_free_attrs",
    "kernel::print::call_printk",
    "kernel::print::format_strings::ERR",
    "kernel::print::format_strings::INFO",
    "kernel::print::format_strings::WARNING",
    "memcpy",
    "memset",
    "msleep",
    "mutex_lock",
    "mutex_unlock",
    "pci_read_config_dword",
    "pci_read_config_word",
    "pci_write_config_dword",
    "pci_write_config_word",
    "rust_helper___mutex_init",
    "rust_helper_krealloc_node_align",
    "rust_helper_mutex_assert_is_held",
    "rust_helper_udelay",
    "stel_glue_bo_create",
    "stel_glue_bo_lookup",
    "stel_glue_card",
    "stel_glue_fence_bo_create",
    "stel_glue_fence_bo_get",
    "stel_glue_fence_bo_put",
    "stel_glue_fence_bo_release",
    "stel_glue_open",
    "stel_glue_schedule_reset",
    "stel_glue_sync_file",
    "stel_glue_wait",
];

pub(crate) const PANIC: List = List {
    name: "PANIC_SITES in tools/lint/src/debt.rs",
    what: "a place in the source that can panic",
    instead: "Make the new site total: `checked_`, `wrapping_` or widened arithmetic, `get`, a length the type carries.",
};
pub(crate) const PANIC_SITES: &[(&str, usize)] = &[
    ("core::panicking::panic_bounds_check", 7),
    ("core::panicking::panic_const::panic_const_add_overflow", 70),
    ("core::panicking::panic_const::panic_const_mul_overflow", 7),
    ("core::panicking::panic_const::panic_const_shl_overflow", 1),
    ("core::panicking::panic_const::panic_const_sub_overflow", 6),
    ("core::slice::index::slice_index_fail", 7),
];

pub(crate) const SURVIVOR: List = List {
    name: "tools/lint/src/survivors.txt",
    what: "a mutant no test notices",
    instead: "Pin the behaviour it breaks with a test that fails on it, or, if no behaviour changes, write the code so the mutant cannot be made.",
};
