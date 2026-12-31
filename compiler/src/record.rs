use alloc::string::String;
use alloc::vec::Vec;

use crate::WaveSize;

pub const MAX_SETS: usize = 4;

pub const MAX_PUSH_CONSTANT_BYTES: u32 = 256;

/// Hardware limit on `COMPUTE_USER_DATA_0..15` on GFX12.
pub const MAX_COMPUTE_USER_SGPRS: u8 = 16;

/// Hardware limit on `SPI_SHADER_USER_DATA_{GS,PS}_0..31` on GFX12.
pub const MAX_GRAPHICS_USER_SGPRS: u8 = 32;

pub const MAX_COLOR_TARGETS: usize = 8;

/// A vertex input location's entry in the vertex table, in dwords: the
/// attribute's buffer descriptor (0..4); how its instance index divides,
/// `(index + increment) * multiplier >> 32 >> shift` as multiplier,
/// increment and shift (4..7); and whether it steps per instance rather
/// than per vertex (7).
pub const VERTEX_ENTRY_DWORDS: usize = 8;

/// The same of a shader that splits any input (`Spec::split_inputs`): a
/// descriptor for each component, read as its first (0..16), or the
/// attribute's own (0..4) if it is not split; and how it steps (16..20).
pub const SPLIT_ENTRY_DWORDS: usize = 20;

/// Transform feedback buffers a vertex shader may write.
pub const XFB_BUFFERS: usize = 4;

/// Dwords of the transform feedback table the driver uploads for a draw:
/// buffer `b`'s raw buffer descriptor at `4b..4b + 4`, its byte count what
/// binding `b` holds, and 0 when nothing is bound there or transform
/// feedback is not active; the state block's 64-bit address at 16; the
/// vertices a primitive of the draw has (1, 2 or 3) at 18; zero at 19.
///
/// The state block is 48 bytes, 64-byte aligned: `{ ordered_id: u32,
/// claimed: u32 }` for each buffer, `claimed` the bytes subgroups have
/// claimed in it, then each buffer's written end, the offset past the last
/// vertex written. The driver zeroes it and resets `GE_GS_ORDERED_ID_BASE`
/// when transform feedback begins, sets both counts of a resumed buffer
/// from its counter, and hands the written end to the counter at the end.
pub const XFB_TABLE_DWORDS: usize = 20;

/// One descriptor slot in bytes: the largest descriptor the hardware has, an
/// image's, so a layout does not change as descriptor kinds are added.
pub const DESCRIPTOR_SLOT_BYTES: u32 = 32;

/// The most bytes of descriptors a set may hold: a binding's offset in its
/// set is a scalar load's immediate, which is signed 24 bits (`smem_load`).
pub const MAX_SET_BYTES: u32 = 1 << 23;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingKind {
    SingleSlot,
    /// A combined image and sampler: the image's descriptor, then the sampler's.
    CombinedImageSampler,
}

impl BindingKind {
    #[inline]
    pub const fn stride_bytes(self) -> u32 {
        match self {
            Self::SingleSlot => DESCRIPTOR_SLOT_BYTES,
            Self::CombinedImageSampler => DESCRIPTOR_SLOT_BYTES * 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BindingDesc {
    pub binding: u32,
    pub kind: BindingKind,
    pub count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SetLayoutDesc {
    pub bindings: Vec<BindingDesc>,
}

impl SetLayoutDesc {
    /// Byte offset of `binding` in a set. Bindings are packed in binding
    /// order, so it is the size of every binding numbered below it. The
    /// driver places its sets by this function.
    pub fn binding_offset(&self, binding: u32) -> Option<u32> {
        self.bindings.iter().find(|b| b.binding == binding)?;
        let below = self.bindings.iter().filter(|b| b.binding < binding);
        below
            .map(|b| b.kind.stride_bytes().checked_mul(b.count))
            .sum()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PipelineLayoutDesc {
    pub sets: Vec<SetLayoutDesc>,
    pub push_bytes: u32,
}

impl PipelineLayoutDesc {
    pub fn binding_offset(&self, set: u32, binding: u32) -> Option<u32> {
        self.sets.get(set as usize)?.binding_offset(binding)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PushLoc {
    #[default]
    None,
    Inline {
        sgpr: u8,
        dwords: u8,
    },
    Indirect {
        sgpr: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ComputeUserData {
    pub sets: [Option<u8>; MAX_SETS],
    pub push: PushLoc,
    pub grid_size: Option<u8>,
    pub count: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputeShader {
    pub wave: WaveSize,
    /// GFX12 machine code dwords, already padded with `s_code_end` for icache
    /// prefetch safety; upload to 256-byte-aligned executable VRAM.
    pub code: Vec<u32>,
    pub exec_size: usize,
    pub rsrc: [u32; 3],
    pub resource_limits: u32,
    pub workgroup: [u32; 3],
    pub user_data: ComputeUserData,
    pub lds_bytes: u32,
    pub scratch_bytes_per_wave: u32,
    pub num_sgprs: u32,
    pub num_vgprs: u32,
}

/// User SGPR assignments for a GFX12 NGG vertex shader (`SPI_SHADER_USER_DATA_GS_0..31`,
/// hardware registers `s8..s39`, `count <= 32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VertexUserData {
    /// First user SGPR of the 4-dword attribute ring buffer descriptor (`SQ_BUF_RSRC`),
    /// 4-aligned (0 when present), allocated when the vertex shader exports varyings.
    pub attr_ring: Option<u8>,
    pub sets: [Option<u8>; MAX_SETS],
    pub push: PushLoc,
    /// First user SGPR of the 2-SGPR 64-bit vertex table VA (`VERTEX_ENTRY_DWORDS` a
    /// location), allocated when the vertex shader reads any vertex input location.
    pub vertex_table: Option<u8>,
    /// User SGPR holding `first_vertex` (direct) or `vertex_offset` (indexed).
    /// Every vertex shader has one, read or not: an indirect draw has the
    /// card write it from the draw's arguments in memory.
    pub base_vertex: u8,
    pub base_instance: Option<u8>,
    pub draw_index: Option<u8>,
    pub view_index: Option<u8>,
    /// First of the two user SGPRs holding the transform feedback table's
    /// address ([`XFB_TABLE_DWORDS`]), allocated when the entry point has the
    /// `Xfb` execution mode and captures any output.
    pub xfb: Option<u8>,
    pub count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prim {
    Point = 1,
    Line = 2,
    Triangle = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subgroup {
    pub verts_in: u32,
    pub prims_in: u32,
    pub verts_out: u32,
    pub invocations: u32,
    pub max_verts: u32,
    /// Each invocation has a subgroup of its own.
    pub apart: bool,
}

/// Compiled GFX12 wave32 NGG shader (hardware GS stage), with the geometry
/// shader in it if there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VertexShader {
    pub code: Vec<u32>,
    pub exec_size: usize,
    pub rsrc: [u32; 3],
    pub user_data: VertexUserData,
    pub inputs: u32,
    /// Sorted SPIR-V varying output locations exported to the attribute ring;
    /// `outputs[slot]` is stored at attribute ring offset `slot * 16`.
    pub outputs: Vec<u8>,
    /// The attribute ring slot of `PrimitiveId`, after the outputs' slots, when
    /// the pixel stage reads it: stored once a primitive, or with each vertex
    /// by a geometry shader.
    pub prim_param: Option<u8>,
    pub subgroup: Subgroup,
    /// What its geometry shader emits, if it has one.
    pub gives: Option<Prim>,
    pub layered: bool,
    pub exports_size: bool,
    pub scratch_bytes_per_wave: u32,
    pub num_sgprs: u32,
    pub num_vgprs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InterpMode {
    Smooth,
    NoPerspective,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PsInput {
    pub from: PsSource,
    pub mode: InterpMode,
}

/// Where a pixel shader's input comes from: the vertex stage's output at a
/// location, the place in a point being shaded, or the primitive's id,
/// which the stage before gives when it is built to (`Spec::primitive_id`).
/// What a primitive gives comes after everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PsSource {
    Location(u8),
    PointCoord,
    PrimitiveId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExportFormat {
    #[default]
    Zero,
    R32,
    Gr32,
    Ar32,
    Fp16Abgr,
    Unorm16Abgr,
    Snorm16Abgr,
    Uint16Abgr,
    Sint16Abgr,
    Abgr32,
}

/// User SGPR assignments for a GFX12 pixel shader (`SPI_SHADER_USER_DATA_PS_0..31`,
/// hardware registers `s0..s31`, followed by `prim_mask` at `s[count]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PixelUserData {
    pub epilog_pc: u8,
    pub sets: [Option<u8>; MAX_SETS],
    pub push: PushLoc,
    pub view_index: Option<u8>,
    /// The samples one invocation shades, as a mask at sample 0
    /// (`ac_get_ps_iter_mask`).
    pub iter_mask: Option<u8>,
    /// Two sgprs: the sample locations, as `PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_0`
    /// and `_1` hold them.
    pub sample_locs: Option<u8>,
    pub count: u8,
}

/// Compiled GFX12 wave32 pixel shader body; places outputs in `v[4*slot..4*slot+4]`
/// (and optional `FragDepth` in `v[z_vgpr]`, `SampleMask` in `v[z_vgpr + 1]`)
/// and jumps via `s_setpc_b64` to a
/// format-keyed [`PixelTail`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelShader {
    pub code: Vec<u32>,
    pub exec_size: usize,
    pub rsrc: [u32; 3],
    pub user_data: PixelUserData,
    /// Value for both `SPI_PS_INPUT_ENA` and `SPI_PS_INPUT_ADDR`.
    pub spi_ps_input_ena: u32,
    pub inputs: Vec<PsInput>,
    pub outputs_written: u8,
    /// True if location 0 index 1 (dual-source blend second output) is written at `v[4..8]`.
    pub dual_src_written: bool,
    pub writes_depth: bool,
    pub writes_mask: bool,
    pub z_vgpr: u8,
    /// True if `OpKill` / `OpDemoteToHelperInvocation` is present (`DB_SHADER_CONTROL.KILL_ENABLE`).
    pub can_discard: bool,
    pub early_fragment_tests: bool,
    /// True if shader writes to storage buffers or images (`LATE_Z` required).
    pub writes_memory: bool,
    /// True if the shader runs once per sample: it reads `SampleId` or
    /// `SamplePosition`, or interpolates an input at its sample.
    pub per_sample: bool,
    pub scratch_bytes_per_wave: u32,
    pub num_sgprs: u32,
    pub num_vgprs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PixelTailKey {
    pub formats: [ExportFormat; MAX_COLOR_TARGETS],
    pub written_mask: u8,
    pub dual_src: bool,
    pub writes_depth: bool,
    pub writes_mask: bool,
    pub z_vgpr: u8,
    /// The target has one sample: a cleared bit 0 of the mask kills the
    /// fragment, and the mask is not exported.
    pub mask_kills: bool,
    /// Alpha to coverage reads the alpha of the first target from `MRTZ`,
    /// as the card does whenever `MRTZ` is exported.
    pub mrtz_alpha: bool,
    /// Bitmasks of MRTs whose target format is 8-bit or 10-bit integer (clamped before packing).
    pub int8_mask: u8,
    pub int10_mask: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelTail {
    pub code: Vec<u32>,
    pub exec_size: usize,
    /// Minimum VGPRs required by the tail (`RSRC1_PS.VGPRS = max(body, tail)`).
    pub num_vgprs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub msg: String,
}

impl CompileError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self { msg: msg.into() }
    }
}

impl core::fmt::Display for CompileError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.msg)
    }
}

impl core::error::Error for CompileError {}

impl PixelShader {
    pub fn primitive_id(&self) -> bool {
        (self.inputs.iter()).any(|i| i.from == PsSource::PrimitiveId)
    }
}
