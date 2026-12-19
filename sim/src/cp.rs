//! The shader half of the card's command processor. The model of the card
//! walks a queue's packets and carries out its own (writes, copies, fences,
//! waits, indirect buffers); each of the rest comes here in order, which
//! keeps the shader registers and launches each dispatch. Nothing here
//! draws, so a draw is refused, as memory it should have written would be
//! read as the card's answer; the state a draw reads is stepped over.

use alloc::format;
use alloc::vec::Vec;

use stel_core::discovery_defs::GC_HWID;
use stel_core::error::Error;
use stel_core::gc::v12_0_regs as gc;
use stel_core::pm4_defs as p;
use stel_core::pm4_fields::{PFP_SET_BASE_BASE_INDEX, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE};
use stel_core::props::IpTable;
use stel_core::reg::Reg;

use crate::{Code, Launch, SimError, Space, WaveSize, launch};

const SH_REGS: usize = (p::PACKET3_SET_CONTEXT_REG_START - p::PACKET3_SET_SH_REG_START) as usize;
const MAX_STEPS: u64 = 1 << 24;

fn fault(what: &str) -> SimError {
    SimError::Fault(what.into())
}

fn va(lo: u32, hi: u32) -> u64 {
    u64::from(hi) << 32 | u64::from(lo)
}

#[derive(Clone)]
struct At {
    pgm: usize,
    rsrc1: usize,
    rsrc3: usize,
    threads: usize,
    start: usize,
    user: usize,
}

#[derive(Clone)]
pub struct Cp {
    sh: [u32; SH_REGS],
    base: u64,
    at: At,
}

impl Cp {
    pub fn new(ips: &IpTable) -> Result<Cp, Error> {
        let at = |reg: Reg| {
            let dword = ips.reg_offset(GC_HWID, reg)?.dword();
            Ok::<_, Error>((dword - p::PACKET3_SET_SH_REG_START) as usize)
        };
        Ok(Cp {
            sh: [0; SH_REGS],
            base: 0,
            at: At {
                pgm: at(gc::COMPUTE_PGM_LO)?,
                rsrc1: at(gc::COMPUTE_PGM_RSRC1)?,
                rsrc3: at(gc::COMPUTE_PGM_RSRC3)?,
                threads: at(gc::COMPUTE_NUM_THREAD_X)?,
                start: at(gc::COMPUTE_START_X)?,
                user: at(gc::COMPUTE_USER_DATA_0)?,
            },
        })
    }

    pub fn packet(
        &mut self,
        opcode: u32,
        body: &[u32],
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        match (opcode, body) {
            (p::PACKET3_SET_SH_REG | p::PACKET3_SET_SH_REG_INDEX, [at, values @ ..]) => {
                self.set((at & 0xffff) as usize, values)
            }
            (p::PACKET3_LOAD_SH_REG_INDEX, &[lo, hi, at, count]) => {
                let mut bytes = alloc::vec![0u8; count as usize * 4];
                mem.read(va(lo & !3, hi), &mut bytes)?;
                self.set(at as usize, &words(&bytes))
            }
            (p::PACKET3_SET_BASE, &[index, lo, hi]) => {
                if PFP_SET_BASE_BASE_INDEX.1.get(index) == PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE
                {
                    self.base = va(lo, hi);
                }
                Ok(())
            }
            (p::PACKET3_DISPATCH_DIRECT, &[x, y, z, initiator]) => {
                self.dispatch([x, y, z], initiator, mem)
            }
            (p::PACKET3_DISPATCH_INDIRECT, &[offset, initiator]) => {
                let mut bytes = [0u8; 12];
                mem.read(self.base + u64::from(offset), &mut bytes)?;
                let counts = words(&bytes);
                self.dispatch([counts[0], counts[1], counts[2]], initiator, mem)
            }
            (p::PACKET3_DISPATCH_INDIRECT, &[lo, hi, initiator]) => {
                let mut bytes = [0u8; 12];
                mem.read(va(lo, hi), &mut bytes)?;
                let counts = words(&bytes);
                self.dispatch([counts[0], counts[1], counts[2]], initiator, mem)
            }
            (
                p::PACKET3_DRAW_INDEX_AUTO
                | p::PACKET3_DRAW_INDEX_2
                | p::PACKET3_DRAW_INDIRECT_MULTI
                | p::PACKET3_DRAW_INDEX_INDIRECT_MULTI,
                _,
            ) => Err(SimError::Unsupported(
                "a draw, which nothing here runs".into(),
            )),
            (
                p::PACKET3_NOP
                | p::PACKET3_SET_CONTEXT_REG
                | p::PACKET3_LOAD_CONTEXT_REG_INDEX
                | p::PACKET3_SET_UCONFIG_REG
                | p::PACKET3_SET_UCONFIG_REG_INDEX
                | p::PACKET3_CONTEXT_CONTROL
                | p::PACKET3_EVENT_WRITE
                | p::PACKET3_ACQUIRE_MEM
                | p::PACKET3_INDEX_BASE
                | p::PACKET3_INDEX_BUFFER_SIZE
                | p::PACKET3_NUM_INSTANCES,
                _,
            ) => Ok(()),
            _ => Err(SimError::Unsupported(format!(
                "packet {opcode:#x} of {} words",
                body.len()
            ))),
        }
    }

    fn set(&mut self, at: usize, values: &[u32]) -> Result<(), SimError> {
        let regs = at
            .checked_add(values.len())
            .and_then(|end| self.sh.get_mut(at..end));
        regs.ok_or_else(|| fault("a shader register past the last"))?
            .copy_from_slice(values);
        Ok(())
    }

    fn regs<const N: usize>(&self, at: usize) -> [u32; N] {
        core::array::from_fn(|k| self.sh.get(at + k).copied().unwrap_or(0))
    }

    fn dispatch(&self, end: [u32; 3], initiator: u32, mem: &mut dyn Space) -> Result<(), SimError> {
        if gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.get(initiator) == 0 {
            return Ok(());
        }
        let from_zero = gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.get(initiator) != 0;
        let [lo, hi] = self.regs(self.at.pgm);
        let [rsrc1, rsrc2] = self.regs(self.at.rsrc1);
        let [rsrc3] = self.regs(self.at.rsrc3);
        let launched = Launch {
            wave: match gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.get(initiator) {
                0 => WaveSize::W64,
                _ => WaveSize::W32,
            },
            code: Code::At(u64::from(hi) << 40 | u64::from(lo) << 8),
            rsrc: [rsrc1, rsrc2, rsrc3],
            workgroup: self.regs(self.at.threads),
            user: self.regs(self.at.user),
            first: if from_zero {
                [0; 3]
            } else {
                self.regs(self.at.start)
            },
            end,
            max_steps: MAX_STEPS,
        };
        launch(&launched, mem).map(|_| ())
    }
}

fn words(bytes: &[u8]) -> Vec<u32> {
    let whole = bytes.as_chunks::<4>().0;
    whole.iter().map(|w| u32::from_le_bytes(*w)).collect()
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use stel_compiler::gfx12::rsrc_defs;
    use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc};
    use stel_core::discovery::parse_discovery_binary;
    use stel_core::pm4::Pm4Builder;
    use stel_core::props::DeviceProps;

    use super::*;
    use crate::exec::Memory;
    use crate::exec::tests::assemble_at;
    use crate::{BASE_VA, Buffer, Dispatch, Layout, descriptors, map_sets, user_data, vec};

    fn navi48() -> DeviceProps {
        let mut props = DeviceProps::new();
        let table = include_bytes!("../../core/testdata/navi48-discovery.bin");
        parse_discovery_binary(table, &mut props).unwrap();
        props
    }

    fn bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn packet(opcode: u32, body: &[u32]) -> Vec<u32> {
        [&[Pm4Builder::type3_header(opcode, body.len())], body].concat()
    }

    fn run(cp: &mut Cp, mut ib: &[u32], mem: &mut dyn Space) -> Result<(), SimError> {
        while let [header, tail @ ..] = ib {
            let (body, next) = tail.split_at(((header >> 16) & 0x3fff) as usize + 1);
            cp.packet((header >> 8) & 0xff, body, mem)?;
            ib = next;
        }
        Ok(())
    }

    #[test]
    fn a_dispatch_runs_as_its_packets_say() {
        let spv = include_bytes!("../../compiler/tests/shaders/lds_reverse.spv");
        let binding = |b| BindingDesc {
            binding: b,
            kind: BindingKind::SingleSlot,
            count: 1,
        };
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![binding(0), binding(1)],
            }],
            push_bytes: 0,
        };
        let sh = stel_compiler::compile_compute(
            &words(spv),
            "main",
            &Default::default(),
            &layout,
            WaveSize::W32,
        )
        .unwrap();
        let src: Vec<u32> = (0..256u32).map(|i| i * 7 + 1).collect();
        let buf = |binding, data| Buffer {
            set: 0,
            binding,
            element: 0,
            data,
        };
        let d = Dispatch {
            groups: [4, 1, 1],
            buffers: vec![buf(0, bytes(&src)), buf(1, vec![0; 1024])],
            images: vec![],
            push: vec![],
            max_steps: 0,
        };
        let mut l = Layout::new();
        let vas: Vec<u64> = d.buffers.iter().map(|b| l.map(b.data.clone())).collect();
        let sets = map_sets(&mut l, &descriptors(&d, &vas, &[]));
        let user = user_data(&sh, &d, &mut l, &sets);
        let code_va = l.map(bytes(&sh.code));

        let props = navi48();
        let mut cp = Cp::new(&props.ips).unwrap();
        let set = |at: usize, values: &[u32]| {
            packet(p::PACKET3_SET_SH_REG, &[&[at as u32], values].concat())
        };
        let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask();
        let ib = [
            set(cp.at.pgm, &[(code_va >> 8) as u32, (code_va >> 40) as u32]),
            set(cp.at.rsrc1, &sh.rsrc[..2]),
            set(cp.at.rsrc3, &sh.rsrc[2..]),
            set(cp.at.threads, &sh.workgroup),
            set(cp.at.user, &user),
            packet(p::PACKET3_DISPATCH_DIRECT, &[4, 1, 1, initiator]),
        ]
        .concat();
        run(&mut cp, &ib, &mut l.mem).unwrap();

        let want: Vec<u32> = (0..256u32).map(|i| (i ^ 63) * 7 + 1).collect();
        assert_eq!(l.mem.regions[1].1, bytes(&want));
    }

    #[test]
    fn the_initiator_picks_the_wave_size() {
        let lines = [
            "v_mbcnt_lo_u32_b32 v1, -1, 0",
            "v_mbcnt_hi_u32_b32 v1, -1, v1",
            "v_lshlrev_b32 v2, 2, v0",
            "global_store_b32 v2, v1, s[0:1]",
            "s_endpgm",
        ];
        let code = assemble_at(WaveSize::W32, &lines.map(String::from));
        let threads = 96u32;
        let user_sgprs = 2 << rsrc_defs::COMPUTE_PGM_RSRC2_USER_SGPR.0;
        let w32 = gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask();
        for (size, lanes) in [(w32, 32), (0, 64)] {
            let mut l = Layout::new();
            let out = l.map(vec![0xee; 4 * threads as usize]);
            let code_va = l.map(bytes(&code));
            let mut cp = Cp::new(&navi48().ips).unwrap();
            let set = |at: usize, values: &[u32]| {
                packet(p::PACKET3_SET_SH_REG, &[&[at as u32], values].concat())
            };
            let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
                | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask()
                | size;
            let ib = [
                set(cp.at.pgm, &[(code_va >> 8) as u32, (code_va >> 40) as u32]),
                set(cp.at.rsrc1, &[0, user_sgprs]),
                set(cp.at.rsrc3, &[0]),
                set(cp.at.threads, &[threads, 1, 1]),
                set(cp.at.user, &[out as u32, (out >> 32) as u32]),
                packet(p::PACKET3_DISPATCH_DIRECT, &[1, 1, 1, initiator]),
            ]
            .concat();
            run(&mut cp, &ib, &mut l.mem).unwrap();
            let want: Vec<u32> = (0..threads).map(|t| t % lanes).collect();
            assert_eq!(l.mem.regions[0].1, bytes(&want), "{lanes} lanes");
        }
    }

    #[test]
    fn what_it_cannot_run_it_refuses() {
        let mut mem = Memory {
            regions: vec![(BASE_VA, vec![7; 32])],
        };
        let mut cp = Cp::new(&navi48().ips).unwrap();
        let unknown = cp.packet(p::PACKET3_DMA_DATA, &[0; 6], &mut mem);
        assert!(matches!(unknown, Err(SimError::Unsupported(_))));
        assert!(matches!(
            cp.set(SH_REGS - 1, &[0, 0]),
            Err(SimError::Fault(_))
        ));
        assert_eq!(mem.regions[0].1, vec![7; 32]);
    }
}
