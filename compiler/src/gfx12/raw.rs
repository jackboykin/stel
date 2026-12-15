use alloc::format;
use alloc::vec::Vec;

use super::decode;
use super::encode::{Asm, MAX_SGPRS, MAX_VGPRS};
use super::rsrc::{ComputeRsrcConfig, compute_pgm_rsrc, compute_resource_limits};
use crate::WaveSize;
use crate::record::{
    CompileError, ComputeShader, ComputeUserData, MAX_COMPUTE_USER_SGPRS, PushLoc,
};

/// "stel"
pub const MAGIC: u32 = 0x6c65_7473;

const HEADER: usize = 7;
const PUSH_SGPR: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub num_vgprs: u32,
    pub workgroup: [u32; 3],
    pub push_dwords: u32,
}

pub fn module(asm: Asm, shape: Shape) -> Result<Vec<u32>, CompileError> {
    let (code, exec_size) = asm.finish().map_err(|e| CompileError::new(e.0))?;
    let [x, y, z] = shape.workgroup;
    let exec_words = (exec_size / 4) as u32;
    let mut words = alloc::vec![
        MAGIC,
        shape.num_vgprs,
        x,
        y,
        z,
        shape.push_dwords,
        exec_words
    ];
    words.extend(code);
    Ok(words)
}

pub fn shape(words: &[u32]) -> Option<Shape> {
    let &[MAGIC, num_vgprs, x, y, z, push_dwords, _] = words.get(..HEADER)? else {
        return None;
    };
    Some(Shape {
        num_vgprs,
        workgroup: [x, y, z],
        push_dwords,
    })
}

pub fn compute(words: &[u32]) -> Option<Result<ComputeShader, CompileError>> {
    let shape = shape(words)?;
    let (exec_words, code) = (words[HEADER - 1] as usize, &words[HEADER..]);
    Some(record(shape, exec_words, code))
}

fn record(shape: Shape, exec_words: usize, code: &[u32]) -> Result<ComputeShader, CompileError> {
    let exec = code
        .get(..exec_words)
        .ok_or_else(|| CompileError::new("machine code shorter than it says"))?;
    for inst in decode::insts(exec) {
        inst.map_err(|e| CompileError::new(format!("machine code: {e}")))?;
    }
    let user_sgprs = u32::from(PUSH_SGPR).saturating_add(shape.push_dwords);
    if shape.num_vgprs > u32::from(MAX_VGPRS) || user_sgprs > u32::from(MAX_COMPUTE_USER_SGPRS) {
        return Err(CompileError::new(
            "machine code wants registers past the wave's",
        ));
    }
    let exec_size = exec_words * 4;
    Ok(ComputeShader {
        wave: WaveSize::W32,
        code: code.to_vec(),
        exec_size,
        rsrc: compute_pgm_rsrc(&ComputeRsrcConfig {
            wave: WaveSize::W32,
            num_vgprs: shape.num_vgprs,
            user_sgprs,
            uses_tgid: [true, false, false],
            uses_tidig: [false; 3],
            lds_bytes: 0,
            scratch: false,
            exec_size_bytes: exec_size,
        }),
        resource_limits: compute_resource_limits(shape.workgroup, WaveSize::W32),
        workgroup: shape.workgroup,
        user_data: ComputeUserData {
            sets: [Some(0), None, None, None],
            push: match shape.push_dwords {
                0 => PushLoc::None,
                n => PushLoc::Inline {
                    sgpr: PUSH_SGPR,
                    dwords: n as u8,
                },
            },
            grid_size: None,
            count: user_sgprs as u8,
        },
        lds_bytes: 0,
        scratch_bytes_per_wave: 0,
        num_sgprs: u32::from(MAX_SGPRS),
        num_vgprs: shape.num_vgprs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx12::encode::{Sdst, Src};
    use crate::gfx12::isa_defs as d;

    const SHAPE: Shape = Shape {
        num_vgprs: 8,
        workgroup: [32, 1, 1],
        push_dwords: 1,
    };

    #[test]
    fn a_module_of_machine_code_is_the_shader_it_holds() {
        let mut a = Asm::new();
        a.sop1(d::OP_S_MOV_B32, Sdst::Sgpr(8), Src::Sgpr(2));
        a.sopp(d::OP_S_ENDPGM, 0);
        let words = module(a, SHAPE).unwrap();
        assert_eq!(shape(&words), Some(SHAPE));
        let sh = compute(&words).unwrap().unwrap();
        assert_eq!(sh.exec_size, 8);
        assert_eq!(&sh.code[..2], &words[HEADER..HEADER + 2]);
        assert_eq!(sh.user_data.push, PushLoc::Inline { sgpr: 2, dwords: 1 });
        assert_eq!(sh.user_data.count, 3);
    }

    #[test]
    fn spirv_is_not_machine_code_and_garbage_is_refused() {
        assert!(compute(&[0x0723_0203, 0, 0, 0, 0, 0, 0, 0]).is_none());
        let garbage = [MAGIC, 8, 32, 1, 1, 0, 1, u32::MAX];
        assert!(compute(&garbage).unwrap().is_err());
        let short = [MAGIC, 8, 32, 1, 1, 0, 9, 0];
        assert!(compute(&short).unwrap().is_err());
        let wrapped = [MAGIC, 8, 32, 1, 1, u32::MAX, 0];
        assert!(compute(&wrapped).unwrap().is_err());
    }
}
