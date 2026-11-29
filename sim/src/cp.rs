use alloc::format;
use alloc::vec::Vec;

use stel_core::discovery_defs::GC_HWID;
use stel_core::error::Error;
use stel_core::gc::v12_0_regs as gc;
use stel_core::pm4_defs as p;
use stel_core::pm4_fields::{PFP_SET_BASE_BASE_INDEX, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE};
use stel_core::props::IpTable;
use stel_core::reg::Reg;

use crate::{Launch, SimError, Space, launch};

const SH_REGS: usize = (p::PACKET3_SET_CONTEXT_REG_START - p::PACKET3_SET_SH_REG_START) as usize;
const MAX_STEPS: u64 = 1 << 24;
const CODE_STEP: usize = 256;
const CODE_MOST: usize = 1 << 22;
const DMA_SRC_DATA: u32 = 2;
const DMA_BYTES: u32 = (1 << 26) - 1;

fn fault(what: &str) -> SimError {
    SimError::Fault(what.into())
}

fn va(lo: u32, hi: u32) -> u64 {
    u64::from(hi) << 32 | u64::from(lo)
}

struct At {
    pgm: usize,
    rsrc1: usize,
    rsrc3: usize,
    threads: usize,
    start: usize,
    user: usize,
}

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

    pub fn run(&mut self, ib: &[u32], mem: &mut dyn Space) -> Result<(), SimError> {
        let mut rest = ib;
        while let [header, tail @ ..] = rest {
            let body = match header >> 30 {
                3 => ((header >> 16) & 0x3fff) as usize + 1,
                2 => 0,
                ty => return Err(SimError::Unsupported(format!("a type {ty} packet"))),
            };
            let (body, next) = tail
                .split_at_checked(body)
                .ok_or_else(|| fault("a packet runs past its buffer"))?;
            if header >> 30 == 3 {
                self.packet((header >> 8) & 0xff, body, mem)?;
            }
            rest = next;
        }
        Ok(())
    }

    fn packet(&mut self, opcode: u32, body: &[u32], mem: &mut dyn Space) -> Result<(), SimError> {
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
            (p::PACKET3_WRITE_DATA, [control, lo, hi, data @ ..]) => {
                let to = (control >> 8) & 0xf;
                let memory = [
                    p::PACKET3_WRITE_DATA__DST_SEL__MEMORY,
                    p::PACKET3_WRITE_DATA__DST_SEL__TC_L2,
                ];
                if !memory.contains(&to) {
                    return Err(SimError::Unsupported(format!("a write to {to}")));
                }
                let bytes: Vec<u8> = data.iter().flat_map(|w| w.to_le_bytes()).collect();
                mem.write(va(*lo, *hi), &bytes)
            }
            (p::PACKET3_DMA_DATA, &[control, src_lo, src_hi, dst_lo, dst_hi, count]) => {
                let count = (count & DMA_BYTES) as usize;
                let from = (control >> p::PACKET3_DMA_DATA_SRC_SEL_SHIFT) & 3;
                let mut bytes = alloc::vec![0u8; count];
                if from == DMA_SRC_DATA {
                    let word = src_lo.to_le_bytes();
                    bytes
                        .iter_mut()
                        .zip(word.iter().cycle())
                        .for_each(|(b, w)| *b = *w);
                } else {
                    mem.read(va(src_lo, src_hi), &mut bytes)?;
                }
                mem.write(va(dst_lo, dst_hi), &bytes)
            }
            (
                p::PACKET3_NOP
                | p::PACKET3_SET_CONTEXT_REG
                | p::PACKET3_SET_UCONFIG_REG
                | p::PACKET3_SET_UCONFIG_REG_INDEX
                | p::PACKET3_CONTEXT_CONTROL
                | p::PACKET3_EVENT_WRITE
                | p::PACKET3_ACQUIRE_MEM
                | p::PACKET3_RELEASE_MEM
                | p::PACKET3_WAIT_REG_MEM
                | p::PACKET3_INDEX_BASE
                | p::PACKET3_INDEX_BUFFER_SIZE
                | p::PACKET3_NUM_INSTANCES
                | p::PACKET3_DRAW_INDEX_AUTO
                | p::PACKET3_DRAW_INDEX_2
                | p::PACKET3_DRAW_INDIRECT_MULTI
                | p::PACKET3_DRAW_INDEX_INDIRECT_MULTI,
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
        let code = code(mem, u64::from(hi) << 40 | u64::from(lo) << 8);
        let launched = Launch {
            code: &code,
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
            texels_placed: false,
        };
        launch(&launched, mem).map(|_| ())
    }
}

fn words(bytes: &[u8]) -> Vec<u32> {
    let whole = bytes.as_chunks::<4>().0;
    whole.iter().map(|w| u32::from_le_bytes(*w)).collect()
}

fn code(mem: &dyn Space, va: u64) -> Vec<u32> {
    let mut bytes = Vec::new();
    let mut step = [0u8; CODE_STEP];
    while bytes.len() < CODE_MOST && mem.read(va + bytes.len() as u64, &mut step).is_ok() {
        bytes.extend_from_slice(&step);
    }
    words(&bytes)
}

#[cfg(test)]
mod tests {
    use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc};
    use stel_core::discovery::parse_discovery_binary;
    use stel_core::pm4::Pm4Builder;
    use stel_core::props::DeviceProps;

    use super::*;
    use crate::exec::Memory;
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

    #[test]
    fn a_dispatch_runs_as_its_packets_say() {
        let spv = include_bytes!("../../vk/check/shaders/lds_reverse.spv");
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
        let sh = stel_compiler::compile_compute(&words(spv), "main", &Default::default(), &layout)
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
        let mut l = Layout {
            mem: Memory::default(),
            next: BASE_VA,
        };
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
            | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask();
        let ib = [
            set(cp.at.pgm, &[(code_va >> 8) as u32, (code_va >> 40) as u32]),
            set(cp.at.rsrc1, &sh.rsrc[..2]),
            set(cp.at.rsrc3, &sh.rsrc[2..]),
            set(cp.at.threads, &sh.workgroup),
            set(cp.at.user, &user),
            packet(p::PACKET3_DISPATCH_DIRECT, &[4, 1, 1, initiator]),
        ]
        .concat();
        cp.run(&ib, &mut l.mem).unwrap();

        let want: Vec<u32> = (0..256u32).map(|i| (i ^ 63) * 7 + 1).collect();
        assert_eq!(l.mem.regions[1].1, bytes(&want));
    }

    #[test]
    fn the_processor_writes_fills_and_copies() {
        let mut mem = Memory {
            regions: vec![(BASE_VA, vec![0; 32])],
        };
        let mut cp = Cp::new(&navi48().ips).unwrap();
        let at = |off: u64| [(BASE_VA + off) as u32, ((BASE_VA + off) >> 32) as u32];
        let to_memory = p::PACKET3_WRITE_DATA__DST_SEL__MEMORY << 8;
        let fill = DMA_SRC_DATA << p::PACKET3_DMA_DATA_SRC_SEL_SHIFT;
        let ib = [
            packet(
                p::PACKET3_WRITE_DATA,
                &[to_memory, at(0)[0], at(0)[1], 0x1122_3344, 5],
            ),
            packet(
                p::PACKET3_DMA_DATA,
                &[fill, 0xa5a5_00ff, 0, at(8)[0], at(8)[1], 8],
            ),
            packet(
                p::PACKET3_DMA_DATA,
                &[0, at(0)[0], at(0)[1], at(18)[0], at(18)[1], 6],
            ),
        ]
        .concat();
        cp.run(&ib, &mut mem).unwrap();
        let mut want = bytes(&[0x1122_3344, 5, 0xa5a5_00ff, 0xa5a5_00ff, 0, 0, 0, 0]);
        want.copy_within(0..6, 18);
        assert_eq!(mem.regions[0].1, want);

        let unknown = cp.run(&packet(0xfe, &[0]), &mut mem);
        assert!(matches!(unknown, Err(SimError::Unsupported(_))));
        let cut = &packet(p::PACKET3_WRITE_DATA, &[to_memory, at(0)[0], at(0)[1], 9])[..4];
        assert!(matches!(cp.run(cut, &mut mem), Err(SimError::Fault(_))));
        assert!(matches!(
            cp.set(SH_REGS - 1, &[0, 0]),
            Err(SimError::Fault(_))
        ));
        assert_eq!(mem.regions[0].1, want);
    }
}
