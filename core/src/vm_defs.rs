//! GFX12 page-table entry flags and memory types.
//!
//! Generated mechanically from Linux v7.3 (c03c1a14507dfaf8b856c2608f9ac216021fc222).
//! Source headers:
//! - `drivers/gpu/drm/amd/amdgpu/amdgpu_vm.h`
//! - `drivers/gpu/drm/amd/include/soc24_enum.h`
//!
//! Upstream's copyright and license notice is in `NOTICE`.

#![allow(dead_code)]

pub const AMDGPU_PTE_VALID: u64 = 0x0000000000000001;
pub const AMDGPU_PTE_EXECUTABLE: u64 = 0x0000000000000010;
pub const AMDGPU_PTE_READABLE: u64 = 0x0000000000000020;
pub const AMDGPU_PTE_WRITEABLE: u64 = 0x0000000000000040;
pub const AMDGPU_PTE_IS_PTE: u64 = 0x8000000000000000;
pub const AMDGPU_PDE_PTE_GFX12: u64 = 0x8000000000000000;

pub const MTYPE_NC: u64 = 0x0000000000000000;
pub const MTYPE_UC: u64 = 0x0000000000000003;
