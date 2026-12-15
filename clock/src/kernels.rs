//! Register convention: `s[4:7]` buffer descriptor, `s8` turns left, `s9`
//! segment, `s10` cycle stamp, `s11` record offset, `v8..=v9` store addr/data,
//! `v1..=v7` and `s16..=s23` ALU scratch, `v10..` load targets.

use stel_compiler::WaveSize;
use stel_compiler::gfx12::encode::{
    Asm, Cpol, SALU_CYCLE_1, Sdst, Src, TRANS32_DEP_1, VALU_DEP_1, VBuffer, Vop3Mods,
    WAIT_ALU_SA_SDST_0,
};
use stel_compiler::gfx12::isa_defs as d;
use stel_compiler::gfx12::raw::{self, Shape};

use crate::{COPIES, RECORD_BYTES, SCRATCH_BYTES, SEGMENTS};

/// `HW_REG_SHADER_CYCLES_LO`, all 32 bits.
const CYCLES: u16 = 29 | 31 << 11;

const LOADED: u32 = 10;

type Emit = Box<dyn Fn(&mut Asm)>;

pub(crate) struct Kernel {
    pub name: String,
    pub float: bool,
    pub turn: Emit,
    pub slots: usize,
    pub planned: bool,
    pub early: bool,
}

fn s(n: u8) -> Sdst {
    Sdst::Sgpr(n)
}

fn imm(v: u32) -> Src {
    Src::imm_u32(v)
}

fn stamp(a: &mut Asm) {
    a.sopk(d::OP_S_GETREG_B32, s(10), CYCLES);
    a.sopp(d::OP_S_WAIT_ALU, WAIT_ALU_SA_SDST_0);
    a.vop1(d::OP_V_MOV_B32, 9, Src::Sgpr(10));
    a.vop1(d::OP_V_MOV_B32, 8, Src::Sgpr(11));
    a.vbuffer(VBuffer {
        op: d::OP_BUFFER_STORE_B32,
        vdata: 9,
        vaddr: 8,
        srsrc: 4,
        soffset: Sdst::Null,
        offset: 0,
        offen: true,
        idxen: false,
        cpol: Cpol::DEFAULT,
    });
    a.sop2(d::OP_S_ADD_CO_U32, s(11), Src::Sgpr(11), imm(4));
}

pub(crate) fn module(k: &Kernel) -> Result<Vec<u32>, String> {
    let mut a = Asm::new();
    a.smem_load(d::OP_S_LOAD_B128, 4, 0, 0, Sdst::Null, Cpol::DEFAULT);
    a.sopp(d::OP_S_WAIT_KMCNT, 0);
    let start = if k.float {
        Src::Lit(1f32.to_bits())
    } else {
        imm(3)
    };
    for v in 1..=7 {
        a.vop1(d::OP_V_MOV_B32, v, start);
    }
    for n in 16..=23 {
        a.sop1(d::OP_S_MOV_B32, s(n), imm(3));
    }
    a.sop2(
        d::OP_S_LSHL_B32,
        s(11),
        Src::Ttmp(9),
        imm(RECORD_BYTES.ilog2()),
    );
    a.sop2(
        d::OP_S_ADD_CO_U32,
        s(11),
        Src::Sgpr(11),
        imm(SCRATCH_BYTES as u32),
    );
    a.sop1(d::OP_S_MOV_B32, s(9), imm(0));
    stamp(&mut a);
    let (segment, turn) = (a.new_label(), a.new_label());
    a.bind(segment);
    a.sop2(d::OP_S_LSHL_B32, s(8), Src::Sgpr(2), Src::Sgpr(9));
    // `s_sub_co_u32` sets SCC on borrow (0 -> u32::MAX), so N-1 runs N turns and clears SCC.
    a.sop2(d::OP_S_SUB_CO_U32, s(8), Src::Sgpr(8), imm(1));
    a.bind(turn);
    let count = |a: &mut Asm| a.sop2(d::OP_S_SUB_CO_U32, s(8), Src::Sgpr(8), imm(1));
    if k.early {
        count(&mut a);
        (k.turn)(&mut a);
    } else {
        (k.turn)(&mut a);
        count(&mut a);
    }
    a.sopp_branch(d::OP_S_CBRANCH_SCC0, turn);
    stamp(&mut a);
    a.sop2(d::OP_S_ADD_CO_U32, s(9), Src::Sgpr(9), imm(1));
    a.sopc(d::OP_S_CMP_LT_U32, Src::Sgpr(9), imm(SEGMENTS as u32));
    a.sopp_branch(d::OP_S_CBRANCH_SCC1, segment);
    a.sopp(d::OP_S_ENDPGM, 0);
    if k.planned {
        a.delay_alu(WaveSize::W32)
            .map_err(|e| format!("{}: {e}", k.name))?;
    }
    let shape = Shape {
        num_vgprs: LOADED + COPIES as u32,
        workgroup: [32, 1, 1],
        push_dwords: 1,
    };
    raw::module(a, shape).map_err(|e| format!("{}: {e}", k.name))
}

#[derive(Clone, Copy)]
enum Form {
    Vop1(u32),
    Vop2(u32),
    Vop3Two(u32),
    Vop3(u32),
    Sop2(u32),
}

impl Form {
    fn emit(self, a: &mut Asm, dst: u8, x: u8, y: u8) {
        let m = Vop3Mods::default();
        let (vx, vy) = (Src::Vgpr(x), Src::Vgpr(y));
        match self {
            Form::Vop1(op) => a.vop1(op, dst, vx),
            Form::Vop2(op) => a.vop2(op, dst, vx, y),
            Form::Vop3Two(op) => a.vop3(op, dst, vx, vy, imm(0), m),
            Form::Vop3(op) => a.vop3(op, dst, vx, vy, vy, m),
            Form::Sop2(op) => a.sop2(op, s(dst), Src::Sgpr(x), Src::Sgpr(y)),
        }
    }
}

struct Kind {
    name: &'static str,
    float: bool,
    form: Form,
    dep: u16,
}

const KINDS: [Kind; 15] = {
    const fn kind(name: &'static str, float: bool, form: Form, dep: u16) -> Kind {
        Kind {
            name,
            float,
            form,
            dep,
        }
    }
    [
        kind(
            "v_add_nc_u32",
            false,
            Form::Vop2(d::OP_V_ADD_NC_U32),
            VALU_DEP_1,
        ),
        kind("v_xor_b32", false, Form::Vop2(d::OP_V_XOR_B32), VALU_DEP_1),
        kind(
            "v_mul_u32_u24",
            false,
            Form::Vop2(d::OP_V_MUL_U32_U24),
            VALU_DEP_1,
        ),
        kind(
            "v_mul_lo_u32",
            false,
            Form::Vop3Two(d::OP_V_MUL_LO_U32),
            VALU_DEP_1,
        ),
        kind(
            "v_mul_hi_u32",
            false,
            Form::Vop3Two(d::OP_V_MUL_HI_U32),
            VALU_DEP_1,
        ),
        kind(
            "v_add3_u32",
            false,
            Form::Vop3(d::OP_V_ADD3_U32),
            VALU_DEP_1,
        ),
        kind(
            "v_lshl_add_u32",
            false,
            Form::Vop3(d::OP_V_LSHL_ADD_U32),
            VALU_DEP_1,
        ),
        kind(
            "v_mad_u32_u24",
            false,
            Form::Vop3(d::OP_V_MAD_U32_U24),
            VALU_DEP_1,
        ),
        kind("v_add_f32", true, Form::Vop2(d::OP_V_ADD_F32), VALU_DEP_1),
        kind("v_mul_f32", true, Form::Vop2(d::OP_V_MUL_F32), VALU_DEP_1),
        kind("v_fma_f32", true, Form::Vop3(d::OP_V_FMA_F32), VALU_DEP_1),
        kind(
            "v_rcp_f32",
            true,
            Form::Vop1(d::OP_V_RCP_F32),
            TRANS32_DEP_1,
        ),
        kind(
            "v_sqrt_f32",
            true,
            Form::Vop1(d::OP_V_SQRT_F32),
            TRANS32_DEP_1,
        ),
        kind(
            "s_add_co_u32",
            false,
            Form::Sop2(d::OP_S_ADD_CO_U32),
            SALU_CYCLE_1,
        ),
        kind(
            "s_mul_i32",
            false,
            Form::Sop2(d::OP_S_MUL_I32),
            SALU_CYCLE_1,
        ),
    ]
};

impl Kind {
    fn reg(&self) -> u8 {
        if self.dep == SALU_CYCLE_1 { 16 } else { 1 }
    }

    fn hints(&self, chains: u8) -> Vec<u16> {
        let back = u16::from(chains) - 1;
        match self.dep {
            SALU_CYCLE_1 if chains == 1 => vec![0, 1, 2],
            VALU_DEP_1 if chains <= 4 => vec![back],
            TRANS32_DEP_1 if chains <= 3 => vec![back],
            _ => Vec::new(),
        }
    }

    fn woven(&self, chains: u8, hint: Option<u16>) -> Emit {
        let (form, reg) = (self.form, self.reg());
        Box::new(move |a| {
            for i in 0..COPIES {
                let r = reg + (i % usize::from(chains)) as u8;
                if let Some(imm) = hint {
                    a.sopp(d::OP_S_DELAY_ALU, imm);
                }
                form.emit(a, r, r, reg + 6);
            }
        })
    }
}

fn word(a: &mut Asm, op: u32, v: u8) {
    a.vbuffer(VBuffer {
        op,
        vdata: v,
        vaddr: 0,
        srsrc: 4,
        soffset: Sdst::Null,
        offset: 0,
        offen: false,
        idxen: false,
        cpol: Cpol::DEFAULT,
    });
}

fn loads(flight: usize, scalar: bool, used: bool) -> Emit {
    Box::new(move |a| {
        for i in 0..COPIES {
            let n = (i % flight) as u8;
            if scalar {
                let to = 24 + n;
                a.smem_load(d::OP_S_LOAD_B32, to, 0, 0, Sdst::Null, Cpol::DEFAULT);
            } else {
                word(a, d::OP_BUFFER_LOAD_B32, LOADED as u8 + n);
            }
            if (i + 1) % flight != 0 {
                continue;
            }
            let wait = if scalar {
                d::OP_S_WAIT_KMCNT
            } else {
                d::OP_S_WAIT_LOADCNT
            };
            a.sopp(wait, 0);
            if used {
                a.vop2(d::OP_V_ADD_NC_U32, 1, Src::Vgpr(LOADED as u8), 1);
            }
        }
    })
}

fn next(a: &mut Asm, branch: u32) {
    let after = a.new_label();
    a.sopp_branch(branch, after);
    a.bind(after);
}

pub(crate) fn all() -> Vec<Kernel> {
    let kernel = |name: String, float, turn, planned| Kernel {
        name,
        float,
        turn,
        slots: COPIES,
        planned,
        early: false,
    };
    let each = |one: fn(&mut Asm)| -> Emit { Box::new(move |a| (0..COPIES).for_each(|_| one(a))) };
    let mut out = vec![
        Kernel {
            slots: 1,
            ..kernel("empty".into(), false, Box::new(|_| {}), false)
        },
        kernel(
            "s_nop".into(),
            false,
            each(|a| a.sopp(d::OP_S_NOP, 0)),
            false,
        ),
        kernel(
            "s_branch".into(),
            false,
            each(|a| next(a, d::OP_S_BRANCH)),
            false,
        ),
        kernel(
            "s_cbranch.taken".into(),
            false,
            each(|a| next(a, d::OP_S_CBRANCH_SCC0)),
            false,
        ),
        kernel(
            "s_cbranch.not".into(),
            false,
            each(|a| next(a, d::OP_S_CBRANCH_SCC1)),
            false,
        ),
    ];
    for lead in [1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 16] {
        let nops: Emit = Box::new(move |a| (0..lead).for_each(|_| a.sopp(d::OP_S_NOP, 0)));
        out.push(Kernel {
            slots: 1,
            early: true,
            ..kernel(format!("lead{lead}"), false, nops, false)
        });
    }
    for flight in [1, 2, 4, 8, 16, 32] {
        let name = format!("buffer_load_b32.{flight}");
        out.push(kernel(
            name.clone(),
            false,
            loads(flight, false, false),
            false,
        ));
        out.push(kernel(
            format!("{name}.used"),
            false,
            loads(flight, false, true),
            false,
        ));
        out.push(kernel(
            format!("s_load_b32.{flight}"),
            false,
            loads(flight, true, false),
            false,
        ));
    }
    let store = |a: &mut Asm| word(a, d::OP_BUFFER_STORE_B32, 1);
    out.push(kernel("buffer_store_b32".into(), false, each(store), false));
    let waited: fn(&mut Asm) = |a| {
        word(a, d::OP_BUFFER_STORE_B32, 1);
        a.sopp(d::OP_S_WAIT_STORECNT, 0);
    };
    out.push(kernel(
        "buffer_store_b32.waited".into(),
        false,
        each(waited),
        false,
    ));
    for k in &KINDS {
        for chains in 1..=6u8 {
            let name = format!("{}.{chains}", k.name);
            let bare = || k.woven(chains, None);
            out.push(kernel(name.clone(), k.float, bare(), false));
            out.push(kernel(format!("{name}.planned"), k.float, bare(), true));
            for step in k.hints(chains) {
                let hinted = k.woven(chains, Some(k.dep + step));
                out.push(kernel(
                    format!("{name}.hint{}", step + 1),
                    k.float,
                    hinted,
                    false,
                ));
            }
        }
    }
    out
}

pub(crate) fn case(turns: u32, waves: u32, slots: usize) -> String {
    let size = SCRATCH_BYTES + waves as usize * RECORD_BYTES;
    format!("# slots {slots}\ngroups {waves} 1 1\npush {turns}\nsize 0 0 {size}\nfill 0 0 zero\n")
}

#[cfg(test)]
mod tests {
    use stel_compiler::gfx12::{hazardcheck, waitcheck};

    use super::*;

    #[test]
    fn every_kernel_is_code_the_compiler_could_have_written() {
        for k in all() {
            let words = module(&k).unwrap();
            let sh = raw::compute(&words).unwrap().unwrap();
            let code = &sh.code[..sh.exec_size / 4];
            waitcheck::check(code, WaveSize::W32).unwrap_or_else(|e| panic!("{}: {e}", k.name));
            hazardcheck::check(code, WaveSize::W32).unwrap_or_else(|e| panic!("{}: {e}", k.name));
        }
    }
}
