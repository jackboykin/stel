use core::ffi::{CStr, c_char, c_void};
use std::sync::Arc;

use stel_core::gc::v12_0_cb::TARGETS;
use stel_glsl::{self as glsl, LIMITS, Num};
use stel_vk::internal::ClearSpec;
use stel_vk::memory::room_for;
use stel_vk::sync::now_ns;
use stel_vk_defs::{
    ComponentName, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_ASPECT_STENCIL_BIT, VkImageAspectFlags,
};

use crate::buffer::{Buffer, Map};
use crate::context::{
    ATTRIBUTES, AttributeValue, Context, Face, Loss, Names, Ref, UNIFORM_BUFFERS, UNITS,
    UniformBuffer, even_lost, with,
};
use crate::draw::{Array, Ask, Indices, Place, VertexArray};
use crate::format::{Fmt, Kind, asked, client, sized};
use crate::framebuffer::{Attached, Framebuffer, Subresource, lock, seen};
use crate::gl_defs::{
    GL_ACTIVE_ATTRIBUTE_MAX_LENGTH, GL_ACTIVE_ATTRIBUTES, GL_ACTIVE_TEXTURE,
    GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH, GL_ACTIVE_UNIFORM_BLOCKS,
    GL_ACTIVE_UNIFORM_MAX_LENGTH, GL_ACTIVE_UNIFORMS, GL_ALIASED_LINE_WIDTH_RANGE,
    GL_ALIASED_POINT_SIZE_RANGE, GL_ALPHA, GL_ALPHA_BITS, GL_ALPHA8_EXT, GL_ALREADY_SIGNALED,
    GL_ALWAYS, GL_ARRAY_BUFFER, GL_ARRAY_BUFFER_BINDING, GL_ATTACHED_SHADERS, GL_BACK, GL_BLEND,
    GL_BLEND_COLOR, GL_BLEND_DST_ALPHA, GL_BLEND_DST_RGB, GL_BLEND_EQUATION_ALPHA,
    GL_BLEND_EQUATION_RGB, GL_BLEND_SRC_ALPHA, GL_BLEND_SRC_RGB, GL_BLUE_BITS,
    GL_BUFFER_ACCESS_FLAGS, GL_BUFFER_IMMUTABLE_STORAGE_EXT, GL_BUFFER_MAP_LENGTH,
    GL_BUFFER_MAP_OFFSET, GL_BUFFER_MAPPED, GL_BUFFER_SIZE, GL_BUFFER_STORAGE_FLAGS_EXT,
    GL_BUFFER_USAGE, GL_CCW, GL_CLIENT_STORAGE_BIT_EXT, GL_COLOR, GL_COLOR_ATTACHMENT0,
    GL_COLOR_BUFFER_BIT, GL_COLOR_CLEAR_VALUE, GL_COLOR_WRITEMASK, GL_COMPILE_STATUS,
    GL_COMPRESSED_TEXTURE_FORMATS, GL_CONDITION_SATISFIED, GL_CONTEXT_ROBUST_ACCESS_EXT,
    GL_COPY_READ_BUFFER, GL_COPY_READ_BUFFER_BINDING, GL_COPY_WRITE_BUFFER,
    GL_COPY_WRITE_BUFFER_BINDING, GL_CULL_FACE, GL_CULL_FACE_MODE, GL_CURRENT_PROGRAM,
    GL_CURRENT_QUERY, GL_CURRENT_VERTEX_ATTRIB, GL_CW, GL_DELETE_STATUS, GL_DEPTH,
    GL_DEPTH_ATTACHMENT, GL_DEPTH_BITS, GL_DEPTH_BUFFER_BIT, GL_DEPTH_CLEAR_VALUE, GL_DEPTH_FUNC,
    GL_DEPTH_RANGE, GL_DEPTH_STENCIL, GL_DEPTH_STENCIL_ATTACHMENT, GL_DEPTH_TEST,
    GL_DEPTH_WRITEMASK, GL_DITHER, GL_DONT_CARE, GL_DRAW_BUFFER0, GL_DRAW_BUFFER7,
    GL_DRAW_FRAMEBUFFER, GL_DRAW_FRAMEBUFFER_BINDING, GL_DYNAMIC_STORAGE_BIT_EXT,
    GL_ELEMENT_ARRAY_BUFFER, GL_ELEMENT_ARRAY_BUFFER_BINDING, GL_EXTENSIONS, GL_FRAGMENT_SHADER,
    GL_FRAGMENT_SHADER_DERIVATIVE_HINT, GL_FRAMEBUFFER, GL_FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING,
    GL_FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE, GL_FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE,
    GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME, GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE,
    GL_FRAMEBUFFER_ATTACHMENT_TEXTURE_LAYER, GL_FRAMEBUFFER_ATTACHMENT_TEXTURE_LEVEL,
    GL_FRAMEBUFFER_DEFAULT, GL_FRONT, GL_FRONT_AND_BACK, GL_FRONT_FACE, GL_GENERATE_MIPMAP_HINT,
    GL_GPU_DISJOINT_EXT, GL_GREEN_BITS, GL_GUILTY_CONTEXT_RESET_EXT, GL_HIGH_FLOAT,
    GL_IMPLEMENTATION_COLOR_READ_FORMAT, GL_IMPLEMENTATION_COLOR_READ_TYPE, GL_INFO_LOG_LENGTH,
    GL_INTERLEAVED_ATTRIBS, GL_INVALID_ENUM, GL_INVALID_FRAMEBUFFER_OPERATION,
    GL_INVALID_OPERATION, GL_INVALID_VALUE, GL_LINE_WIDTH, GL_LINEAR, GL_LINK_STATUS,
    GL_LOSE_CONTEXT_ON_RESET_EXT, GL_LOW_FLOAT, GL_LUMINANCE, GL_LUMINANCE_ALPHA,
    GL_LUMINANCE8_ALPHA8_EXT, GL_LUMINANCE8_EXT, GL_MAJOR_VERSION, GL_MAP_COHERENT_BIT_EXT,
    GL_MAP_FLUSH_EXPLICIT_BIT, GL_MAP_INVALIDATE_BUFFER_BIT, GL_MAP_INVALIDATE_RANGE_BIT,
    GL_MAP_PERSISTENT_BIT_EXT, GL_MAP_READ_BIT, GL_MAP_UNSYNCHRONIZED_BIT, GL_MAP_WRITE_BIT,
    GL_MAX_3D_TEXTURE_SIZE, GL_MAX_ARRAY_TEXTURE_LAYERS, GL_MAX_COLOR_ATTACHMENTS,
    GL_MAX_COMBINED_FRAGMENT_UNIFORM_COMPONENTS, GL_MAX_COMBINED_TEXTURE_IMAGE_UNITS,
    GL_MAX_COMBINED_UNIFORM_BLOCKS, GL_MAX_COMBINED_VERTEX_UNIFORM_COMPONENTS,
    GL_MAX_CUBE_MAP_TEXTURE_SIZE, GL_MAX_DRAW_BUFFERS, GL_MAX_ELEMENT_INDEX,
    GL_MAX_ELEMENTS_INDICES, GL_MAX_ELEMENTS_VERTICES, GL_MAX_FRAGMENT_INPUT_COMPONENTS,
    GL_MAX_FRAGMENT_UNIFORM_BLOCKS, GL_MAX_FRAGMENT_UNIFORM_COMPONENTS,
    GL_MAX_FRAGMENT_UNIFORM_VECTORS, GL_MAX_PROGRAM_TEXEL_OFFSET, GL_MAX_RENDERBUFFER_SIZE,
    GL_MAX_SAMPLES, GL_MAX_SERVER_WAIT_TIMEOUT, GL_MAX_TEXTURE_IMAGE_UNITS,
    GL_MAX_TEXTURE_LOD_BIAS, GL_MAX_TEXTURE_SIZE, GL_MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS,
    GL_MAX_TRANSFORM_FEEDBACK_SEPARATE_ATTRIBS, GL_MAX_TRANSFORM_FEEDBACK_SEPARATE_COMPONENTS,
    GL_MAX_UNIFORM_BLOCK_SIZE, GL_MAX_UNIFORM_BUFFER_BINDINGS, GL_MAX_VARYING_COMPONENTS,
    GL_MAX_VARYING_VECTORS, GL_MAX_VERTEX_ATTRIBS, GL_MAX_VERTEX_OUTPUT_COMPONENTS,
    GL_MAX_VERTEX_TEXTURE_IMAGE_UNITS, GL_MAX_VERTEX_UNIFORM_BLOCKS,
    GL_MAX_VERTEX_UNIFORM_COMPONENTS, GL_MAX_VERTEX_UNIFORM_VECTORS, GL_MAX_VIEWPORT_DIMS,
    GL_MEDIUM_FLOAT, GL_MIN_PROGRAM_TEXEL_OFFSET, GL_MINOR_VERSION, GL_NEAREST, GL_NEVER,
    GL_NO_ERROR, GL_NO_RESET_NOTIFICATION_EXT, GL_NONE, GL_NUM_COMPRESSED_TEXTURE_FORMATS,
    GL_NUM_EXTENSIONS, GL_NUM_PROGRAM_BINARY_FORMATS, GL_NUM_SHADER_BINARY_FORMATS, GL_OBJECT_TYPE,
    GL_OUT_OF_MEMORY, GL_PACK_ALIGNMENT, GL_PACK_ROW_LENGTH, GL_PACK_SKIP_PIXELS,
    GL_PACK_SKIP_ROWS, GL_PIXEL_PACK_BUFFER, GL_PIXEL_PACK_BUFFER_BINDING, GL_PIXEL_UNPACK_BUFFER,
    GL_PIXEL_UNPACK_BUFFER_BINDING, GL_POLYGON_OFFSET_FACTOR, GL_POLYGON_OFFSET_FILL,
    GL_POLYGON_OFFSET_UNITS, GL_PRIMITIVE_RESTART_FIXED_INDEX, GL_PROGRAM_BINARY_FORMATS,
    GL_PROGRAM_BINARY_LENGTH, GL_PROGRAM_BINARY_RETRIEVABLE_HINT, GL_QUERY_COUNTER_BITS_EXT,
    GL_QUERY_RESULT, GL_QUERY_RESULT_AVAILABLE, GL_RASTERIZER_DISCARD, GL_READ_BUFFER,
    GL_READ_FRAMEBUFFER, GL_READ_FRAMEBUFFER_BINDING, GL_RED_BITS, GL_RENDERBUFFER,
    GL_RENDERBUFFER_BINDING, GL_RENDERBUFFER_HEIGHT, GL_RENDERBUFFER_INTERNAL_FORMAT,
    GL_RENDERBUFFER_SAMPLES, GL_RENDERBUFFER_WIDTH, GL_RENDERER,
    GL_RESET_NOTIFICATION_STRATEGY_EXT, GL_RGB, GL_RGB8, GL_RGBA, GL_RGBA4, GL_RGBA8,
    GL_SAMPLE_ALPHA_TO_COVERAGE, GL_SAMPLE_BUFFERS, GL_SAMPLE_COVERAGE, GL_SAMPLE_COVERAGE_INVERT,
    GL_SAMPLE_COVERAGE_VALUE, GL_SAMPLER_BINDING, GL_SAMPLES, GL_SCISSOR_BOX, GL_SCISSOR_TEST,
    GL_SHADER_BINARY_FORMATS, GL_SHADER_COMPILER, GL_SHADER_SOURCE_LENGTH, GL_SHADER_TYPE,
    GL_SHADING_LANGUAGE_VERSION, GL_SIGNALED, GL_SRGB, GL_SRGB8, GL_SRGB8_ALPHA8, GL_STENCIL,
    GL_STENCIL_ATTACHMENT, GL_STENCIL_BACK_FAIL, GL_STENCIL_BACK_FUNC,
    GL_STENCIL_BACK_PASS_DEPTH_FAIL, GL_STENCIL_BACK_PASS_DEPTH_PASS, GL_STENCIL_BACK_REF,
    GL_STENCIL_BACK_VALUE_MASK, GL_STENCIL_BACK_WRITEMASK, GL_STENCIL_BITS, GL_STENCIL_BUFFER_BIT,
    GL_STENCIL_CLEAR_VALUE, GL_STENCIL_FAIL, GL_STENCIL_FUNC, GL_STENCIL_PASS_DEPTH_FAIL,
    GL_STENCIL_PASS_DEPTH_PASS, GL_STENCIL_REF, GL_STENCIL_TEST, GL_STENCIL_VALUE_MASK,
    GL_STENCIL_WRITEMASK, GL_SUBPIXEL_BITS, GL_SYNC_CONDITION, GL_SYNC_FENCE,
    GL_SYNC_GPU_COMMANDS_COMPLETE, GL_SYNC_STATUS, GL_TEXTURE, GL_TEXTURE_2D, GL_TEXTURE_2D_ARRAY,
    GL_TEXTURE_3D, GL_TEXTURE_BASE_LEVEL, GL_TEXTURE_BINDING_2D, GL_TEXTURE_BINDING_2D_ARRAY,
    GL_TEXTURE_BINDING_3D, GL_TEXTURE_BINDING_CUBE_MAP, GL_TEXTURE_BINDING_EXTERNAL_OES,
    GL_TEXTURE_CUBE_MAP, GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_IMMUTABLE_FORMAT,
    GL_TEXTURE_MAG_FILTER, GL_TEXTURE_MAX_LEVEL, GL_TEXTURE_MIN_FILTER, GL_TEXTURE_WRAP_R,
    GL_TEXTURE_WRAP_S, GL_TEXTURE_WRAP_T, GL_TEXTURE0, GL_TIME_ELAPSED_EXT, GL_TIMEOUT_EXPIRED,
    GL_TIMESTAMP_EXT, GL_TRANSFORM_FEEDBACK_ACTIVE, GL_TRANSFORM_FEEDBACK_BINDING,
    GL_TRANSFORM_FEEDBACK_BUFFER, GL_TRANSFORM_FEEDBACK_BUFFER_BINDING,
    GL_TRANSFORM_FEEDBACK_BUFFER_MODE, GL_TRANSFORM_FEEDBACK_PAUSED,
    GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH, GL_TRANSFORM_FEEDBACK_VARYINGS,
    GL_UNIFORM_BLOCK_BINDING, GL_UNIFORM_BLOCK_DATA_SIZE, GL_UNIFORM_BLOCK_NAME_LENGTH,
    GL_UNIFORM_BUFFER, GL_UNIFORM_BUFFER_BINDING, GL_UNIFORM_BUFFER_OFFSET_ALIGNMENT,
    GL_UNKNOWN_CONTEXT_RESET_EXT, GL_UNPACK_ALIGNMENT, GL_UNPACK_IMAGE_HEIGHT,
    GL_UNPACK_ROW_LENGTH, GL_UNPACK_SKIP_IMAGES, GL_UNPACK_SKIP_PIXELS, GL_UNPACK_SKIP_ROWS,
    GL_UNSIGNALED, GL_UNSIGNED_BYTE, GL_UNSIGNED_NORMALIZED, GL_VALIDATE_STATUS, GL_VENDOR,
    GL_VERSION, GL_VERTEX_ARRAY_BINDING, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING,
    GL_VERTEX_ATTRIB_ARRAY_DIVISOR, GL_VERTEX_ATTRIB_ARRAY_ENABLED, GL_VERTEX_ATTRIB_ARRAY_INTEGER,
    GL_VERTEX_ATTRIB_ARRAY_NORMALIZED, GL_VERTEX_ATTRIB_ARRAY_SIZE, GL_VERTEX_ATTRIB_ARRAY_STRIDE,
    GL_VERTEX_ATTRIB_ARRAY_TYPE, GL_VERTEX_SHADER, GL_VIEWPORT, GL_WAIT_FAILED,
    PFN_glActiveTexture, PFN_glAttachShader, PFN_glBeginQuery, PFN_glBindAttribLocation,
    PFN_glBindBuffer, PFN_glBindBufferBase, PFN_glBindBufferRange, PFN_glBindFramebuffer,
    PFN_glBindRenderbuffer, PFN_glBindSampler, PFN_glBindTexture, PFN_glBindTransformFeedback,
    PFN_glBindVertexArray, PFN_glBlendColor, PFN_glBlendEquation, PFN_glBlendEquationSeparate,
    PFN_glBlendFunc, PFN_glBlendFuncSeparate, PFN_glBlitFramebuffer, PFN_glBufferData,
    PFN_glBufferStorageEXT, PFN_glBufferSubData, PFN_glCheckFramebufferStatus, PFN_glClear,
    PFN_glClearBufferfi, PFN_glClearBufferfv, PFN_glClearBufferiv, PFN_glClearBufferuiv,
    PFN_glClearColor, PFN_glClearDepthf, PFN_glClearStencil, PFN_glClientWaitSync, PFN_glColorMask,
    PFN_glCompileShader, PFN_glCopyBufferSubData, PFN_glCopyTexImage2D, PFN_glCopyTexSubImage2D,
    PFN_glCreateProgram, PFN_glCreateShader, PFN_glCullFace, PFN_glDeleteBuffers,
    PFN_glDeleteFramebuffers, PFN_glDeleteProgram, PFN_glDeleteQueries, PFN_glDeleteRenderbuffers,
    PFN_glDeleteSamplers, PFN_glDeleteShader, PFN_glDeleteSync, PFN_glDeleteTextures,
    PFN_glDeleteVertexArrays, PFN_glDepthFunc, PFN_glDepthMask, PFN_glDepthRangef,
    PFN_glDetachShader, PFN_glDisable, PFN_glDisableVertexAttribArray, PFN_glDrawArrays,
    PFN_glDrawArraysInstanced, PFN_glDrawBuffers, PFN_glDrawElements,
    PFN_glDrawElementsBaseVertexOES, PFN_glDrawElementsInstanced, PFN_glDrawRangeElements,
    PFN_glEGLImageTargetTexture2DOES, PFN_glEnable, PFN_glEnableVertexAttribArray, PFN_glEndQuery,
    PFN_glFenceSync, PFN_glFinish, PFN_glFlush, PFN_glFlushMappedBufferRange,
    PFN_glFramebufferRenderbuffer, PFN_glFramebufferTexture2D, PFN_glFramebufferTextureLayer,
    PFN_glFrontFace, PFN_glGenBuffers, PFN_glGenFramebuffers, PFN_glGenQueries,
    PFN_glGenRenderbuffers, PFN_glGenSamplers, PFN_glGenTextures, PFN_glGenVertexArrays,
    PFN_glGenerateMipmap, PFN_glGetActiveAttrib, PFN_glGetActiveUniform,
    PFN_glGetActiveUniformBlockiv, PFN_glGetAttribLocation, PFN_glGetBooleanv,
    PFN_glGetBufferParameteriv, PFN_glGetError, PFN_glGetFloatv,
    PFN_glGetFramebufferAttachmentParameteriv, PFN_glGetGraphicsResetStatusEXT,
    PFN_glGetInteger64v, PFN_glGetIntegerv, PFN_glGetProgramInfoLog, PFN_glGetProgramiv,
    PFN_glGetQueryObjecti64vEXT, PFN_glGetQueryObjectivEXT, PFN_glGetQueryObjectui64vEXT,
    PFN_glGetQueryObjectuiv, PFN_glGetQueryiv, PFN_glGetRenderbufferParameteriv,
    PFN_glGetShaderInfoLog, PFN_glGetShaderPrecisionFormat, PFN_glGetShaderSource,
    PFN_glGetShaderiv, PFN_glGetString, PFN_glGetStringi, PFN_glGetSynciv, PFN_glGetTexParameteriv,
    PFN_glGetUniformBlockIndex, PFN_glGetUniformLocation, PFN_glGetUniformfv, PFN_glGetUniformiv,
    PFN_glGetVertexAttribfv, PFN_glGetVertexAttribiv, PFN_glGetnUniformfvEXT,
    PFN_glGetnUniformivEXT, PFN_glHint, PFN_glInvalidateFramebuffer,
    PFN_glInvalidateSubFramebuffer, PFN_glIsBuffer, PFN_glIsEnabled, PFN_glIsFramebuffer,
    PFN_glIsProgram, PFN_glIsQuery, PFN_glIsRenderbuffer, PFN_glIsSampler, PFN_glIsShader,
    PFN_glIsSync, PFN_glIsTexture, PFN_glIsVertexArray, PFN_glLineWidth, PFN_glLinkProgram,
    PFN_glMapBufferRange, PFN_glPixelStorei, PFN_glPolygonOffset, PFN_glQueryCounterEXT,
    PFN_glReadBuffer, PFN_glReadPixels, PFN_glReadnPixelsEXT, PFN_glReleaseShaderCompiler,
    PFN_glRenderbufferStorage, PFN_glRenderbufferStorageMultisample, PFN_glSampleCoverage,
    PFN_glSamplerParameterf, PFN_glSamplerParameteri, PFN_glScissor, PFN_glShaderSource,
    PFN_glStencilFunc, PFN_glStencilFuncSeparate, PFN_glStencilMask, PFN_glStencilMaskSeparate,
    PFN_glStencilOp, PFN_glStencilOpSeparate, PFN_glTexImage2D, PFN_glTexImage3D,
    PFN_glTexParameterf, PFN_glTexParameterfv, PFN_glTexParameteri, PFN_glTexParameteriv,
    PFN_glTexStorage2D, PFN_glTexStorage3D, PFN_glTexSubImage2D, PFN_glTexSubImage3D,
    PFN_glUniform1f, PFN_glUniform1fv, PFN_glUniform1i, PFN_glUniform1iv, PFN_glUniform1ui,
    PFN_glUniform1uiv, PFN_glUniform2f, PFN_glUniform2fv, PFN_glUniform2i, PFN_glUniform2iv,
    PFN_glUniform2ui, PFN_glUniform2uiv, PFN_glUniform3f, PFN_glUniform3fv, PFN_glUniform3i,
    PFN_glUniform3iv, PFN_glUniform3ui, PFN_glUniform3uiv, PFN_glUniform4f, PFN_glUniform4fv,
    PFN_glUniform4i, PFN_glUniform4iv, PFN_glUniform4ui, PFN_glUniform4uiv,
    PFN_glUniformBlockBinding, PFN_glUniformMatrix2fv, PFN_glUniformMatrix2x3fv,
    PFN_glUniformMatrix2x4fv, PFN_glUniformMatrix3fv, PFN_glUniformMatrix3x2fv,
    PFN_glUniformMatrix3x4fv, PFN_glUniformMatrix4fv, PFN_glUniformMatrix4x2fv,
    PFN_glUniformMatrix4x3fv, PFN_glUnmapBuffer, PFN_glUseProgram, PFN_glValidateProgram,
    PFN_glVertexAttrib1f, PFN_glVertexAttrib1fv, PFN_glVertexAttrib2f, PFN_glVertexAttrib2fv,
    PFN_glVertexAttrib3f, PFN_glVertexAttrib3fv, PFN_glVertexAttrib4f, PFN_glVertexAttrib4fv,
    PFN_glVertexAttribDivisor, PFN_glVertexAttribI4i, PFN_glVertexAttribI4iv,
    PFN_glVertexAttribI4ui, PFN_glVertexAttribI4uiv, PFN_glVertexAttribIPointer,
    PFN_glVertexAttribPointer, PFN_glViewport, PFN_glWaitSync,
};
use crate::gpu::same_memory;
use crate::program::{Program, Scalar, Shader, enumerant};
use crate::query::Query;
use crate::sync::{End, Fence};
use crate::texture::{
    Area, At, Renderbuffer, Sampling, Store, Texels, Texture, depth_bytes, face, pack, slot,
    unpack, unpack_depths, whole_chain,
};

type Void = *const c_void;

const VERSION: &CStr = c"OpenGL ES 3.0 stel";
const LANGUAGE: &CStr = c"OpenGL ES GLSL ES 3.00 stel";
const NAME: &CStr = c"stel";

pub(crate) const MOST_WIDE: i32 = 16384;
const MOST_DEEP: i32 = 2048;
const UNIFORM_ALIGNMENT: isize = 16;
pub(crate) const EXTENSIONS: &[&CStr] = &[
    c"GL_EXT_buffer_storage",
    c"GL_EXT_color_buffer_float",
    c"GL_EXT_color_buffer_half_float",
    c"GL_EXT_disjoint_timer_query",
    c"GL_EXT_map_buffer_range",
    c"GL_EXT_read_format_bgra",
    c"GL_EXT_robustness",
    c"GL_EXT_texture_format_BGRA8888",
    c"GL_EXT_texture_norm16",
    c"GL_EXT_texture_rg",
    c"GL_EXT_texture_storage",
    c"GL_EXT_unpack_subimage",
    c"GL_OES_EGL_image",
    c"GL_OES_EGL_image_external",
    c"GL_OES_EGL_image_external_essl3",
    c"GL_OES_depth24",
    c"GL_OES_draw_elements_base_vertex",
    c"GL_OES_element_index_uint",
    c"GL_OES_packed_depth_stencil",
    c"GL_OES_rgb8_rgba8",
    c"GL_OES_standard_derivatives",
    c"GL_OES_surfaceless_context",
    c"GL_OES_texture_float",
    c"GL_OES_texture_half_float",
    c"GL_OES_texture_half_float_linear",
    c"GL_OES_texture_npot",
    c"GL_OES_vertex_array_object",
    c"GL_OES_vertex_half_float",
];

macro_rules! done {
    (unsafe lost $c:ident $body:expr) => {
        // SAFETY: the pointers are what the command asks of its caller.
        even_lost(|$c: &mut Context| unsafe { $body })
    };
    (lost $c:ident $body:expr) => {
        even_lost(|$c: &mut Context| $body)
    };
    (unsafe $c:ident $body:expr) => {
        // SAFETY: the pointers are what the command asks of its caller.
        with(|$c: &mut Context| unsafe { $body })
    };
    ($c:ident $body:expr) => {
        with(|$c: &mut Context| $body)
    };
}

macro_rules! api {
    ($($pfn:ident $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? =
        $($how:ident)* |$c:ident| $body:expr;)*) => {
        $(unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
            done!($($how)* $c $body)
        })*

        fn built(name: &[u8]) -> Option<Void> {
            $(if name == &stringify!($pfn).as_bytes()[4..] {
                let f: $pfn = $name;
                return Some(f as Void);
            })*
            None
        }
    };
}

macro_rules! missing {
    ($($name:ident)*) => {
        fn missing(name: &[u8]) -> Option<Void> {
            $(if name == stringify!($name).as_bytes() {
                #[allow(non_snake_case)]
                unsafe extern "C" fn $name() -> usize {
                    crate::report(concat!(stringify!($name), " is not built"));
                    with(|c| c.fail(GL_INVALID_OPERATION));
                    0
                }
                return Some($name as *const () as Void);
            })*
            None
        }
    };
}
crate::gl_defs::commands!(missing);

pub(crate) fn command(name: &[u8]) -> Option<Void> {
    let plain = [&b"OES"[..], b"EXT", b"KHR"]
        .iter()
        .find_map(|s| name.strip_suffix(*s));
    built(name)
        .or_else(|| built(plain?))
        .or_else(|| missing(name))
}

#[derive(Clone, Copy)]
pub(crate) struct Client(usize);

impl Client {
    /// # Safety
    /// Where `p` is an address, what is drawn by it is there.
    unsafe fn new(p: *const c_void) -> Self {
        Self(p as usize)
    }

    pub(crate) fn offset(self) -> usize {
        self.0
    }

    pub(crate) fn read(self, from: usize, len: usize) -> Option<Vec<u8>> {
        let mut out = room_for(len)?;
        let at = self.0.checked_add(from).filter(|_| self.0 != 0)?;
        // SAFETY: per the contract of `new`.
        out.extend_from_slice(unsafe { core::slice::from_raw_parts(at as *const u8, len) });
        Some(out)
    }
}

fn within_limits(target: u32, level: i32, [w, h, d]: [i32; 3]) -> bool {
    let volume = target == GL_TEXTURE_3D;
    let side = if volume { MOST_DEEP } else { MOST_WIDE } >> level;
    let deep = if volume { side } else { MOST_DEEP };
    let square = target != GL_TEXTURE_CUBE_MAP || w == h;
    square
        && [(w, side), (h, side), (d, deep)]
            .iter()
            .all(|(n, most)| (0..=*most).contains(n))
}

/// # Safety
/// `p` holds `n` values, or `n` is none.
pub(crate) unsafe fn list<'a, T>(p: *const T, n: impl TryInto<usize>) -> &'a [T] {
    match n.try_into() {
        // SAFETY: per the contract above.
        Ok(n) if n > 0 && !p.is_null() => unsafe { core::slice::from_raw_parts(p, n) },
        _ => &[],
    }
}

/// # Safety
/// As `list`, and nothing else reads them.
pub(crate) unsafe fn room<'a, T>(p: *mut T, n: impl TryInto<usize>) -> &'a mut [T] {
    match n.try_into() {
        // SAFETY: per the contract above.
        Ok(n) if n > 0 && !p.is_null() => unsafe { core::slice::from_raw_parts_mut(p, n) },
        _ => &mut [],
    }
}

/// # Safety
/// `to` has room for `most` bytes, and `length` for one value or is null.
unsafe fn say(text: &str, most: i32, length: *mut i32, to: *mut c_char) {
    // SAFETY: per the contract above.
    unsafe {
        let to = room(to.cast::<u8>(), most);
        let n = text.len().min(to.len().saturating_sub(1));
        if let Some(end) = to.get_mut(n) {
            *end = 0;
            to[..n].copy_from_slice(&text.as_bytes()[..n]);
        }
        if let Some(length) = length.as_mut() {
            *length = n as i32;
        }
    }
}

fn long(text: &str) -> i64 {
    match text.len() {
        0 => 0,
        n => n as i64 + 1,
    }
}

fn longest<'a>(names: impl Iterator<Item = &'a String>) -> i64 {
    names.map(|n| long(n)).max().unwrap_or(0)
}

/// # Safety
/// `p` is a string's, or null.
unsafe fn string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: per the contract above.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn got(c: &Context, name: u32) -> Option<Vec<f64>> {
    let l = &c.state;
    let flag = |b: bool| Some(vec![f64::from(u8::from(b))]);
    let one = |v: u32| Some(vec![f64::from(v)]);
    let int = |v: i32| Some(vec![f64::from(v)]);
    let texture = |target| {
        let unit = &c.units[c.active];
        let t = slot(target).and_then(|s| unit.bound[s].as_ref());
        one(t.map_or(0, |t| lock(t).name))
    };
    let buffer = |target| one(c.buffers.get(&target).map_or(0, |b| lock(b).name));
    let bits = |of| {
        let to = lock(&c.draw_to).draw_target(0);
        one(to.map_or(0, |a| a.store.fmt.bits(of)))
    };
    match name {
        GL_MAJOR_VERSION => one(3),
        GL_MINOR_VERSION => one(0),
        GL_NUM_EXTENSIONS => one(EXTENSIONS.len() as u32),
        GL_MAX_TEXTURE_SIZE | GL_MAX_RENDERBUFFER_SIZE | GL_MAX_CUBE_MAP_TEXTURE_SIZE => {
            one(MOST_WIDE as u32)
        }
        GL_MAX_VIEWPORT_DIMS => Some(vec![f64::from(MOST_WIDE); 2]),
        GL_MAX_3D_TEXTURE_SIZE | GL_MAX_ARRAY_TEXTURE_LAYERS => one(MOST_DEEP as u32),
        GL_MAX_TEXTURE_IMAGE_UNITS | GL_MAX_VERTEX_TEXTURE_IMAGE_UNITS => one(LIMITS.units),
        GL_MAX_COMBINED_TEXTURE_IMAGE_UNITS => one(LIMITS.combined_units),
        GL_MAX_VERTEX_ATTRIBS => one(LIMITS.attributes),
        GL_MAX_VERTEX_UNIFORM_VECTORS | GL_MAX_FRAGMENT_UNIFORM_VECTORS => {
            one(LIMITS.uniform_vectors)
        }
        GL_MAX_VERTEX_UNIFORM_COMPONENTS | GL_MAX_FRAGMENT_UNIFORM_COMPONENTS => {
            one(LIMITS.uniform_vectors * 4)
        }
        GL_MAX_VARYING_VECTORS => one(LIMITS.varyings),
        GL_MAX_VARYING_COMPONENTS
        | GL_MAX_VERTEX_OUTPUT_COMPONENTS
        | GL_MAX_FRAGMENT_INPUT_COMPONENTS => one(LIMITS.varyings * 4),
        GL_MAX_DRAW_BUFFERS | GL_MAX_COLOR_ATTACHMENTS => one(TARGETS as u32),
        GL_MAX_VERTEX_UNIFORM_BLOCKS | GL_MAX_FRAGMENT_UNIFORM_BLOCKS => one(LIMITS.blocks),
        GL_MAX_COMBINED_UNIFORM_BLOCKS | GL_MAX_UNIFORM_BUFFER_BINDINGS => {
            one(UNIFORM_BUFFERS as u32)
        }
        GL_MAX_UNIFORM_BLOCK_SIZE => one(LIMITS.block_bytes),
        GL_UNIFORM_BUFFER_OFFSET_ALIGNMENT => one(UNIFORM_ALIGNMENT as u32),
        GL_MAX_COMBINED_VERTEX_UNIFORM_COMPONENTS | GL_MAX_COMBINED_FRAGMENT_UNIFORM_COMPONENTS => {
            one(LIMITS.uniform_vectors * 4 + LIMITS.blocks * LIMITS.block_bytes / 4)
        }
        GL_MAX_ELEMENT_INDEX => one(u32::MAX),
        GL_MAX_ELEMENTS_INDICES | GL_MAX_ELEMENTS_VERTICES => one(1 << 20),
        GL_MAX_SAMPLES => one(4),
        GL_MAX_TEXTURE_LOD_BIAS => one(14),
        GL_MIN_PROGRAM_TEXEL_OFFSET => int(-8),
        GL_MAX_PROGRAM_TEXEL_OFFSET => one(7),
        GL_MAX_SERVER_WAIT_TIMEOUT => one(0),
        GL_MAX_TRANSFORM_FEEDBACK_INTERLEAVED_COMPONENTS => one(64),
        GL_MAX_TRANSFORM_FEEDBACK_SEPARATE_ATTRIBS
        | GL_MAX_TRANSFORM_FEEDBACK_SEPARATE_COMPONENTS => one(4),
        GL_ALIASED_POINT_SIZE_RANGE => Some(vec![1.0, 8191.0]),
        GL_ALIASED_LINE_WIDTH_RANGE => Some(vec![1.0, 1.0]),
        GL_SUBPIXEL_BITS => one(8),
        GL_SHADER_COMPILER => flag(true),
        GL_NUM_SHADER_BINARY_FORMATS
        | GL_NUM_PROGRAM_BINARY_FORMATS
        | GL_NUM_COMPRESSED_TEXTURE_FORMATS => one(0),
        GL_SHADER_BINARY_FORMATS | GL_PROGRAM_BINARY_FORMATS | GL_COMPRESSED_TEXTURE_FORMATS => {
            Some(Vec::new())
        }
        GL_IMPLEMENTATION_COLOR_READ_FORMAT => one(GL_RGBA),
        GL_IMPLEMENTATION_COLOR_READ_TYPE => one(GL_UNSIGNED_BYTE),
        GL_DEPTH_BITS => one(seen(&lock(&c.draw_to).depth).map_or(0, |_| 24)),
        GL_STENCIL_BITS => one(seen(&lock(&c.draw_to).stencil).map_or(0, |_| 8)),
        GL_RED_BITS => bits(ComponentName::R),
        GL_GREEN_BITS => bits(ComponentName::G),
        GL_BLUE_BITS => bits(ComponentName::B),
        GL_ALPHA_BITS => bits(ComponentName::A),
        GL_SAMPLES | GL_SAMPLE_BUFFERS => one(0),
        GL_VIEWPORT => Some(l.viewport.map(f64::from).to_vec()),
        GL_SCISSOR_BOX => Some(l.scissor.map(f64::from).to_vec()),
        GL_COLOR_CLEAR_VALUE => Some(l.clear_color.map(f64::from).to_vec()),
        GL_BLEND_COLOR => Some(l.blend_color.map(f64::from).to_vec()),
        GL_DEPTH_RANGE => Some(l.depth_range.map(f64::from).to_vec()),
        GL_DEPTH_CLEAR_VALUE => Some(vec![f64::from(l.clear_depth)]),
        GL_STENCIL_CLEAR_VALUE => int(l.clear_stencil),
        GL_COLOR_WRITEMASK => Some((0..4).map(|i| f64::from(l.color_write >> i & 1)).collect()),
        GL_DEPTH_WRITEMASK => flag(l.depth_write),
        GL_DEPTH_FUNC => one(l.depth_op),
        GL_CULL_FACE_MODE => one(l.cull),
        GL_FRONT_FACE => one(l.front),
        GL_LINE_WIDTH => Some(vec![f64::from(l.line_width)]),
        GL_POLYGON_OFFSET_FACTOR => Some(vec![f64::from(l.offset[0])]),
        GL_POLYGON_OFFSET_UNITS => Some(vec![f64::from(l.offset[1])]),
        GL_BLEND_SRC_RGB => one(l.factors[0]),
        GL_BLEND_DST_RGB => one(l.factors[1]),
        GL_BLEND_SRC_ALPHA => one(l.factors[2]),
        GL_BLEND_DST_ALPHA => one(l.factors[3]),
        GL_BLEND_EQUATION_RGB => one(l.ops[0]),
        GL_BLEND_EQUATION_ALPHA => one(l.ops[1]),
        GL_STENCIL_FUNC => one(l.faces[0].op),
        GL_STENCIL_REF => int(l.faces[0].reference),
        GL_STENCIL_VALUE_MASK => one(l.faces[0].mask),
        GL_STENCIL_WRITEMASK => one(l.faces[0].write),
        GL_STENCIL_FAIL => one(l.faces[0].fail),
        GL_STENCIL_PASS_DEPTH_FAIL => one(l.faces[0].depth_fail),
        GL_STENCIL_PASS_DEPTH_PASS => one(l.faces[0].pass),
        GL_STENCIL_BACK_FUNC => one(l.faces[1].op),
        GL_STENCIL_BACK_REF => int(l.faces[1].reference),
        GL_STENCIL_BACK_VALUE_MASK => one(l.faces[1].mask),
        GL_STENCIL_BACK_WRITEMASK => one(l.faces[1].write),
        GL_STENCIL_BACK_FAIL => one(l.faces[1].fail),
        GL_STENCIL_BACK_PASS_DEPTH_FAIL => one(l.faces[1].depth_fail),
        GL_STENCIL_BACK_PASS_DEPTH_PASS => one(l.faces[1].pass),
        GL_ACTIVE_TEXTURE => one(GL_TEXTURE0 + c.active as u32),
        GL_TEXTURE_BINDING_2D => texture(GL_TEXTURE_2D),
        GL_TEXTURE_BINDING_CUBE_MAP => texture(GL_TEXTURE_CUBE_MAP),
        GL_TEXTURE_BINDING_3D => texture(GL_TEXTURE_3D),
        GL_TEXTURE_BINDING_2D_ARRAY => texture(GL_TEXTURE_2D_ARRAY),
        GL_TEXTURE_BINDING_EXTERNAL_OES => texture(GL_TEXTURE_EXTERNAL_OES),
        GL_SAMPLER_BINDING => one(c.units[c.active].sampler.as_ref().map_or(0, |s| s.0)),
        GL_ARRAY_BUFFER_BINDING => buffer(GL_ARRAY_BUFFER),
        GL_UNIFORM_BUFFER_BINDING => buffer(GL_UNIFORM_BUFFER),
        GL_PIXEL_PACK_BUFFER_BINDING => buffer(GL_PIXEL_PACK_BUFFER),
        GL_PIXEL_UNPACK_BUFFER_BINDING => buffer(GL_PIXEL_UNPACK_BUFFER),
        GL_COPY_READ_BUFFER_BINDING => buffer(GL_COPY_READ_BUFFER),
        GL_COPY_WRITE_BUFFER_BINDING => buffer(GL_COPY_WRITE_BUFFER),
        GL_ELEMENT_ARRAY_BUFFER_BINDING => {
            one(lock(&c.array).elements.as_ref().map_or(0, |b| lock(b).name))
        }
        GL_VERTEX_ARRAY_BINDING => one(lock(&c.array).name),
        GL_DRAW_FRAMEBUFFER_BINDING => one(lock(&c.draw_to).name),
        GL_READ_FRAMEBUFFER_BINDING => one(lock(&c.read_from).name),
        GL_RENDERBUFFER_BINDING => one(c.renderbuffer.as_ref().map_or(0, |r| lock(r).name)),
        GL_CURRENT_PROGRAM => one(c.program.as_ref().map_or(0, |p| lock(p).name)),
        GL_READ_BUFFER => {
            let fb = lock(&c.read_from);
            one(fb.buffer_name(fb.reads))
        }
        GL_DRAW_BUFFER0..=GL_DRAW_BUFFER7 => {
            let (fb, i) = (lock(&c.draw_to), (name - GL_DRAW_BUFFER0) as usize);
            one(fb.buffer_name(fb.draws[i].then_some(i)))
        }
        GL_PACK_ALIGNMENT => one(c.pack.align as u32),
        GL_PACK_ROW_LENGTH => one(c.pack.length as u32),
        GL_PACK_SKIP_PIXELS => one(c.pack.skip_pixels as u32),
        GL_PACK_SKIP_ROWS => one(c.pack.skip_rows as u32),
        GL_UNPACK_ALIGNMENT => one(c.unpack.align as u32),
        GL_UNPACK_ROW_LENGTH => one(c.unpack.length as u32),
        GL_UNPACK_IMAGE_HEIGHT => one(c.unpack.height as u32),
        GL_UNPACK_SKIP_PIXELS => one(c.unpack.skip_pixels as u32),
        GL_UNPACK_SKIP_ROWS => one(c.unpack.skip_rows as u32),
        GL_UNPACK_SKIP_IMAGES => one(c.unpack.skip_images as u32),
        GL_GENERATE_MIPMAP_HINT | GL_FRAGMENT_SHADER_DERIVATIVE_HINT => one(GL_DONT_CARE),
        GL_SAMPLE_COVERAGE_VALUE => one(1),
        GL_CONTEXT_ROBUST_ACCESS_EXT => flag(true),
        GL_RESET_NOTIFICATION_STRATEGY_EXT => one(match c.loss {
            Loss::Unwatched => GL_NO_RESET_NOTIFICATION_EXT,
            Loss::Unreported | Loss::Reported => GL_LOSE_CONTEXT_ON_RESET_EXT,
        }),
        GL_TIMESTAMP_EXT => Some(vec![now_ns() as f64]),
        GL_GPU_DISJOINT_EXT => flag(false),
        GL_SAMPLE_COVERAGE_INVERT
        | GL_TRANSFORM_FEEDBACK_ACTIVE
        | GL_TRANSFORM_FEEDBACK_PAUSED
        | GL_TRANSFORM_FEEDBACK_BINDING
        | GL_TRANSFORM_FEEDBACK_BUFFER_BINDING => flag(false),
        _ => flag(*enabled(&mut c.state.on.clone(), name)?),
    }
}

fn enabled(on: &mut crate::context::Enabled, cap: u32) -> Option<&mut bool> {
    Some(match cap {
        GL_BLEND => &mut on.blend,
        GL_CULL_FACE => &mut on.cull,
        GL_DEPTH_TEST => &mut on.depth,
        GL_DITHER => &mut on.dither,
        GL_POLYGON_OFFSET_FILL => &mut on.offset,
        GL_SAMPLE_ALPHA_TO_COVERAGE => &mut on.coverage,
        GL_SAMPLE_COVERAGE => &mut on.sample_coverage,
        GL_SCISSOR_TEST => &mut on.scissor,
        GL_STENCIL_TEST => &mut on.stencil,
        GL_PRIMITIVE_RESTART_FIXED_INDEX => &mut on.restart,
        GL_RASTERIZER_DISCARD => &mut on.discard,
        _ => return None,
    })
}

/// # Safety
/// `names` has room for `n`.
unsafe fn reserve<T>(of: &mut Names<T>, n: i32, names: *mut u32) {
    // SAFETY: per the contract above.
    for name in unsafe { room(names, n) } {
        *name = of.reserve();
    }
}

impl Context {
    fn switch(&mut self, cap: u32, to: bool) {
        match enabled(&mut self.state.on, cap) {
            Some(on) => *on = to,
            None => self.fail(GL_INVALID_ENUM),
        }
    }

    fn stencil(&mut self, face: u32, f: impl FnMut(&mut Face)) {
        let faces = match face {
            GL_FRONT => 0..1,
            GL_BACK => 1..2,
            _ => 0..2,
        };
        self.state.faces[faces].iter_mut().for_each(f);
    }

    fn texture(&mut self, target: u32) -> Option<Ref<Texture>> {
        let Some(s) = slot(face(target).0) else {
            self.fail(GL_INVALID_ENUM);
            return None;
        };
        let t = self.units[self.active].bound[s]
            .as_ref()
            .unwrap_or(&self.default_textures[s]);
        Some(Arc::clone(t))
    }

    fn set_texture(&mut self, target: u32, name: u32, i: i32, f: f32) {
        let Some(t) = self.texture(target) else {
            return;
        };
        if !lock(&t).set(name, i, f) {
            self.fail(GL_INVALID_ENUM);
        }
    }

    fn set_sampler(&mut self, sampler: u32, name: u32, i: i32, f: f32) {
        let Some(s) = lock(&self.share).samplers.get(sampler) else {
            return;
        };
        if !lock(&s).set(name, i, f) {
            self.fail(GL_INVALID_ENUM);
        }
    }

    fn buffer(&mut self, target: u32) -> Option<Ref<Buffer>> {
        let found = match target {
            GL_ELEMENT_ARRAY_BUFFER => lock(&self.array).elements.clone(),
            _ => self.buffers.get(&target).cloned(),
        };
        if found.is_none() {
            self.fail(GL_INVALID_OPERATION);
        }
        found
    }

    fn bind_buffer(&mut self, target: u32, name: u32) {
        let buffer =
            (name != 0).then(|| lock(&self.share).buffers.make(name, || Buffer::new(name)));
        match (target, buffer) {
            (GL_ELEMENT_ARRAY_BUFFER, b) => lock(&self.array).elements = b,
            (
                GL_ARRAY_BUFFER
                | GL_COPY_READ_BUFFER
                | GL_COPY_WRITE_BUFFER
                | GL_PIXEL_PACK_BUFFER
                | GL_PIXEL_UNPACK_BUFFER
                | GL_TRANSFORM_FEEDBACK_BUFFER
                | GL_UNIFORM_BUFFER,
                b,
            ) => {
                match b {
                    Some(b) => self.buffers.insert(target, b),
                    None => self.buffers.remove(&target),
                };
            }
            _ => self.fail(GL_INVALID_ENUM),
        }
    }

    fn framebuffer(&mut self, target: u32) -> Option<Ref<Framebuffer>> {
        match target {
            GL_FRAMEBUFFER | GL_DRAW_FRAMEBUFFER => Some(Arc::clone(&self.draw_to)),
            GL_READ_FRAMEBUFFER => Some(Arc::clone(&self.read_from)),
            _ => {
                self.fail(GL_INVALID_ENUM);
                None
            }
        }
    }

    fn attach(&mut self, target: u32, attachment: u32, name: u32, to: Option<Attached>) {
        if to.is_none() && name != 0 {
            return self.fail(GL_INVALID_OPERATION);
        }
        let Some(fb) = self.framebuffer(target) else {
            return;
        };
        let mut fb = lock(&fb);
        if fb.name == 0 {
            return self.fail(GL_INVALID_OPERATION);
        }
        match attachment {
            GL_DEPTH_ATTACHMENT => fb.depth = to,
            GL_STENCIL_ATTACHMENT => fb.stencil = to,
            GL_DEPTH_STENCIL_ATTACHMENT => (fb.depth, fb.stencil) = (to.clone(), to),
            _ => match attachment.checked_sub(GL_COLOR_ATTACHMENT0) {
                Some(i) if (i as usize) < TARGETS => fb.colors[i as usize] = to,
                _ => self.fail(GL_INVALID_ENUM),
            },
        }
    }

    /// # Safety
    /// `from` holds the texels, or is null, or is where they are in it.
    unsafe fn texels(
        &mut self,
        fmt: &'static Fmt,
        [format, ty]: [u32; 2],
        size: [u32; 3],
        from: *const c_void,
    ) -> Option<Texels> {
        let held = self.buffers.get(&GL_PIXEL_UNPACK_BUFFER).cloned();
        if held.is_none() && from.is_null() {
            return None;
        }
        let have = client(format, ty).filter(|_| !fmt.is_depth());
        let depth = depth_bytes(format, ty).filter(|_| fmt.is_depth());
        let Some(bpp) = have.map(|d| d.block_size.into()).or(depth) else {
            self.fail(GL_INVALID_OPERATION);
            return None;
        };
        let Some(place) = self.unpack.place(bpp, size) else {
            self.fail(GL_INVALID_OPERATION);
            return None;
        };
        let len = place.bytes;
        let bytes;
        let from = match held {
            Some(b) => {
                let Some(read) = lock(&b).read(&mut self.rec, from as usize, len) else {
                    self.fail(GL_OUT_OF_MEMORY);
                    return None;
                };
                bytes = read;
                if bytes.len() < len {
                    self.fail(GL_INVALID_OPERATION);
                    return None;
                }
                &bytes
            }
            // SAFETY: per the contract above.
            None => unsafe { list(from.cast(), len) },
        };
        let texels = match have {
            Some(have) => unpack(fmt, have, &place, size, from),
            None => unpack_depths(fmt, ty, bpp, &place, size, from),
        };
        if texels.is_none() {
            self.fail(GL_OUT_OF_MEMORY);
        }
        texels
    }

    fn shape(
        &mut self,
        target: u32,
        level: i32,
        fmt: Option<&'static Fmt>,
        size: [i32; 3],
    ) -> Option<Arc<Store>> {
        let Some(fmt) = fmt else {
            self.fail(GL_INVALID_ENUM);
            return None;
        };
        let of = face(target).0;
        if !(0..=14).contains(&level) || !within_limits(of, level, size) {
            self.fail(GL_INVALID_VALUE);
            return None;
        }
        let t = self.texture(target)?;
        let mut t = lock(&t);
        if t.immutable {
            self.fail(GL_INVALID_OPERATION);
            return None;
        }
        let size = size.map(|s| s as u32);
        if size.contains(&0) {
            t.store = None;
            return None;
        }
        let whole = if of == GL_TEXTURE_CUBE_MAP {
            [size[0], size[1], 6]
        } else {
            size
        };
        let gpu = Arc::clone(&self.gpu);
        let store = t.shape(&gpu, &mut self.rec, fmt, level as u32, whole);
        match store {
            Some(_) => t.defined |= 1 << level,
            None => self.fail(GL_OUT_OF_MEMORY),
        }
        store
    }

    /// # Safety
    /// As `texels`.
    unsafe fn tex_image(
        &mut self,
        target: u32,
        level: i32,
        internal: u32,
        size: [i32; 3],
        kind: [u32; 2],
        from: *const c_void,
    ) {
        let fmt = asked(internal, kind[0], kind[1]);
        let Some(store) = self.shape(target, level, fmt, size) else {
            return;
        };
        let size = size.map(|s| s as u32);
        // SAFETY: per the contract above.
        if let Some(texels) = unsafe { self.texels(store.fmt, kind, size, from) } {
            let at = At {
                level: level as u32,
                layer: face(target).1,
                x: 0,
                y: 0,
            };
            store.write(&mut self.rec, at, size, &texels);
        }
    }

    /// # Safety
    /// As `texels`.
    unsafe fn tex_sub_image(
        &mut self,
        target: u32,
        level: i32,
        [x, y, z]: [i32; 3],
        size: [i32; 3],
        kind: [u32; 2],
        from: *const c_void,
    ) {
        let (_, face) = face(target);
        let Some(t) = self.texture(target) else {
            return;
        };
        let Some(store) = lock(&t).store.clone() else {
            return self.fail(GL_INVALID_OPERATION);
        };
        let l = level as u32;
        if !store.holds(level, [x, y, z.saturating_add(face as i32)], size) {
            return self.fail(GL_INVALID_VALUE);
        }
        let size = size.map(|s| s as u32);
        // SAFETY: per the contract above.
        if let Some(texels) = unsafe { self.texels(store.fmt, kind, size, from) } {
            let layer = face + z as u32;
            store.write(
                &mut self.rec,
                At {
                    level: l,
                    layer,
                    x: x as u32,
                    y: y as u32,
                },
                size,
                &texels,
            );
        }
    }

    fn storage(&mut self, target: u32, levels: i32, internal: u32, size: [i32; 3]) {
        let Some(fmt) = sized(internal) else {
            return self.fail(GL_INVALID_ENUM);
        };
        let Some(t) = self.texture(target) else {
            return;
        };
        let mut t = lock(&t);
        if levels < 1 || size.iter().any(|&s| s < 1) || !within_limits(target, 0, size) {
            return self.fail(GL_INVALID_VALUE);
        }
        let (levels, size) = (levels as u32, size.map(|s| s as u32));
        if t.immutable || levels > whole_chain(target, size) {
            return self.fail(GL_INVALID_OPERATION);
        }
        let Some(store) = Store::new(&self.gpu, fmt, target, size, levels) else {
            return self.fail(GL_OUT_OF_MEMORY);
        };
        t.store = Some(store);
        (t.immutable, t.defined) = (true, u32::MAX);
    }

    fn copy_tex(&mut self, target: u32, level: i32, to: [i32; 3], [x, y, w, h]: [i32; 4]) {
        let (_, face) = face(target);
        let Some(t) = self.texture(target) else {
            return;
        };
        let store = lock(&t).store.clone();
        let from = lock(&self.read_from).read_target();
        let (Some(store), Some(from)) = (store, from) else {
            return self.fail(GL_INVALID_FRAMEBUFFER_OPERATION);
        };
        let to = [to[0], to[1], to[2] + face as i32];
        if !store.holds(level, to, [w, h, 1]) {
            return self.fail(GL_INVALID_VALUE);
        }
        let level = level as u32;
        let [dw, dh, _] = store.mip(level);
        let area = |of, level, layer, [x, y]: [i32; 2]| {
            let corners = [x, y, x.saturating_add(w), y.saturating_add(h)];
            Area {
                corners,
                ..Area::whole(of, level, layer)
            }
        };
        Store::blit(
            &mut self.rec,
            &area(&from.store, from.level, from.layer, [x, y]),
            &area(&store, level, to[2] as u32, [to[0], to[1]]),
            false,
            Some(crate::context::rect(0, 0, dw, dh)),
        );
    }

    /// # Safety
    /// `to` has that room, or is where they go in the buffer bound to take
    /// them.
    unsafe fn read_pixels(
        &mut self,
        [x, y, w, h]: [i32; 4],
        [format, ty]: [u32; 2],
        most: usize,
        to: *mut c_void,
    ) {
        let fb = Arc::clone(&self.read_from);
        let Some(aim) = lock(&fb).read_target() else {
            return self.fail(GL_INVALID_FRAMEBUFFER_OPERATION);
        };
        if w < 0 || h < 0 {
            return self.fail(GL_INVALID_VALUE);
        }
        let Some(want) = client(format, ty) else {
            return self.fail(GL_INVALID_ENUM);
        };
        let bpp = usize::from(want.block_size);
        let into = self.buffers.get(&GL_PIXEL_PACK_BUFFER).cloned();
        let has = |b: &Ref<Buffer>| lock(b).size.saturating_sub(to as usize);
        let most = into.as_ref().map_or(most, has);
        let place = self.pack.place(bpp, [w as u32, h as u32, 1]);
        let Some(place) = place.filter(|p| p.bytes <= most) else {
            return self.fail(GL_INVALID_OPERATION);
        };
        let [fw, fh, _] = aim.store.mip(aim.level).map(|s| s as i32);
        let [x0, y0] = [x.max(0), y.max(0)];
        let [x1, y1] = [x.saturating_add(w).min(fw), y.saturating_add(h).min(fh)];
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let at = At {
            level: aim.level,
            layer: aim.layer,
            x: x0 as u32,
            y: y0 as u32,
        };
        let inner = [(x1 - x0) as u32, (y1 - y0) as u32];
        let gpu = Arc::clone(&self.gpu);
        let texels = aim.store.read(&gpu, &mut self.rec, at, inner);
        let Some(texels) = texels.and_then(|t| pack(aim.store.fmt, want, t)) else {
            return self.fail(GL_OUT_OF_MEMORY);
        };
        let row = inner[0] as usize * bpp;
        let first = place.first + (y0 - y) as usize * place.row + (x0 - x) as usize * bpp;
        let rows = texels.chunks_exact(row).enumerate();
        let rows = rows.map(|(i, texels)| (first + i * place.row, texels));
        match into {
            Some(b) => {
                let mut b = lock(&b);
                rows.for_each(|(at, texels)| b.write(&mut self.rec, to as usize + at, texels));
            }
            None => {
                for (at, texels) in rows {
                    // SAFETY: per the contract above.
                    let to = unsafe { room(to.cast::<u8>().add(at), row) };
                    to.copy_from_slice(texels);
                }
            }
        }
    }

    fn blit(&mut self, from: [i32; 4], to: [i32; 4], mask: u32, filter: u32) {
        let (r, d) = (Arc::clone(&self.read_from), Arc::clone(&self.draw_to));
        let kept = Some(self.state.scissored(lock(&d).size()));
        let deep = GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT;
        if mask & deep != 0 && filter != GL_NEAREST {
            return self.fail(GL_INVALID_OPERATION);
        }
        for (bit, plane) in [
            (GL_COLOR_BUFFER_BIT, VK_IMAGE_ASPECT_COLOR_BIT),
            (GL_DEPTH_BUFFER_BIT, VK_IMAGE_ASPECT_DEPTH_BIT),
            (GL_STENCIL_BUFFER_BIT, VK_IMAGE_ASPECT_STENCIL_BIT),
        ] {
            if mask & bit == 0 {
                continue;
            }
            let [src, dst] = [(&r, true), (&d, false)].map(|(fb, reads)| {
                let fb = lock(fb);
                match bit {
                    GL_DEPTH_BUFFER_BIT => seen(&fb.depth),
                    GL_STENCIL_BUFFER_BIT => seen(&fb.stencil),
                    _ if reads => fb.read_target(),
                    _ => fb.draw_target(0),
                }
            });
            let (Some(src), Some(dst)) = (src, dst) else {
                continue;
            };
            if bit != GL_COLOR_BUFFER_BIT && src.store.fmt.gl != dst.store.fmt.gl {
                return self.fail(GL_INVALID_OPERATION);
            }
            let area = |a, corners| area(a, plane, corners);
            let linear = filter == GL_LINEAR;
            Store::blit(
                &mut self.rec,
                &area(&src, from),
                &area(&dst, to),
                linear,
                kept,
            );
        }
    }

    fn renderbuffer(&mut self, internal: u32, w: i32, h: i32) {
        let Some(r) = self.renderbuffer.clone() else {
            return self.fail(GL_INVALID_OPERATION);
        };
        let Some(fmt) = sized(internal) else {
            return self.fail(GL_INVALID_ENUM);
        };
        if !within_limits(GL_RENDERBUFFER, 0, [w, h, 1]) {
            return self.fail(GL_INVALID_VALUE);
        }
        let size = [w as u32, h as u32, 1];
        let store = Store::new(&self.gpu, fmt, GL_TEXTURE_2D, size, 1);
        if w * h > 0 && store.is_none() {
            self.fail(GL_OUT_OF_MEMORY);
        }
        lock(&r).store = store;
    }

    fn compiled(&mut self, name: u32) -> Option<Ref<Shader>> {
        let found = lock(&self.share).shaders.get(name);
        if found.is_none() {
            self.fail(GL_INVALID_VALUE);
        }
        found
    }

    fn linked(&mut self, name: u32) -> Option<Ref<Program>> {
        let found = lock(&self.share).programs.get(name);
        if found.is_none() {
            self.fail(GL_INVALID_VALUE);
        }
        found
    }

    fn uniform<T: Scalar>(&mut self, location: i32, shape: [u8; 2], v: &[T]) {
        let Some(p) = self.program.clone() else {
            return self.fail(GL_INVALID_OPERATION);
        };
        if !lock(&p).set(location, shape, v) {
            self.fail(GL_INVALID_OPERATION);
        }
    }

    /// # Safety
    /// `v` has room for `most` bytes, or for the uniform.
    unsafe fn uniform_to<T>(
        &mut self,
        name: u32,
        at: i32,
        most: i32,
        v: *mut T,
        of: fn(Num, u32) -> T,
    ) {
        let Some(p) = self.linked(name) else { return };
        let found = lock(&p).get(at);
        match found.filter(|(_, words)| words.len() * 4 <= most.max(0) as usize) {
            // SAFETY: per the contract above.
            Some((num, words)) => (0..).zip(words).for_each(|(i, w)| unsafe {
                v.add(i).write(of(num, w));
            }),
            None => self.fail(GL_INVALID_OPERATION),
        }
    }

    /// # Safety
    /// `v` holds `n` matrices of `shape`.
    unsafe fn matrix(&mut self, at: i32, n: i32, turned: u8, v: *const f32, [c, r]: [u8; 2]) {
        // SAFETY: per the contract above.
        let v = unsafe { list(v, i64::from(n) * i64::from(c * r)) };
        if turned == 0 {
            return self.uniform(at, [c, r], v);
        }
        let (cols, rows) = (usize::from(c), usize::from(r));
        let each = cols * rows;
        let of = |i| v[i / each * each + i % each % rows * cols + i % each / rows];
        let v: Vec<f32> = (0..v.len()).map(of).collect();
        self.uniform(at, [c, r], &v);
    }

    fn value<T: Scalar>(&mut self, at: u32, v: [T; 4]) {
        let (words, num) = (v.map(T::bits), T::NUM);
        match self.values.get_mut(at as usize) {
            Some(v) => *v = AttributeValue { words, num },
            None => self.fail(GL_INVALID_VALUE),
        }
    }

    fn array(&mut self, at: u32, f: impl FnOnce(&mut crate::draw::Array)) {
        if at as usize >= ATTRIBUTES {
            return self.fail(GL_INVALID_VALUE);
        }
        f(&mut lock(&self.array).arrays[at as usize]);
    }

    fn clear_color<T: Scalar>(&mut self, i: i32, v: [T; 4]) {
        let mut spec = ClearSpec::default();
        match spec.colors.get_mut(i as usize) {
            Some(c) => *c = Some(v.map(|v| f32::from_bits(v.bits()))),
            None => return self.fail(GL_INVALID_VALUE),
        }
        self.clear_with(spec);
    }

    fn attribute(&mut self, at: u32, name: u32) -> Vec<f64> {
        let array = Arc::clone(&self.array);
        let array = lock(&array);
        let Some(v) = array.arrays.get(at as usize) else {
            self.fail(GL_INVALID_VALUE);
            return Vec::new();
        };
        let one = |x: u32| vec![f64::from(x)];
        match name {
            GL_CURRENT_VERTEX_ATTRIB => self.values[at as usize].read(),
            GL_VERTEX_ATTRIB_ARRAY_ENABLED => one(v.on.into()),
            GL_VERTEX_ATTRIB_ARRAY_SIZE => one(v.size as u32),
            GL_VERTEX_ATTRIB_ARRAY_STRIDE => one(v.stride as u32),
            GL_VERTEX_ATTRIB_ARRAY_TYPE => one(v.ty),
            GL_VERTEX_ATTRIB_ARRAY_NORMALIZED => one((v.kind == Kind::Normalized).into()),
            GL_VERTEX_ATTRIB_ARRAY_INTEGER => one((v.kind == Kind::Whole).into()),
            GL_VERTEX_ATTRIB_ARRAY_DIVISOR => one(v.divisor),
            GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING => one(match &v.place {
                Place::Buffer(b, _) => lock(b).name,
                _ => 0,
            }),
            _ => {
                self.fail(GL_INVALID_ENUM);
                Vec::new()
            }
        }
    }

    fn sync(&self, s: *mut c_void) -> Option<Arc<Fence>> {
        lock(&self.share).syncs.get(u32::try_from(s.addr()).ok()?)
    }

    pub(crate) fn fence(&mut self) -> Option<Fence> {
        let end = End::Ours(self.rec.mark()?);
        let gpu = Arc::clone(&self.gpu);
        Some(Fence { gpu, end })
    }

    fn point(&mut self, at: u32, size: i32, ty: u32, kind: Kind, stride: i32, p: Client) {
        if !(1..=4).contains(&size) || stride < 0 {
            return self.fail(GL_INVALID_VALUE);
        }
        let place = match self.buffers.get(&GL_ARRAY_BUFFER) {
            Some(b) => Place::Buffer(Arc::clone(b), p.offset()),
            None => Place::Client(p),
        };
        self.array(at, |a| {
            *a = Array {
                on: a.on,
                divisor: a.divisor,
                size: size as usize,
                ty,
                kind,
                stride: stride as usize,
                place,
            }
        });
    }

    fn queried(&mut self, name: u32, what: u32) -> Option<u64> {
        let Some(q) = self.queries.get(name) else {
            self.fail(GL_INVALID_OPERATION);
            return None;
        };
        let q = lock(&q);
        match what {
            GL_QUERY_RESULT => Some(self.result(&q)),
            GL_QUERY_RESULT_AVAILABLE => Some(self.has_result_within(&q, 0).into()),
            _ => {
                self.fail(GL_INVALID_ENUM);
                None
            }
        }
    }

    /// # Safety
    /// `v` has room for one.
    unsafe fn query_to<T: TryFrom<u64>>(&mut self, name: u32, what: u32, v: *mut T, most: T) {
        if let Some(n) = self.queried(name, what) {
            // SAFETY: per the contract above.
            unsafe { v.write(T::try_from(n).unwrap_or(most)) };
        }
    }

    fn drawn(&mut self, mode: u32, [first, count, instances]: [i32; 3], ask: Ask) {
        let whole = [first, count, instances].map(u32::try_from);
        let [Ok(first), Ok(count), Ok(instances)] = whole else {
            return self.fail(GL_INVALID_VALUE);
        };
        self.draw(Ask {
            mode,
            first,
            count: count as usize,
            instances,
            ..ask
        });
    }
}

/// # Safety
/// As `Client::new`.
unsafe fn indexed(ty: u32, at: *const c_void, base: i32) -> Ask {
    // SAFETY: per the contract above.
    let at = unsafe { Client::new(at) };
    Ask {
        indices: Some(Indices { ty, at }),
        base,
        ..Ask::default()
    }
}

fn area(a: &Subresource, plane: VkImageAspectFlags, corners: [i32; 4]) -> Area<'_> {
    Area {
        plane,
        corners,
        ..Area::whole(&a.store, a.level, a.layer)
    }
}

fn as_float(num: Num, w: u32) -> f32 {
    match num {
        Num::Float => f32::from_bits(w),
        Num::Int => w as i32 as f32,
        Num::Uint | Num::Bool => w as f32,
    }
}

fn as_int(num: Num, w: u32) -> i32 {
    match num {
        Num::Float => f32::from_bits(w).round_ties_even() as i32,
        _ => w as i32,
    }
}

/// # Safety
/// `v` has room for what `name` says.
unsafe fn give<T: Copy>(c: &mut Context, name: u32, v: *mut T, as_t: impl Fn(f64) -> T) {
    let Some(all) = got(c, name) else {
        return c.fail(GL_INVALID_ENUM);
    };
    for (i, x) in all.into_iter().enumerate() {
        // SAFETY: per the contract above.
        unsafe { v.add(i).write(as_t(x)) };
    }
}

/// # Safety
/// `out` has room for one value, or is null.
unsafe fn tell(out: *mut i32, v: impl Into<i64>) {
    // SAFETY: per the contract above.
    if let Some(out) = unsafe { out.as_mut() } {
        *out = v.into() as i32;
    }
}

api! {
    PFN_glGetError get_error() -> u32 = lost |c| c.take_error();
    PFN_glGetGraphicsResetStatusEXT reset_status() -> u32 = lost |c| {
        if c.loss != Loss::Unreported || !c.is_lost() {
            return GL_NO_ERROR;
        }
        c.loss = Loss::Reported;
        match c.gpu.shared.stands() {
            true => GL_GUILTY_CONTEXT_RESET_EXT,
            false => GL_UNKNOWN_CONTEXT_RESET_EXT,
        }
    };
    PFN_glGetString get_string(name: u32) -> *const u8 = lost |c| match name {
        GL_VENDOR | GL_RENDERER => NAME.as_ptr().cast(),
        GL_VERSION => VERSION.as_ptr().cast(),
        GL_SHADING_LANGUAGE_VERSION => LANGUAGE.as_ptr().cast(),
        GL_EXTENSIONS => {
            static ALL: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();
            let all = ALL.get_or_init(|| {
                let names: Vec<&str> = EXTENSIONS.iter().filter_map(|e| e.to_str().ok()).collect();
                std::ffi::CString::new(names.join(" ")).unwrap_or_default()
            });
            all.as_ptr().cast()
        }
        _ => {
            c.fail(GL_INVALID_ENUM);
            core::ptr::null()
        }
    };
    PFN_glGetStringi get_string_i(name: u32, i: u32) -> *const u8 = lost |c| {
        match EXTENSIONS.get(i as usize).filter(|_| name == GL_EXTENSIONS) {
            Some(e) => e.as_ptr().cast(),
            None => {
                c.fail(GL_INVALID_VALUE);
                core::ptr::null()
            }
        }
    };
    PFN_glGetIntegerv get_integer(name: u32, v: *mut i32) = unsafe |c| {
        give(c, name, v, |x| x.round_ties_even() as i64 as i32)
    };
    PFN_glGetInteger64v get_integer_64(name: u32, v: *mut i64) = unsafe |c| {
        give(c, name, v, |x| x.round_ties_even() as i64)
    };
    PFN_glGetFloatv get_float(name: u32, v: *mut f32) = unsafe |c| {
        give(c, name, v, |x| x as f32)
    };
    PFN_glGetBooleanv get_boolean(name: u32, v: *mut u8) = unsafe |c| {
        give(c, name, v, |x| u8::from(x != 0.0))
    };
    PFN_glEnable enable(cap: u32) = |c| c.switch(cap, true);
    PFN_glDisable disable(cap: u32) = |c| c.switch(cap, false);
    PFN_glIsEnabled is_enabled(cap: u32) -> u8 = |c| {
        enabled(&mut c.state.on, cap).map_or(0, |on| u8::from(*on))
    };
    PFN_glHint hint(_target: u32, _mode: u32) = |_c| ();
    PFN_glFlush flush() = |c| c.rec.flush();
    PFN_glFinish finish() = |c| {
        c.rec.flush();
        c.rec.finish();
    };
    PFN_glViewport viewport(x: i32, y: i32, w: i32, h: i32) = |c| {
        if w < 0 || h < 0 {
            return c.fail(GL_INVALID_VALUE);
        }
        c.state.viewport = [x, y, w.min(MOST_WIDE), h.min(MOST_WIDE)];
    };
    PFN_glScissor scissor(x: i32, y: i32, w: i32, h: i32) = |c| {
        if w < 0 || h < 0 {
            return c.fail(GL_INVALID_VALUE);
        }
        c.state.scissor = [x, y, w, h];
    };
    PFN_glClearColor clear_color(r: f32, g: f32, b: f32, a: f32) = |c| c.state.clear_color = [r, g, b, a];
    PFN_glClearDepthf clear_depth(d: f32) = |c| c.state.clear_depth = d.clamp(0.0, 1.0);
    PFN_glClearStencil clear_stencil(s: i32) = |c| c.state.clear_stencil = s;
    PFN_glClear clear(mask: u32) = |c| {
        if mask & !(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT) != 0 {
            return c.fail(GL_INVALID_VALUE);
        }
        c.clear(mask);
    };
    PFN_glClearBufferfv clear_buffer_f(what: u32, i: i32, v: *const f32) = unsafe |c| {
        match what {
            GL_COLOR => c.clear_color(i, *v.cast::<[f32; 4]>()),
            GL_DEPTH => {
                let spec = ClearSpec { depth: Some((*v).clamp(0.0, 1.0)), ..ClearSpec::default() };
                c.clear_with(spec);
            }
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glClearBufferiv clear_buffer_i(what: u32, i: i32, v: *const i32) = unsafe |c| {
        match what {
            GL_COLOR => c.clear_color(i, *v.cast::<[i32; 4]>()),
            GL_STENCIL => {
                let stencil = Some(*v as u32 & 0xff);
                c.clear_with(ClearSpec { stencil, ..ClearSpec::default() });
            }
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glClearBufferuiv clear_buffer_u(what: u32, i: i32, v: *const u32) = unsafe |c| {
        match what {
            GL_COLOR => c.clear_color(i, *v.cast::<[u32; 4]>()),
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glClearBufferfi clear_buffer_fi(what: u32, _i: i32, d: f32, s: i32) = |c| {
        if what != GL_DEPTH_STENCIL {
            return c.fail(GL_INVALID_ENUM);
        }
        let (depth, stencil) = (Some(d.clamp(0.0, 1.0)), Some(s as u32 & 0xff));
        c.clear_with(ClearSpec { depth, stencil, ..ClearSpec::default() });
    };
    PFN_glColorMask color_mask(r: u8, g: u8, b: u8, a: u8) = |c| {
        let bit = |v: u8, i: u32| u32::from(v != 0) << i;
        c.state.color_write = bit(r, 0) | bit(g, 1) | bit(b, 2) | bit(a, 3);
    };
    PFN_glDepthMask depth_mask(on: u8) = |c| c.state.depth_write = on != 0;
    PFN_glDepthFunc depth_func(op: u32) = |c| match op {
        GL_NEVER..=GL_ALWAYS => c.state.depth_op = op,
        _ => c.fail(GL_INVALID_ENUM),
    };
    PFN_glDepthRangef depth_range(n: f32, f: f32) = |c| {
        c.state.depth_range = [n.clamp(0.0, 1.0), f.clamp(0.0, 1.0)];
    };
    PFN_glCullFace cull_face(face: u32) = |c| match face {
        GL_FRONT | GL_BACK | GL_FRONT_AND_BACK => c.state.cull = face,
        _ => c.fail(GL_INVALID_ENUM),
    };
    PFN_glFrontFace front_face(way: u32) = |c| match way {
        GL_CW | GL_CCW => c.state.front = way,
        _ => c.fail(GL_INVALID_ENUM),
    };
    PFN_glLineWidth line_width(w: f32) = |c| match w > 0.0 {
        true => c.state.line_width = w,
        false => c.fail(GL_INVALID_VALUE),
    };
    PFN_glPolygonOffset polygon_offset(factor: f32, units: f32) = |c| c.state.offset = [factor, units];
    PFN_glSampleCoverage sample_coverage(_value: f32, _invert: u8) = |_c| ();
    PFN_glStencilFunc stencil_func(op: u32, r: i32, mask: u32) = |c| {
        c.stencil(GL_FRONT_AND_BACK, |f| f.test(op, r, mask));
    };
    PFN_glStencilFuncSeparate stencil_func_of(face: u32, op: u32, r: i32, mask: u32) = |c| {
        c.stencil(face, |f| f.test(op, r, mask));
    };
    PFN_glStencilOp stencil_op(fail: u32, depth_fail: u32, pass: u32) = |c| {
        c.stencil(GL_FRONT_AND_BACK, |f| f.change(fail, depth_fail, pass));
    };
    PFN_glStencilOpSeparate stencil_op_of(face: u32, fail: u32, depth_fail: u32, pass: u32) = |c| {
        c.stencil(face, |f| f.change(fail, depth_fail, pass));
    };
    PFN_glStencilMask stencil_mask(mask: u32) = |c| c.stencil(GL_FRONT_AND_BACK, |f| f.write = mask);
    PFN_glStencilMaskSeparate stencil_mask_of(face: u32, mask: u32) = |c| {
        c.stencil(face, |f| f.write = mask);
    };
    PFN_glBlendFunc blend_func(src: u32, dst: u32) = |c| c.state.factors = [src, dst, src, dst];
    PFN_glBlendFuncSeparate blend_func_separate(s: u32, d: u32, sa: u32, da: u32) = |c| {
        c.state.factors = [s, d, sa, da];
    };
    PFN_glBlendEquation blend_equation(op: u32) = |c| c.state.ops = [op, op];
    PFN_glBlendEquationSeparate blend_equation_separate(op: u32, a: u32) = |c| c.state.ops = [op, a];
    PFN_glBlendColor blend_color(r: f32, g: f32, b: f32, a: f32) = |c| c.state.blend_color = [r, g, b, a];
    PFN_glPixelStorei pixel_store(name: u32, v: i32) = |c| {
        let Ok(v) = usize::try_from(v) else { return c.fail(GL_INVALID_VALUE) };
        match name {
            GL_PACK_ALIGNMENT if v.is_power_of_two() && v <= 8 => c.pack.align = v,
            GL_UNPACK_ALIGNMENT if v.is_power_of_two() && v <= 8 => c.unpack.align = v,
            GL_PACK_ALIGNMENT | GL_UNPACK_ALIGNMENT => c.fail(GL_INVALID_VALUE),
            GL_PACK_ROW_LENGTH => c.pack.length = v,
            GL_PACK_SKIP_PIXELS => c.pack.skip_pixels = v,
            GL_PACK_SKIP_ROWS => c.pack.skip_rows = v,
            GL_UNPACK_ROW_LENGTH => c.unpack.length = v,
            GL_UNPACK_IMAGE_HEIGHT => c.unpack.height = v,
            GL_UNPACK_SKIP_PIXELS => c.unpack.skip_pixels = v,
            GL_UNPACK_SKIP_ROWS => c.unpack.skip_rows = v,
            GL_UNPACK_SKIP_IMAGES => c.unpack.skip_images = v,
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glReadPixels read_pixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, to: *mut c_void) = unsafe |c| {
        c.read_pixels([x, y, w, h], [format, ty], usize::MAX, to)
    };
    PFN_glReadnPixelsEXT read_n_pixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, most: i32, to: *mut c_void) = unsafe |c| {
        c.read_pixels([x, y, w, h], [format, ty], most.max(0) as usize, to)
    };

    PFN_glGenBuffers gen_buffers(n: i32, names: *mut u32) = unsafe |c| {
        reserve(&mut lock(&c.share).buffers, n, names)
    };
    PFN_glDeleteBuffers delete_buffers(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            let Some(gone) = lock(&c.share).buffers.remove(name) else { continue };
            c.buffers.retain(|_, b| !Arc::ptr_eq(b, &gone));
            let mut array = lock(&c.array);
            array.elements.take_if(|b| Arc::ptr_eq(b, &gone));
            for a in &mut array.arrays {
                if matches!(&a.place, Place::Buffer(b, _) if Arc::ptr_eq(b, &gone)) {
                    a.place = Place::Nowhere;
                }
            }
        }
    };
    PFN_glIsBuffer is_buffer(name: u32) -> u8 = |c| u8::from(lock(&c.share).buffers.get(name).is_some());
    PFN_glBindBuffer bind_buffer(target: u32, name: u32) = |c| c.bind_buffer(target, name);
    PFN_glBindBufferBase bind_buffer_base(target: u32, i: u32, name: u32) = |c| {
        c.bind_buffer(target, name);
        if target == GL_TRANSFORM_FEEDBACK_BUFFER && i < 4 {
            return;
        }
        let b = c.buffers.get(&target).cloned();
        match c.uniform.get_mut(i as usize).filter(|_| target == GL_UNIFORM_BUFFER) {
            Some(slot) => *slot = b.map(|buffer| UniformBuffer { buffer, at: 0, bytes: None }),
            None => c.fail(GL_INVALID_VALUE),
        }
    };
    PFN_glBindBufferRange bind_buffer_range(target: u32, i: u32, name: u32, at: isize, len: isize) = |c| {
        c.bind_buffer(target, name);
        let b = c.buffers.get(&target).cloned();
        let sound = target == GL_UNIFORM_BUFFER && at >= 0 && len > 0 && at % UNIFORM_ALIGNMENT == 0;
        match c.uniform.get_mut(i as usize).filter(|_| sound || name == 0) {
            Some(slot) => {
                let (at, bytes) = (at as usize, Some(len as usize));
                *slot = b.map(|buffer| UniformBuffer { buffer, at, bytes });
            }
            None => c.fail(GL_INVALID_VALUE),
        }
    };
    PFN_glBufferData buffer_data(target: u32, size: isize, data: *const c_void, usage: u32) = unsafe |c| {
        let Some(b) = c.buffer(target) else { return };
        let Ok(size) = usize::try_from(size) else { return c.fail(GL_INVALID_VALUE) };
        let mut b = lock(&b);
        if b.immutable {
            return c.fail(GL_INVALID_OPERATION);
        }
        b.usage = usage;
        if !b.orphan(&c.gpu, size) {
            return c.fail(GL_OUT_OF_MEMORY);
        }
        b.write(&mut c.rec, 0, list(data.cast(), size));
    };
    PFN_glBufferStorageEXT buffer_storage(target: u32, size: isize, data: *const c_void, allowed: u32) = unsafe |c| {
        const READ_WRITE: u32 = GL_MAP_READ_BIT | GL_MAP_WRITE_BIT;
        const ALL: u32 = READ_WRITE | GL_MAP_PERSISTENT_BIT_EXT | GL_MAP_COHERENT_BIT_EXT
            | GL_DYNAMIC_STORAGE_BIT_EXT | GL_CLIENT_STORAGE_BIT_EXT;
        let Some(b) = c.buffer(target) else { return };
        let asks = |bit| allowed & bit != 0;
        let bad = size <= 0 || allowed & !ALL != 0
            || asks(GL_MAP_PERSISTENT_BIT_EXT) && !asks(READ_WRITE)
            || asks(GL_MAP_COHERENT_BIT_EXT) && !asks(GL_MAP_PERSISTENT_BIT_EXT);
        if bad {
            return c.fail(GL_INVALID_VALUE);
        }
        let mut b = lock(&b);
        if b.immutable {
            return c.fail(GL_INVALID_OPERATION);
        }
        if !b.orphan(&c.gpu, size as usize) {
            return c.fail(GL_OUT_OF_MEMORY);
        }
        b.write(&mut c.rec, 0, list(data.cast(), size));
        (b.immutable, b.storage_flags) = (true, allowed);
    };
    PFN_glBufferSubData buffer_sub_data(target: u32, at: isize, size: isize, data: *const c_void) = unsafe |c| {
        let Some(b) = c.buffer(target) else { return };
        let mut b = lock(&b);
        let Some(to) = b.range(at, size) else { return c.fail(GL_INVALID_VALUE) };
        let held = b.map.is_some_and(|m| m.access & GL_MAP_PERSISTENT_BIT_EXT == 0);
        if held || b.storage_flags & GL_DYNAMIC_STORAGE_BIT_EXT == 0 {
            return c.fail(GL_INVALID_OPERATION);
        }
        b.write(&mut c.rec, to.start, list(data.cast(), size));
    };
    PFN_glCopyBufferSubData copy_buffer(from: u32, to: u32, a: isize, b: isize, size: isize) = |c| {
        let (Some(src), Some(dst)) = (c.buffer(from), c.buffer(to)) else { return };
        // One lock at a time: both may be one buffer.
        let mut src = lock(&src);
        let from = src.range(a, size);
        let va = src.used_by(&mut c.rec).map(|mem| mem.chunk.va);
        drop(src);
        let mut dst = lock(&dst);
        let (Some(from), Some(to)) = (from, dst.range(b, size)) else {
            return c.fail(GL_INVALID_VALUE);
        };
        if let Some(va) = va {
            dst.fill(&mut c.rec, to.start, va + from.start as u64, from.len());
        }
    };
    PFN_glMapBufferRange map_buffer(target: u32, at: isize, len: isize, access: u32) -> *mut c_void = |c| {
        let Some(b) = c.buffer(target) else { return core::ptr::null_mut() };
        let mut b = lock(&b);
        let gpu = Arc::clone(&c.gpu);
        let asks = |bit| access & bit != 0;
        let anew = GL_MAP_INVALIDATE_RANGE_BIT | GL_MAP_INVALIDATE_BUFFER_BIT;
        let kept = GL_MAP_READ_BIT | GL_MAP_WRITE_BIT | GL_MAP_PERSISTENT_BIT_EXT | GL_MAP_COHERENT_BIT_EXT;
        let Some(range) = b.range(at, len) else {
            c.fail(GL_INVALID_VALUE);
            return core::ptr::null_mut();
        };
        let bad = len == 0 || b.map.is_some()
            || !asks(GL_MAP_READ_BIT | GL_MAP_WRITE_BIT)
            || asks(GL_MAP_READ_BIT) && asks(anew | GL_MAP_UNSYNCHRONIZED_BIT)
            || asks(GL_MAP_FLUSH_EXPLICIT_BIT) && !asks(GL_MAP_WRITE_BIT)
            || access & kept & !b.storage_flags != 0;
        if bad {
            c.fail(GL_INVALID_OPERATION);
            return core::ptr::null_mut();
        }
        let map = Map { at: range.start, len: range.len(), access };
        b.map(&gpu, &mut c.rec, map).map_or(core::ptr::null_mut(), |p| p.cast())
    };
    PFN_glFlushMappedBufferRange flush_mapped(_target: u32, _at: isize, _len: isize) = |_c| ();
    PFN_glUnmapBuffer unmap_buffer(target: u32) -> u8 = |c| {
        let Some(b) = c.buffer(target) else { return 0 };
        let was = lock(&b).map.take();
        if was.is_none() {
            c.fail(GL_INVALID_OPERATION);
        }
        u8::from(was.is_some())
    };
    PFN_glGetBufferParameteriv buffer_parameter(target: u32, name: u32, v: *mut i32) = unsafe |c| {
        let Some(b) = c.buffer(target) else { return };
        let b = lock(&b);
        match name {
            GL_BUFFER_SIZE => tell(v, b.size as i64),
            GL_BUFFER_USAGE => tell(v, b.usage),
            GL_BUFFER_MAPPED => tell(v, i32::from(b.map.is_some())),
            GL_BUFFER_MAP_OFFSET => tell(v, b.map.map_or(0, |m| m.at as i64)),
            GL_BUFFER_MAP_LENGTH => tell(v, b.map.map_or(0, |m| m.len as i64)),
            GL_BUFFER_ACCESS_FLAGS => tell(v, b.map.map_or(0, |m| m.access)),
            GL_BUFFER_IMMUTABLE_STORAGE_EXT => tell(v, i32::from(b.immutable)),
            GL_BUFFER_STORAGE_FLAGS_EXT => tell(v, if b.immutable { b.storage_flags } else { 0 }),
            _ => c.fail(GL_INVALID_ENUM),
        }
    };

    PFN_glGenVertexArrays gen_arrays(n: i32, names: *mut u32) = unsafe |c| reserve(&mut c.arrays, n, names);
    PFN_glDeleteVertexArrays delete_arrays(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            if let Some(gone) = c.arrays.remove(name)
                && Arc::ptr_eq(&gone, &c.array)
            {
                c.array = Arc::clone(&c.no_array);
            }
        }
    };
    PFN_glIsVertexArray is_array(name: u32) -> u8 = |c| u8::from(c.arrays.get(name).is_some());
    PFN_glBindVertexArray bind_array(name: u32) = |c| {
        c.array = match name {
            0 => Arc::clone(&c.no_array),
            _ => c.arrays.make(name, || VertexArray { name, ..VertexArray::default() }),
        };
    };
    PFN_glEnableVertexAttribArray enable_array(at: u32) = |c| c.array(at, |a| a.on = true);
    PFN_glDisableVertexAttribArray disable_array(at: u32) = |c| c.array(at, |a| a.on = false);
    PFN_glGetVertexAttribfv attribute_f(at: u32, name: u32, v: *mut f32) = unsafe |c| {
        c.attribute(at, name).into_iter().enumerate().for_each(|(i, x)| v.add(i).write(x as f32))
    };
    PFN_glGetVertexAttribiv attribute_i(at: u32, name: u32, v: *mut i32) = unsafe |c| {
        c.attribute(at, name).into_iter().enumerate().for_each(|(i, x)| v.add(i).write(x as i64 as i32))
    };
    PFN_glVertexAttribDivisor attribute_divisor(at: u32, d: u32) = |c| c.array(at, |a| a.divisor = d);
    PFN_glVertexAttribPointer attribute_pointer(at: u32, size: i32, ty: u32, norm: u8, stride: i32, p: *const c_void) = unsafe |c| {
        let kind = if norm != 0 { Kind::Normalized } else { Kind::Scaled };
        c.point(at, size, ty, kind, stride, Client::new(p));
    };
    PFN_glVertexAttribIPointer attribute_i_pointer(at: u32, size: i32, ty: u32, stride: i32, p: *const c_void) = unsafe |c| {
        c.point(at, size, ty, Kind::Whole, stride, Client::new(p));
    };
    PFN_glVertexAttrib1f attribute_1(at: u32, x: f32) = |c| c.value(at, [x, 0.0, 0.0, 1.0]);
    PFN_glVertexAttrib2f attribute_2(at: u32, x: f32, y: f32) = |c| c.value(at, [x, y, 0.0, 1.0]);
    PFN_glVertexAttrib3f attribute_3(at: u32, x: f32, y: f32, z: f32) = |c| c.value(at, [x, y, z, 1.0]);
    PFN_glVertexAttrib4f attribute_4(at: u32, x: f32, y: f32, z: f32, w: f32) = |c| c.value(at, [x, y, z, w]);
    PFN_glVertexAttrib1fv attribute_1v(at: u32, v: *const f32) = unsafe |c| c.value(at, [*v, 0.0, 0.0, 1.0]);
    PFN_glVertexAttrib2fv attribute_2v(at: u32, v: *const f32) = unsafe |c| c.value(at, [*v, *v.add(1), 0.0, 1.0]);
    PFN_glVertexAttrib3fv attribute_3v(at: u32, v: *const f32) = unsafe |c| c.value(at, [*v, *v.add(1), *v.add(2), 1.0]);
    PFN_glVertexAttrib4fv attribute_4v(at: u32, v: *const f32) = unsafe |c| c.value(at, *v.cast::<[f32; 4]>());
    PFN_glVertexAttribI4i attribute_i4(at: u32, x: i32, y: i32, z: i32, w: i32) = |c| c.value(at, [x, y, z, w]);
    PFN_glVertexAttribI4ui attribute_u4(at: u32, x: u32, y: u32, z: u32, w: u32) = |c| c.value(at, [x, y, z, w]);
    PFN_glVertexAttribI4iv attribute_i4v(at: u32, v: *const i32) = unsafe |c| c.value(at, *v.cast::<[i32; 4]>());
    PFN_glVertexAttribI4uiv attribute_u4v(at: u32, v: *const u32) = unsafe |c| c.value(at, *v.cast::<[u32; 4]>());

    PFN_glDrawArrays draw_arrays(mode: u32, first: i32, count: i32) = |c| c.drawn(mode, [first, count, 1], Ask::default());
    PFN_glDrawArraysInstanced draw_arrays_instanced(mode: u32, first: i32, count: i32, instances: i32) = |c| {
        c.drawn(mode, [first, count, instances], Ask::default())
    };
    PFN_glDrawElements draw_elements(mode: u32, count: i32, ty: u32, at: *const c_void) = unsafe |c| {
        c.drawn(mode, [0, count, 1], indexed(ty, at, 0))
    };
    PFN_glDrawElementsInstanced draw_elements_instanced(mode: u32, count: i32, ty: u32, at: *const c_void, instances: i32) = unsafe |c| {
        c.drawn(mode, [0, count, instances], indexed(ty, at, 0))
    };
    PFN_glDrawRangeElements draw_range(mode: u32, _low: u32, _high: u32, count: i32, ty: u32, at: *const c_void) = unsafe |c| {
        c.drawn(mode, [0, count, 1], indexed(ty, at, 0))
    };
    PFN_glDrawElementsBaseVertexOES draw_base(mode: u32, count: i32, ty: u32, at: *const c_void, base: i32) = unsafe |c| {
        c.drawn(mode, [0, count, 1], indexed(ty, at, base))
    };

    PFN_glCreateShader create_shader(kind: u32) -> u32 = |c| {
        if !matches!(kind, GL_VERTEX_SHADER | GL_FRAGMENT_SHADER) {
            c.fail(GL_INVALID_ENUM);
            return 0;
        }
        let mut share = lock(&c.share);
        let name = share.shaders.reserve();
        share.shaders.make(name, || Shader {
            name,
            vertex: kind == GL_VERTEX_SHADER,
            source: String::new(),
            unit: None,
            log: String::new(),
            deleted: false,
        });
        name
    };
    PFN_glShaderSource shader_source(name: u32, n: i32, texts: *const *const c_char, lengths: *const i32) = unsafe |c| {
        let Some(s) = c.compiled(name) else { return };
        let lengths = list(lengths, if lengths.is_null() { 0 } else { n });
        let mut all = String::new();
        for (i, &t) in list(texts, n).iter().enumerate() {
            match lengths.get(i).filter(|&&l| l >= 0) {
                Some(&l) => all.push_str(&String::from_utf8_lossy(list(t.cast::<u8>(), l))),
                None => all.push_str(&string(t)),
            }
        }
        lock(&s).source = all;
    };
    PFN_glCompileShader compile_shader(name: u32) = |c| {
        let Some(s) = c.compiled(name) else { return };
        let mut s = lock(&s);
        match glsl::compile(&s.source, s.vertex) {
            Ok(unit) => (s.unit, s.log) = (Some(Arc::new(unit)), String::new()),
            Err(log) => (s.unit, s.log) = (None, log),
        }
    };
    PFN_glDeleteShader delete_shader(name: u32) = |c| {
        let mut share = lock(&c.share);
        if let Some(s) = share.shaders.get(name) {
            lock(&s).deleted = true;
        }
        share.sweep();
    };
    PFN_glIsShader is_shader(name: u32) -> u8 = |c| u8::from(lock(&c.share).shaders.get(name).is_some());
    PFN_glGetShaderiv shader_i(name: u32, what: u32, v: *mut i32) = unsafe |c| {
        let Some(s) = c.compiled(name) else { return };
        let s = lock(&s);
        match what {
            GL_SHADER_TYPE => tell(v, if s.vertex { GL_VERTEX_SHADER } else { GL_FRAGMENT_SHADER }),
            GL_COMPILE_STATUS => tell(v, i32::from(s.unit.is_some())),
            GL_INFO_LOG_LENGTH => tell(v, long(&s.log)),
            GL_SHADER_SOURCE_LENGTH => tell(v, long(&s.source)),
            GL_DELETE_STATUS => tell(v, i32::from(s.deleted)),
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glGetShaderInfoLog shader_log(name: u32, most: i32, length: *mut i32, to: *mut c_char) = unsafe |c| {
        let Some(s) = c.compiled(name) else { return };
        say(&lock(&s).log, most, length, to);
    };
    PFN_glGetShaderSource shader_text(name: u32, most: i32, length: *mut i32, to: *mut c_char) = unsafe |c| {
        let Some(s) = c.compiled(name) else { return };
        say(&lock(&s).source, most, length, to);
    };
    PFN_glGetShaderPrecisionFormat shader_precision(_kind: u32, ty: u32, range: *mut i32, bits: *mut i32) = unsafe |_c| {
        let float = matches!(ty, GL_LOW_FLOAT | GL_MEDIUM_FLOAT | GL_HIGH_FLOAT);
        let [low, high, p] = if float { [127, 127, 23] } else { [31, 30, 0] };
        tell(range, low);
        tell(range.add(1), high);
        tell(bits, p);
    };
    PFN_glReleaseShaderCompiler release_compiler() = |_c| ();
    PFN_glCreateProgram create_program() -> u32 = |c| {
        let mut share = lock(&c.share);
        let name = share.programs.reserve();
        share.programs.make(name, || Program::new(name));
        name
    };
    PFN_glDeleteProgram delete_program(name: u32) = |c| {
        let mut share = lock(&c.share);
        if let Some(p) = share.programs.get(name) {
            lock(&p).deleted = true;
        }
        share.sweep();
    };
    PFN_glIsProgram is_program(name: u32) -> u8 = |c| u8::from(lock(&c.share).programs.get(name).is_some());
    PFN_glAttachShader attach_shader(program: u32, shader: u32) = |c| {
        let (Some(p), Some(s)) = (c.linked(program), c.compiled(shader)) else { return };
        let mut p = lock(&p);
        if p.shaders.iter().any(|o| Arc::ptr_eq(o, &s) || lock(o).vertex == lock(&s).vertex) {
            return c.fail(GL_INVALID_OPERATION);
        }
        p.shaders.push(s);
    };
    PFN_glDetachShader detach_shader(program: u32, shader: u32) = |c| {
        let Some(p) = c.linked(program) else { return };
        lock(&p).shaders.retain(|s| lock(s).name != shader);
        lock(&c.share).sweep();
    };
    PFN_glLinkProgram link_program(name: u32) = |c| {
        let Some(p) = c.linked(name) else { return };
        lock(&p).link(&c.gpu);
    };
    PFN_glValidateProgram validate_program(_name: u32) = |_c| ();
    PFN_glUseProgram use_program(name: u32) = |c| {
        let next = if name == 0 {
            None
        } else {
            let Some(p) = c.linked(name) else { return };
            if !lock(&p).good {
                return c.fail(GL_INVALID_OPERATION);
            }
            Some(p)
        };
        let was = core::mem::replace(&mut c.program, next);
        if was.is_some_and(|p| lock(&p).deleted) {
            lock(&c.share).sweep();
        }
    };
    PFN_glGetProgramiv program_i(name: u32, what: u32, v: *mut i32) = unsafe |c| {
        let Some(p) = c.linked(name) else { return };
        let p = lock(&p);
        match what {
            GL_LINK_STATUS | GL_VALIDATE_STATUS => tell(v, i32::from(p.good)),
            GL_DELETE_STATUS => tell(v, i32::from(p.deleted)),
            GL_INFO_LOG_LENGTH => tell(v, long(&p.log)),
            GL_ATTACHED_SHADERS => tell(v, p.shaders.len() as i64),
            GL_ACTIVE_UNIFORMS => tell(v, p.uniforms().len() as i64),
            GL_ACTIVE_UNIFORM_MAX_LENGTH => tell(v, longest(p.uniforms().iter().map(|u| &u.name))),
            GL_ACTIVE_ATTRIBUTES => tell(v, p.attributes().len() as i64),
            GL_ACTIVE_ATTRIBUTE_MAX_LENGTH => tell(v, longest(p.attributes().iter().map(|a| &a.name))),
            GL_ACTIVE_UNIFORM_BLOCKS => tell(v, p.blocks().len() as i64),
            GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH => tell(v, longest(p.blocks().iter().map(|b| &b.name))),
            GL_TRANSFORM_FEEDBACK_BUFFER_MODE => tell(v, GL_INTERLEAVED_ATTRIBS),
            GL_TRANSFORM_FEEDBACK_VARYINGS
            | GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH
            | GL_PROGRAM_BINARY_LENGTH
            | GL_PROGRAM_BINARY_RETRIEVABLE_HINT => tell(v, 0),
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glGetProgramInfoLog program_log(name: u32, most: i32, length: *mut i32, to: *mut c_char) = unsafe |c| {
        let Some(p) = c.linked(name) else { return };
        say(&lock(&p).log, most, length, to);
    };
    PFN_glBindAttribLocation bind_attribute(name: u32, at: u32, text: *const c_char) = unsafe |c| {
        let Some(p) = c.linked(name) else { return };
        if at as usize >= ATTRIBUTES {
            return c.fail(GL_INVALID_VALUE);
        }
        lock(&p).bound_attributes.insert(string(text), at);
    };
    PFN_glGetAttribLocation attribute_location(name: u32, text: *const c_char) -> i32 = unsafe |c| {
        let Some(p) = c.linked(name) else { return -1 };
        let (p, text) = (lock(&p), string(text));
        p.attributes().iter().find(|a| a.name == text).map_or(-1, |a| a.location as i32)
    };
    PFN_glGetActiveAttrib active_attribute(name: u32, i: u32, most: i32, length: *mut i32, size: *mut i32, ty: *mut u32, to: *mut c_char) = unsafe |c| {
        let Some(p) = c.linked(name) else { return };
        let p = lock(&p);
        let Some(a) = p.attributes().get(i as usize) else { return c.fail(GL_INVALID_VALUE) };
        tell(size, 1);
        tell(ty.cast(), enumerant(&a.ty));
        say(&a.name, most, length, to);
    };
    PFN_glGetUniformLocation uniform_location(name: u32, text: *const c_char) -> i32 = unsafe |c| {
        c.linked(name).map_or(-1, |p| lock(&p).location(&string(text)))
    };
    PFN_glGetActiveUniform active_uniform(name: u32, i: u32, most: i32, length: *mut i32, size: *mut i32, ty: *mut u32, to: *mut c_char) = unsafe |c| {
        let Some(p) = c.linked(name) else { return };
        let p = lock(&p);
        let Some(u) = p.uniforms().get(i as usize) else { return c.fail(GL_INVALID_VALUE) };
        tell(size, u.count);
        tell(ty.cast(), enumerant(&u.ty));
        say(&u.name, most, length, to);
    };
    PFN_glGetUniformfv uniform_f(name: u32, at: i32, v: *mut f32) = unsafe |c| c.uniform_to(name, at, i32::MAX, v, as_float);
    PFN_glGetUniformiv uniform_i(name: u32, at: i32, v: *mut i32) = unsafe |c| c.uniform_to(name, at, i32::MAX, v, as_int);
    PFN_glGetnUniformfvEXT uniform_n_f(name: u32, at: i32, most: i32, v: *mut f32) = unsafe |c| c.uniform_to(name, at, most, v, as_float);
    PFN_glGetnUniformivEXT uniform_n_i(name: u32, at: i32, most: i32, v: *mut i32) = unsafe |c| c.uniform_to(name, at, most, v, as_int);
    PFN_glGetUniformBlockIndex block_index(name: u32, text: *const c_char) -> u32 = unsafe |c| {
        let Some(p) = c.linked(name) else { return u32::MAX };
        let (p, text) = (lock(&p), string(text));
        p.blocks().iter().position(|b| b.name == text).map_or(u32::MAX, |i| i as u32)
    };
    PFN_glUniformBlockBinding block_binding(name: u32, block: u32, at: u32) = |c| {
        let Some(p) = c.linked(name) else { return };
        match lock(&p).bindings.get_mut(block as usize).filter(|_| (at as usize) < UNIFORM_BUFFERS) {
            Some(b) => *b = at,
            None => c.fail(GL_INVALID_VALUE),
        }
    };
    PFN_glGetActiveUniformBlockiv block_i(name: u32, block: u32, what: u32, v: *mut i32) = unsafe |c| {
        let Some(p) = c.linked(name) else { return };
        let p = lock(&p);
        let Some(b) = p.blocks().get(block as usize) else { return c.fail(GL_INVALID_VALUE) };
        match what {
            GL_UNIFORM_BLOCK_DATA_SIZE => tell(v, b.bytes),
            GL_UNIFORM_BLOCK_BINDING => tell(v, p.bindings[block as usize]),
            GL_UNIFORM_BLOCK_NAME_LENGTH => tell(v, b.name.len() as i64 + 1),
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glUniform1f uniform_1f(at: i32, x: f32) = |c| c.uniform(at, [1, 1], &[x]);
    PFN_glUniform2f uniform_2f(at: i32, x: f32, y: f32) = |c| c.uniform(at, [1, 2], &[x, y]);
    PFN_glUniform3f uniform_3f(at: i32, x: f32, y: f32, z: f32) = |c| c.uniform(at, [1, 3], &[x, y, z]);
    PFN_glUniform4f uniform_4f(at: i32, x: f32, y: f32, z: f32, w: f32) = |c| c.uniform(at, [1, 4], &[x, y, z, w]);
    PFN_glUniform1i uniform_1i(at: i32, x: i32) = |c| c.uniform(at, [1, 1], &[x]);
    PFN_glUniform2i uniform_2i(at: i32, x: i32, y: i32) = |c| c.uniform(at, [1, 2], &[x, y]);
    PFN_glUniform3i uniform_3i(at: i32, x: i32, y: i32, z: i32) = |c| c.uniform(at, [1, 3], &[x, y, z]);
    PFN_glUniform4i uniform_4i(at: i32, x: i32, y: i32, z: i32, w: i32) = |c| c.uniform(at, [1, 4], &[x, y, z, w]);
    PFN_glUniform1ui uniform_1u(at: i32, x: u32) = |c| c.uniform(at, [1, 1], &[x]);
    PFN_glUniform2ui uniform_2u(at: i32, x: u32, y: u32) = |c| c.uniform(at, [1, 2], &[x, y]);
    PFN_glUniform3ui uniform_3u(at: i32, x: u32, y: u32, z: u32) = |c| c.uniform(at, [1, 3], &[x, y, z]);
    PFN_glUniform4ui uniform_4u(at: i32, x: u32, y: u32, z: u32, w: u32) = |c| c.uniform(at, [1, 4], &[x, y, z, w]);
    PFN_glUniform1fv uniform_1fv(at: i32, n: i32, v: *const f32) = unsafe |c| c.uniform(at, [1, 1], list(v, n));
    PFN_glUniform2fv uniform_2fv(at: i32, n: i32, v: *const f32) = unsafe |c| c.uniform(at, [1, 2], list(v, i64::from(n) * 2));
    PFN_glUniform3fv uniform_3fv(at: i32, n: i32, v: *const f32) = unsafe |c| c.uniform(at, [1, 3], list(v, i64::from(n) * 3));
    PFN_glUniform4fv uniform_4fv(at: i32, n: i32, v: *const f32) = unsafe |c| c.uniform(at, [1, 4], list(v, i64::from(n) * 4));
    PFN_glUniform1iv uniform_1iv(at: i32, n: i32, v: *const i32) = unsafe |c| c.uniform(at, [1, 1], list(v, n));
    PFN_glUniform2iv uniform_2iv(at: i32, n: i32, v: *const i32) = unsafe |c| c.uniform(at, [1, 2], list(v, i64::from(n) * 2));
    PFN_glUniform3iv uniform_3iv(at: i32, n: i32, v: *const i32) = unsafe |c| c.uniform(at, [1, 3], list(v, i64::from(n) * 3));
    PFN_glUniform4iv uniform_4iv(at: i32, n: i32, v: *const i32) = unsafe |c| c.uniform(at, [1, 4], list(v, i64::from(n) * 4));
    PFN_glUniform1uiv uniform_1uv(at: i32, n: i32, v: *const u32) = unsafe |c| c.uniform(at, [1, 1], list(v, n));
    PFN_glUniform2uiv uniform_2uv(at: i32, n: i32, v: *const u32) = unsafe |c| c.uniform(at, [1, 2], list(v, i64::from(n) * 2));
    PFN_glUniform3uiv uniform_3uv(at: i32, n: i32, v: *const u32) = unsafe |c| c.uniform(at, [1, 3], list(v, i64::from(n) * 3));
    PFN_glUniform4uiv uniform_4uv(at: i32, n: i32, v: *const u32) = unsafe |c| c.uniform(at, [1, 4], list(v, i64::from(n) * 4));
    PFN_glUniformMatrix2fv matrix_2(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [2, 2]);
    PFN_glUniformMatrix3fv matrix_3(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [3, 3]);
    PFN_glUniformMatrix4fv matrix_4(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [4, 4]);
    PFN_glUniformMatrix2x3fv matrix_2x3(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [2, 3]);
    PFN_glUniformMatrix3x2fv matrix_3x2(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [3, 2]);
    PFN_glUniformMatrix2x4fv matrix_2x4(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [2, 4]);
    PFN_glUniformMatrix4x2fv matrix_4x2(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [4, 2]);
    PFN_glUniformMatrix3x4fv matrix_3x4(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [3, 4]);
    PFN_glUniformMatrix4x3fv matrix_4x3(at: i32, n: i32, t: u8, v: *const f32) = unsafe |c| c.matrix(at, n, t, v, [4, 3]);

    PFN_glGenTextures gen_textures(n: i32, names: *mut u32) = unsafe |c| reserve(&mut lock(&c.share).textures, n, names);
    PFN_glDeleteTextures delete_textures(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            let Some(gone) = lock(&c.share).textures.remove(name) else { continue };
            for b in c.units.iter_mut().flat_map(|u| &mut u.bound) {
                b.take_if(|b| Arc::ptr_eq(b, &gone));
            }
        }
    };
    PFN_glIsTexture is_texture(name: u32) -> u8 = |c| u8::from(lock(&c.share).textures.get(name).is_some());
    PFN_glActiveTexture active_texture(unit: u32) = |c| match unit.wrapping_sub(GL_TEXTURE0) as usize {
        u if u < UNITS => c.active = u,
        _ => c.fail(GL_INVALID_ENUM),
    };
    PFN_glBindTexture bind_texture(target: u32, name: u32) = |c| {
        let Some(s) = slot(target) else { return c.fail(GL_INVALID_ENUM) };
        let t = (name != 0).then(|| lock(&c.share).textures.make(name, || Texture::new(name, target)));
        if t.as_ref().is_some_and(|t| lock(t).target != target) {
            return c.fail(GL_INVALID_OPERATION);
        }
        c.units[c.active].bound[s] = t;
    };
    PFN_glTexImage2D tex_image_2d(target: u32, level: i32, internal: i32, w: i32, h: i32, _border: i32, format: u32, ty: u32, from: *const c_void) = unsafe |c| {
        c.tex_image(target, level, internal as u32, [w, h, 1], [format, ty], from)
    };
    PFN_glTexImage3D tex_image_3d(target: u32, level: i32, internal: i32, w: i32, h: i32, d: i32, _border: i32, format: u32, ty: u32, from: *const c_void) = unsafe |c| {
        c.tex_image(target, level, internal as u32, [w, h, d], [format, ty], from)
    };
    PFN_glTexSubImage2D tex_sub_2d(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, from: *const c_void) = unsafe |c| {
        c.tex_sub_image(target, level, [x, y, 0], [w, h, 1], [format, ty], from)
    };
    PFN_glTexSubImage3D tex_sub_3d(target: u32, level: i32, x: i32, y: i32, z: i32, w: i32, h: i32, d: i32, format: u32, ty: u32, from: *const c_void) = unsafe |c| {
        c.tex_sub_image(target, level, [x, y, z], [w, h, d], [format, ty], from)
    };
    PFN_glTexStorage2D tex_storage_2d(target: u32, levels: i32, internal: u32, w: i32, h: i32) = |c| {
        let d = if target == GL_TEXTURE_CUBE_MAP { 6 } else { 1 };
        c.storage(target, levels, internal, [w, h, d]);
    };
    PFN_glTexStorage3D tex_storage_3d(target: u32, levels: i32, internal: u32, w: i32, h: i32, d: i32) = |c| {
        c.storage(target, levels, internal, [w, h, d])
    };
    PFN_glCopyTexSubImage2D copy_tex_sub(target: u32, level: i32, dx: i32, dy: i32, x: i32, y: i32, w: i32, h: i32) = |c| {
        c.copy_tex(target, level, [dx, dy, 0], [x, y, w, h])
    };
    PFN_glCopyTexImage2D copy_tex_image(target: u32, level: i32, internal: u32, x: i32, y: i32, w: i32, h: i32, _border: i32) = |c| {
        let unsized_as = match internal {
            GL_RGB => GL_RGB8,
            GL_RGBA => GL_RGBA8,
            GL_ALPHA => GL_ALPHA8_EXT,
            GL_LUMINANCE => GL_LUMINANCE8_EXT,
            GL_LUMINANCE_ALPHA => GL_LUMINANCE8_ALPHA8_EXT,
            i => i,
        };
        if lock(&c.read_from).read_target().is_none() {
            return c.fail(GL_INVALID_FRAMEBUFFER_OPERATION);
        }
        let fmt = asked(unsized_as, GL_NONE, GL_NONE);
        if c.shape(target, level, fmt, [w, h, 1]).is_some() {
            c.copy_tex(target, level, [0; 3], [x, y, w, h]);
        }
    };
    PFN_glGenerateMipmap generate_mipmap(target: u32) = |c| {
        let Some(t) = c.texture(target) else { return };
        let mut t = lock(&t);
        let Some(mut store) = t.store.clone() else { return c.fail(GL_INVALID_OPERATION) };
        if store.fmt.is_integer() || store.fmt.is_depth() {
            return c.fail(GL_INVALID_OPERATION);
        }
        let base = t.levels[0].min(store.levels - 1);
        if store.levels == 1 && !t.immutable {
            let levels = whole_chain(t.target, store.size);
            let made = Store::new(&c.gpu, store.fmt, t.target, store.size, levels);
            let Some(made) = made else { return c.fail(GL_OUT_OF_MEMORY) };
            Store::copy_level(&mut c.rec, &store, &made, 0);
            t.store = Some(Arc::clone(&made));
            store = made;
        }
        store.mipmaps(&mut c.rec, base);
        t.defined = u32::MAX;
    };
    PFN_glTexParameteri tex_parameter_i(target: u32, name: u32, v: i32) = |c| c.set_texture(target, name, v, v as f32);
    PFN_glTexParameterf tex_parameter_f(target: u32, name: u32, v: f32) = |c| c.set_texture(target, name, v as i32, v);
    PFN_glTexParameteriv tex_parameter_iv(target: u32, name: u32, v: *const i32) = unsafe |c| c.set_texture(target, name, *v, *v as f32);
    PFN_glTexParameterfv tex_parameter_fv(target: u32, name: u32, v: *const f32) = unsafe |c| c.set_texture(target, name, *v as i32, *v);
    PFN_glGetTexParameteriv get_tex_parameter(target: u32, name: u32, v: *mut i32) = unsafe |c| {
        let Some(t) = c.texture(target) else { return };
        let t = lock(&t);
        let s = &t.sampling;
        match name {
            GL_TEXTURE_MIN_FILTER => tell(v, s.min),
            GL_TEXTURE_MAG_FILTER => tell(v, s.mag),
            GL_TEXTURE_WRAP_S => tell(v, s.wrap[0]),
            GL_TEXTURE_WRAP_T => tell(v, s.wrap[1]),
            GL_TEXTURE_WRAP_R => tell(v, s.wrap[2]),
            GL_TEXTURE_BASE_LEVEL => tell(v, t.levels[0]),
            GL_TEXTURE_MAX_LEVEL => tell(v, t.levels[1]),
            GL_TEXTURE_IMMUTABLE_FORMAT => tell(v, i32::from(t.immutable)),
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glGenSamplers gen_samplers(n: i32, names: *mut u32) = unsafe |c| {
        for name in room(names, n) {
            let mut share = lock(&c.share);
            *name = share.samplers.reserve();
            share.samplers.make(*name, || Sampling::new(GL_TEXTURE_2D));
        }
    };
    PFN_glDeleteSamplers delete_samplers(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            let Some(gone) = lock(&c.share).samplers.remove(name) else { continue };
            for u in &mut c.units {
                u.sampler.take_if(|s| Arc::ptr_eq(&s.1, &gone));
            }
        }
    };
    PFN_glIsSampler is_sampler(name: u32) -> u8 = |c| u8::from(lock(&c.share).samplers.get(name).is_some());
    PFN_glBindSampler bind_sampler(unit: u32, name: u32) = |c| {
        let s = lock(&c.share).samplers.get(name);
        match c.units.get_mut(unit as usize) {
            Some(u) => u.sampler = s.map(|s| (name, s)),
            None => c.fail(GL_INVALID_VALUE),
        }
    };
    PFN_glSamplerParameteri sampler_parameter_i(name: u32, what: u32, v: i32) = |c| c.set_sampler(name, what, v, v as f32);
    PFN_glSamplerParameterf sampler_parameter_f(name: u32, what: u32, v: f32) = |c| c.set_sampler(name, what, v as i32, v);
    PFN_glEGLImageTargetTexture2DOES image_texture(target: u32, image: *mut c_void) = |c| {
        let Some(t) = c.texture(target) else { return };
        let Some(store) = crate::egl::image(image) else { return c.fail(GL_INVALID_VALUE) };
        let fits = store.chroma.is_none() || target == GL_TEXTURE_EXTERNAL_OES;
        if !fits || !same_memory(&store.mem.gpu, &c.gpu) {
            return c.fail(GL_INVALID_OPERATION);
        }
        let mut t = lock(&t);
        (t.store, t.defined) = (Some(store), u32::MAX);
    };

    PFN_glGenRenderbuffers gen_renderbuffers(n: i32, names: *mut u32) = unsafe |c| reserve(&mut lock(&c.share).renderbuffers, n, names);
    PFN_glDeleteRenderbuffers delete_renderbuffers(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            let Some(gone) = lock(&c.share).renderbuffers.remove(name) else { continue };
            c.renderbuffer.take_if(|r| Arc::ptr_eq(r, &gone));
        }
    };
    PFN_glIsRenderbuffer is_renderbuffer(name: u32) -> u8 = |c| u8::from(lock(&c.share).renderbuffers.get(name).is_some());
    PFN_glBindRenderbuffer bind_renderbuffer(_target: u32, name: u32) = |c| {
        let made = (name != 0).then(|| {
            lock(&c.share).renderbuffers.make(name, || Renderbuffer { name, store: None })
        });
        c.renderbuffer = made;
    };
    PFN_glRenderbufferStorage renderbuffer_storage(_target: u32, internal: u32, w: i32, h: i32) = |c| c.renderbuffer(internal, w, h);
    PFN_glRenderbufferStorageMultisample renderbuffer_samples(_target: u32, samples: i32, internal: u32, w: i32, h: i32) = |c| {
        if samples > 1 {
            crate::report("a renderbuffer of more than one sample is not built");
            return c.fail(GL_INVALID_OPERATION);
        }
        c.renderbuffer(internal, w, h)
    };
    PFN_glGetRenderbufferParameteriv renderbuffer_parameter(_target: u32, name: u32, v: *mut i32) = unsafe |c| {
        let Some(r) = c.renderbuffer.clone() else { return c.fail(GL_INVALID_OPERATION) };
        let r = lock(&r);
        let size = r.store.as_ref().map_or([0; 3], |s| s.size);
        match name {
            GL_RENDERBUFFER_WIDTH => tell(v, size[0]),
            GL_RENDERBUFFER_HEIGHT => tell(v, size[1]),
            GL_RENDERBUFFER_INTERNAL_FORMAT => tell(v, r.store.as_ref().map_or(GL_RGBA4, |s| s.fmt.gl)),
            GL_RENDERBUFFER_SAMPLES => tell(v, 0),
            _ => tell(v, if r.store.is_some() { 8 } else { 0 }),
        }
    };
    PFN_glGenFramebuffers gen_framebuffers(n: i32, names: *mut u32) = unsafe |c| reserve(&mut c.framebuffers, n, names);
    PFN_glDeleteFramebuffers delete_framebuffers(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            let Some(gone) = c.framebuffers.remove(name) else { continue };
            for (bound, window) in [&mut c.draw_to, &mut c.read_from].into_iter().zip(&c.windows) {
                if Arc::ptr_eq(bound, &gone) {
                    *bound = Arc::clone(window);
                }
            }
        }
    };
    PFN_glIsFramebuffer is_framebuffer(name: u32) -> u8 = |c| u8::from(c.framebuffers.get(name).is_some());
    PFN_glBindFramebuffer bind_framebuffer(target: u32, name: u32) = |c| {
        let [fb, read] = match name {
            0 => c.windows.clone(),
            _ => {
                let fb = c.framebuffers.make(name, || Framebuffer::new(name));
                [Arc::clone(&fb), fb]
            }
        };
        match target {
            GL_FRAMEBUFFER => (c.draw_to, c.read_from) = (fb, read),
            GL_DRAW_FRAMEBUFFER => c.draw_to = fb,
            GL_READ_FRAMEBUFFER => c.read_from = read,
            _ => c.fail(GL_INVALID_ENUM),
        }
    };
    PFN_glCheckFramebufferStatus framebuffer_status(target: u32) -> u32 = |c| {
        c.framebuffer(target).map_or(0, |fb| lock(&fb).status())
    };
    PFN_glFramebufferTexture2D framebuffer_texture(target: u32, at: u32, of: u32, name: u32, level: i32) = |c| {
        let t = lock(&c.share).textures.get(name);
        c.attach(target, at, name, t.map(|t| Attached::Texture(t, level as u32, face(of).1)));
    };
    PFN_glFramebufferTextureLayer framebuffer_layer(target: u32, at: u32, name: u32, level: i32, layer: i32) = |c| {
        let t = lock(&c.share).textures.get(name);
        c.attach(target, at, name, t.map(|t| Attached::Texture(t, level as u32, layer as u32)));
    };
    PFN_glFramebufferRenderbuffer framebuffer_renderbuffer(target: u32, at: u32, _of: u32, name: u32) = |c| {
        let r = lock(&c.share).renderbuffers.get(name);
        c.attach(target, at, name, r.map(Attached::Renderbuffer));
    };
    PFN_glGetFramebufferAttachmentParameteriv attachment_parameter(target: u32, at: u32, name: u32, v: *mut i32) = unsafe |c| {
        let Some(fb) = c.framebuffer(target) else { return };
        let fb = lock(&fb);
        let a = match at {
            GL_DEPTH_ATTACHMENT | GL_DEPTH => fb.depth.as_ref(),
            GL_STENCIL_ATTACHMENT | GL_STENCIL | GL_DEPTH_STENCIL_ATTACHMENT => fb.stencil.as_ref(),
            GL_BACK => fb.colors[0].as_ref(),
            _ => fb.colors.get(at.wrapping_sub(GL_COLOR_ATTACHMENT0) as usize).and_then(Option::as_ref),
        };
        match (name, a) {
            (GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE, a) => tell(v, match a {
                None => GL_NONE,
                Some(Attached::Texture(..)) => GL_TEXTURE,
                Some(Attached::Renderbuffer(_)) => GL_RENDERBUFFER,
                Some(Attached::Surface(_)) => GL_FRAMEBUFFER_DEFAULT,
            }),
            (GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME, a) => tell(v, a.map_or(0, Attached::name)),
            (_, None) => c.fail(GL_INVALID_ENUM),
            (GL_FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING, Some(a)) => {
                let srgb = a.subresource().is_some_and(|a| matches!(a.store.fmt.gl, GL_SRGB8 | GL_SRGB8_ALPHA8));
                tell(v, if srgb { GL_SRGB } else { GL_LINEAR });
            }
            (GL_FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE, Some(_)) => tell(v, GL_UNSIGNED_NORMALIZED),
            (GL_FRAMEBUFFER_ATTACHMENT_TEXTURE_LEVEL, Some(Attached::Texture(_, l, _))) => tell(v, *l),
            (GL_FRAMEBUFFER_ATTACHMENT_TEXTURE_LAYER, Some(Attached::Texture(_, _, l))) => tell(v, *l),
            (GL_FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE, Some(_)) if at != GL_DEPTH && at != GL_DEPTH_ATTACHMENT => tell(v, 0),
            (GL_FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE, Some(_)) => tell(v, 24),
            _ => tell(v, 8),
        }
    };
    PFN_glDrawBuffers draw_buffers(n: i32, v: *const u32) = unsafe |c| {
        if !(0..=TARGETS as i32).contains(&n) {
            return c.fail(GL_INVALID_VALUE);
        }
        let fb = Arc::clone(&c.draw_to);
        let mut fb = lock(&fb);
        let names = list(v, n);
        let own = |(i, &name): (usize, &u32)| [GL_NONE, fb.buffer_name(Some(i))].contains(&name);
        if !names.iter().enumerate().all(own) || fb.name == 0 && n != 1 {
            return c.fail(GL_INVALID_OPERATION);
        }
        fb.draws = core::array::from_fn(|i| names.get(i).is_some_and(|&name| name != GL_NONE));
    };
    PFN_glReadBuffer read_buffer(name: u32) = |c| {
        let fb = Arc::clone(&c.read_from);
        let mut fb = lock(&fb);
        let of = (0..TARGETS).find(|&i| fb.buffer_name(Some(i)) == name);
        if of.is_none() && name != GL_NONE {
            return c.fail(GL_INVALID_OPERATION);
        }
        fb.reads = of;
    };
    PFN_glBlitFramebuffer blit_framebuffer(sx: i32, sy: i32, sz: i32, sw: i32, dx: i32, dy: i32, dz: i32, dw: i32, mask: u32, filter: u32) = |c| {
        c.blit([sx, sy, sz, sw], [dx, dy, dz, dw], mask, filter)
    };
    PFN_glInvalidateFramebuffer invalidate(_target: u32, _n: i32, _of: *const u32) = |_c| ();
    PFN_glInvalidateSubFramebuffer invalidate_sub(_target: u32, _n: i32, _of: *const u32, _x: i32, _y: i32, _w: i32, _h: i32) = |_c| ();

    PFN_glBindTransformFeedback bind_feedback(_target: u32, name: u32) = |c| {
        if name != 0 {
            crate::report("transform feedback is not built");
            c.fail(GL_INVALID_OPERATION);
        }
    };
    PFN_glGenQueries gen_queries(n: i32, names: *mut u32) = unsafe |c| {
        c.rec.keep_clock();
        reserve(&mut c.queries, n, names)
    };
    PFN_glDeleteQueries delete_queries(n: i32, names: *const u32) = unsafe |c| {
        for &name in list(names, n) {
            let Some(gone) = c.queries.remove(name) else { continue };
            c.timer.take_if(|q| Arc::ptr_eq(q, &gone));
        }
    };
    PFN_glIsQuery is_query(name: u32) -> u8 = |c| u8::from(c.queries.get(name).is_some());
    PFN_glBeginQuery begin_query(target: u32, name: u32) = |c| {
        if target != GL_TIME_ELAPSED_EXT {
            crate::report("a query of samples or primitives is not built");
            return c.fail(GL_INVALID_ENUM);
        }
        if name == 0 || c.timer.is_some() {
            return c.fail(GL_INVALID_OPERATION);
        }
        let q = c.queries.make(name, || Query::new(name));
        c.begin_query(&mut lock(&q), target);
        c.timer = Some(q);
    };
    PFN_glEndQuery end_query(target: u32) = |c| match c.timer.take().filter(|_| target == GL_TIME_ELAPSED_EXT) {
        Some(q) => c.end_query(&mut lock(&q)),
        None => c.fail(GL_INVALID_OPERATION),
    };
    PFN_glQueryCounterEXT query_counter(name: u32, target: u32) = |c| {
        if target != GL_TIMESTAMP_EXT {
            return c.fail(GL_INVALID_ENUM);
        }
        let q = c.queries.make(name, || Query::new(name));
        let mut q = lock(&q);
        c.begin_query(&mut q, target);
        c.end_query(&mut q);
    };
    PFN_glGetQueryiv query_i(target: u32, what: u32, v: *mut i32) = unsafe |c| match what {
        GL_QUERY_COUNTER_BITS_EXT => tell(v, if matches!(target, GL_TIMESTAMP_EXT | GL_TIME_ELAPSED_EXT) { 64 } else { 0 }),
        GL_CURRENT_QUERY => {
            let now = c.timer.clone().filter(|_| target == GL_TIME_ELAPSED_EXT);
            tell(v, now.map_or(0, |q| lock(&q).name))
        }
        _ => c.fail(GL_INVALID_ENUM),
    };
    PFN_glGetQueryObjectuiv query_u(name: u32, what: u32, v: *mut u32) = unsafe lost |c| c.query_to(name, what, v, u32::MAX);
    PFN_glGetQueryObjectivEXT query_iv(name: u32, what: u32, v: *mut i32) = unsafe lost |c| c.query_to(name, what, v, i32::MAX);
    PFN_glGetQueryObjecti64vEXT query_i64(name: u32, what: u32, v: *mut i64) = unsafe lost |c| c.query_to(name, what, v, i64::MAX);
    PFN_glGetQueryObjectui64vEXT query_u64(name: u32, what: u32, v: *mut u64) = unsafe lost |c| c.query_to(name, what, v, u64::MAX);

    PFN_glFenceSync fence_sync(_condition: u32, _flags: u32) -> *mut c_void = |c| {
        let Some(fence) = c.fence() else {
            c.fail(GL_OUT_OF_MEMORY);
            return core::ptr::null_mut();
        };
        let name = lock(&c.share).syncs.add(Arc::new(fence));
        core::ptr::without_provenance_mut(name as usize)
    };
    PFN_glIsSync is_sync(s: *mut c_void) -> u8 = |c| u8::from(c.sync(s).is_some());
    PFN_glDeleteSync delete_sync(s: *mut c_void) = lost |c| {
        let name = u32::try_from(s.addr()).unwrap_or(0);
        let there = lock(&c.share).syncs.remove(name).is_some();
        if !there && !s.is_null() {
            c.fail(GL_INVALID_VALUE);
        }
    };
    PFN_glClientWaitSync client_wait(s: *mut c_void, _flags: u32, ns: u64) -> u32 = lost |c| {
        let Some(s) = c.sync(s) else {
            c.fail(GL_INVALID_VALUE);
            return GL_WAIT_FAILED;
        };
        match () {
            () if s.passed() => GL_ALREADY_SIGNALED,
            () if ns > 0 && s.wait(ns) => GL_CONDITION_SATISFIED,
            () => GL_TIMEOUT_EXPIRED,
        }
    };
    PFN_glWaitSync wait_sync(_s: *mut c_void, _flags: u32, _ns: u64) = |_c| ();
    PFN_glGetSynciv sync_i(s: *mut c_void, name: u32, _most: i32, length: *mut i32, v: *mut i32) = unsafe lost |c| {
        let Some(s) = c.sync(s) else { return c.fail(GL_INVALID_VALUE) };
        tell(v, match name {
            GL_OBJECT_TYPE => GL_SYNC_FENCE,
            GL_SYNC_STATUS if s.passed() => GL_SIGNALED,
            GL_SYNC_STATUS => GL_UNSIGNALED,
            GL_SYNC_CONDITION => GL_SYNC_GPU_COMMANDS_COMPLETE,
            _ => 0,
        });
        if !length.is_null() {
            tell(length, 1);
        }
    };
}
