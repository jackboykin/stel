//! The shader half of the card's command processor. The model of the card
//! walks a queue's packets and carries out its own (writes, copies, fences,
//! waits, indirect buffers); each of the rest comes here in order, which
//! keeps the registers they set, launches each dispatch and runs each draw.
//! What it cannot run is refused, as memory it should have written would be
//! read as the card's answer.

use alloc::rc::Rc;
use alloc::vec::Vec;
use alloc::{format, vec};

use stel_core::gc::v12_0_cb_defs::PIXEL_PIPE_STAT_DUMP;
use stel_core::gc::v12_0_regs as gc;
use stel_core::pm4_defs as p;
use stel_core::pm4_fields::{
    PFP_DRAW_INDIRECT_MULTI_COUNT_INDIRECT_ENABLE, PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_ENABLE,
    PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_LOC, PFP_EVENT_WRITE_EVENT_TYPE, PFP_SET_BASE_BASE_INDEX,
    PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE,
};
use stel_core::props::{DeviceProps, IpTable};
use stel_core::reg::Reg;

use crate::draw::{self, Draw};
use crate::{Code, Launch, SimError, Space, WaveSize, launch};

const SPACES: [u32; 4] = [
    p::PACKET3_SET_SH_REG_START,
    p::PACKET3_SET_CONTEXT_REG_START,
    p::PACKET3_SET_UCONFIG_REG_START,
    p::PACKET3_SET_UCONFIG_REG_START + 0x4000,
];
const SH: usize = 0;
const CONTEXT: usize = 1;
const UCONFIG: usize = 2;
const MAX_STEPS: u64 = 1 << 24;

fn fault(what: &str) -> SimError {
    SimError::Fault(what.into())
}

fn va(lo: u32, hi: u32) -> u64 {
    u64::from(hi) << 32 | u64::from(lo)
}

#[derive(Clone)]
pub(crate) struct Regs {
    ips: Rc<IpTable>,
    spaces: [Vec<u32>; 3],
}

impl Regs {
    fn new(ips: &IpTable) -> Self {
        let space = |k: usize| vec![0; (SPACES[k + 1] - SPACES[k]) as usize];
        Self {
            ips: Rc::new(*ips),
            spaces: [space(SH), space(CONTEXT), space(UCONFIG)],
        }
    }

    pub(crate) fn get(&self, reg: Reg) -> u32 {
        let at = self.ips.reg_at(reg).map_or(0, |at| at.dword());
        let k = (0..3).rfind(|&k| at >= SPACES[k]);
        k.and_then(|k| self.spaces[k].get((at - SPACES[k]) as usize))
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn run<const N: usize>(&self, first: Reg) -> [u32; N] {
        core::array::from_fn(|k| self.get(first.after(k as u32)))
    }

    pub(crate) fn program_va(&self, lo: Reg, hi: Reg) -> u64 {
        va(self.get(lo), self.get(hi)) << 8
    }

    fn set(&mut self, space: usize, at: usize, values: &[u32]) -> Result<(), SimError> {
        let regs = at
            .checked_add(values.len())
            .and_then(|end| self.spaces[space].get_mut(at..end));
        regs.ok_or_else(|| fault("a register past the last"))?
            .copy_from_slice(values);
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Indices {
    va: u64,
    count: u32,
}

#[derive(Clone)]
pub struct Cp {
    regs: Regs,
    base: u64,
    indices: Indices,
    instances: u32,
    passed: u64,
    backends: u32,
}

impl Cp {
    pub fn new(props: &DeviceProps) -> Cp {
        Cp {
            regs: Regs::new(&props.ips),
            base: 0,
            indices: Indices::default(),
            instances: 1,
            passed: 0,
            backends: props.gc.num_rb_pipes.max(1),
        }
    }

    pub fn packet(
        &mut self,
        opcode: u32,
        body: &[u32],
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        match (opcode, body) {
            (p::PACKET3_SET_SH_REG | p::PACKET3_SET_SH_REG_INDEX, [at, values @ ..]) => {
                self.regs.set(SH, (at & 0xffff) as usize, values)
            }
            (p::PACKET3_SET_CONTEXT_REG, [at, values @ ..]) => {
                self.regs.set(CONTEXT, (at & 0xffff) as usize, values)
            }
            (p::PACKET3_SET_UCONFIG_REG | p::PACKET3_SET_UCONFIG_REG_INDEX, [at, values @ ..]) => {
                self.regs.set(UCONFIG, (at & 0xffff) as usize, values)
            }
            (p::PACKET3_LOAD_CONTEXT_REG_INDEX, &[lo, hi, at, count]) => {
                let values = read(mem, va(lo & !3, hi), count)?;
                self.regs.set(CONTEXT, (at & 0xffff) as usize, &values)
            }
            (p::PACKET3_LOAD_SH_REG_INDEX, &[lo, hi, at, count]) => {
                let values = read(mem, va(lo & !3, hi), count)?;
                self.regs.set(SH, at as usize, &values)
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
                let counts = read(mem, self.base + u64::from(offset), 3)?;
                self.dispatch([counts[0], counts[1], counts[2]], initiator, mem)
            }
            (p::PACKET3_DISPATCH_INDIRECT, &[lo, hi, initiator]) => {
                let counts = read(mem, va(lo, hi), 3)?;
                self.dispatch([counts[0], counts[1], counts[2]], initiator, mem)
            }
            (p::PACKET3_INDEX_BASE, &[lo, hi]) => {
                self.indices.va = va(lo, hi);
                Ok(())
            }
            (p::PACKET3_INDEX_BUFFER_SIZE, &[count]) => {
                self.indices.count = count;
                Ok(())
            }
            (p::PACKET3_NUM_INSTANCES, &[count]) => {
                self.instances = count;
                Ok(())
            }
            (p::PACKET3_DRAW_INDEX_AUTO, &[count, initiator]) => {
                if gc::VGT_DRAW_INITIATOR_USE_OPAQUE.get(initiator) != 0 {
                    let what = "a draw of what transform feedback wrote";
                    return Err(SimError::Unsupported(what.into()));
                }
                self.draw(None, count, self.instances, mem)
            }
            (p::PACKET3_DRAW_INDEX_2, &[most, lo, hi, count, _]) => {
                self.draw(Some((va(lo, hi), most)), count, self.instances, mem)
            }
            (p::PACKET3_DRAW_INDIRECT_MULTI, body) => self.indirect(false, body, mem),
            (p::PACKET3_DRAW_INDEX_INDIRECT_MULTI, body) => self.indirect(true, body, mem),
            (p::PACKET3_EVENT_WRITE, &[event, lo, hi])
                if PFP_EVENT_WRITE_EVENT_TYPE.1.get(event) == PIXEL_PIPE_STAT_DUMP =>
            {
                // The model draws on one backend; the driver sums them all.
                (0..u64::from(self.backends)).try_for_each(|k| {
                    let count = if k == 0 { self.passed } else { 0 };
                    mem.write(va(lo, hi) + 16 * k, &(count | 1 << 63).to_le_bytes())
                })
            }
            (
                p::PACKET3_NOP
                | p::PACKET3_CONTEXT_CONTROL
                | p::PACKET3_EVENT_WRITE
                | p::PACKET3_ACQUIRE_MEM,
                _,
            ) => Ok(()),
            _ => Err(SimError::Unsupported(format!(
                "packet {opcode:#x} of {} words",
                body.len()
            ))),
        }
    }

    fn draw(
        &mut self,
        indices: Option<(u64, u32)>,
        count: u32,
        instances: u32,
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        let draw = Draw {
            indices,
            count,
            instances,
        };
        self.passed += draw::run(&self.regs, &draw, mem)?;
        Ok(())
    }

    fn indirect(
        &mut self,
        indexed: bool,
        body: &[u32],
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        let &[offset, vertex, instance, flags, most, lo, hi, stride, _] = body else {
            return Err(fault("an indirect draw of another length"));
        };
        let mut count = most;
        if PFP_DRAW_INDIRECT_MULTI_COUNT_INDIRECT_ENABLE.1.get(flags) != 0 {
            count = most.min(read(mem, va(lo, hi), 1)?[0]);
        }
        for k in 0..count {
            let at = self.base + u64::from(offset) + u64::from(k) * u64::from(stride);
            let args = read(mem, at, if indexed { 5 } else { 4 })?;
            let (indices, begins) = match args[..] {
                [_, _, first, base, instance] => {
                    let va = self.indices.va + u64::from(first) * draw::index_bytes(&self.regs)?;
                    let most = self.indices.count.saturating_sub(first);
                    (Some((va, most)), [base, instance])
                }
                [_, _, first, instance] => (None, [first, instance]),
                _ => return Err(fault("an indirect draw of no arguments")),
            };
            self.regs.set(SH, vertex as usize, &begins[..1])?;
            if instance != 0 {
                self.regs.set(SH, instance as usize, &begins[1..])?;
            }
            if PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_ENABLE.1.get(flags) != 0 {
                let at = PFP_DRAW_INDIRECT_MULTI_DRAW_INDEX_LOC.1.get(flags);
                self.regs.set(SH, at as usize, &[k])?;
            }
            self.draw(indices, args[0], args[1], mem)?;
        }
        Ok(())
    }

    fn dispatch(&self, end: [u32; 3], initiator: u32, mem: &mut dyn Space) -> Result<(), SimError> {
        if gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.get(initiator) == 0 {
            return Ok(());
        }
        let from_zero = gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.get(initiator) != 0;
        let regs = &self.regs;
        let [rsrc1, rsrc2] = regs.run(gc::COMPUTE_PGM_RSRC1);
        let launched = Launch {
            wave: match gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.get(initiator) {
                0 => WaveSize::W64,
                _ => WaveSize::W32,
            },
            code: Code::At(regs.program_va(gc::COMPUTE_PGM_LO, gc::COMPUTE_PGM_LO.after(1))),
            rsrc: [rsrc1, rsrc2, regs.get(gc::COMPUTE_PGM_RSRC3)],
            workgroup: regs.run(gc::COMPUTE_NUM_THREAD_X),
            user: regs.run(gc::COMPUTE_USER_DATA_0),
            first: if from_zero {
                [0; 3]
            } else {
                regs.run(gc::COMPUTE_START_X)
            },
            end,
            max_steps: MAX_STEPS,
        };
        launch(&launched, mem).map(|_| ())
    }
}

fn read(mem: &dyn Space, at: u64, dwords: u32) -> Result<Vec<u32>, SimError> {
    let mut bytes = vec![0; dwords as usize * 4];
    mem.read(at, &mut bytes)?;
    Ok(words(&bytes))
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
    use stel_core::gc::v12_0_cb_defs::DI_PT_TRILIST;
    use stel_core::pm4::Pm4Builder;

    use super::*;
    use crate::exec::Memory;
    use crate::exec::tests::assemble_at;
    use crate::{BASE_VA, Buffer, Dispatch, Layout, descriptors, map_sets, user_data};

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

    fn set(reg: Reg, values: &[u32]) -> Vec<u32> {
        let at = navi48().ips.reg_at(reg).unwrap().dword() - SPACES[SH];
        packet(p::PACKET3_SET_SH_REG, &[&[at], values].concat())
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

        let mut cp = Cp::new(&navi48());
        let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask();
        let ib = [
            set(
                gc::COMPUTE_PGM_LO,
                &[(code_va >> 8) as u32, (code_va >> 40) as u32],
            ),
            set(gc::COMPUTE_PGM_RSRC1, &sh.rsrc[..2]),
            set(gc::COMPUTE_PGM_RSRC3, &sh.rsrc[2..]),
            set(gc::COMPUTE_NUM_THREAD_X, &sh.workgroup),
            set(gc::COMPUTE_USER_DATA_0, &user),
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
            let mut cp = Cp::new(&navi48());
            let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
                | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask()
                | size;
            let ib = [
                set(
                    gc::COMPUTE_PGM_LO,
                    &[(code_va >> 8) as u32, (code_va >> 40) as u32],
                ),
                set(gc::COMPUTE_PGM_RSRC1, &[0, user_sgprs]),
                set(gc::COMPUTE_PGM_RSRC3, &[0]),
                set(gc::COMPUTE_NUM_THREAD_X, &[threads, 1, 1]),
                set(gc::COMPUTE_USER_DATA_0, &[out as u32, (out >> 32) as u32]),
                packet(p::PACKET3_DISPATCH_DIRECT, &[1, 1, 1, initiator]),
            ]
            .concat();
            run(&mut cp, &ib, &mut l.mem).unwrap();
            let want: Vec<u32> = (0..threads).map(|t| t % lanes).collect();
            assert_eq!(l.mem.regions[0].1, bytes(&want), "{lanes} lanes");
        }
    }

    #[test]
    fn a_pixel_shader_enabled_as_the_card_forbids_faults() {
        let drawn = |enabled: u32, addressed: u32| {
            let mut cp = Cp::new(&navi48());
            for (reg, value) in [
                (gc::VGT_PRIMITIVE_TYPE, DI_PT_TRILIST),
                (gc::SPI_PS_INPUT_ENA, enabled),
                (gc::SPI_PS_INPUT_ADDR, addressed),
            ] {
                let at = navi48().ips.reg_at(reg).unwrap().dword();
                let k = (0..3).rfind(|&k| at >= SPACES[k]).unwrap();
                let at = (at - SPACES[k]) as usize;
                cp.regs.set(k, at, &[value]).unwrap();
            }
            cp.packet(p::PACKET3_DRAW_INDEX_AUTO, &[0, 0], &mut Memory::default())
        };
        let [center, x] = [1 << 1, 1 << 8];
        drawn(center | x, center | x).unwrap();
        assert!(matches!(drawn(x, x), Err(SimError::Fault(_))));
        assert!(matches!(drawn(center | x, x), Err(SimError::Fault(_))));
    }

    #[test]
    fn what_it_cannot_run_it_refuses() {
        let mut mem = Memory {
            regions: vec![(BASE_VA, vec![7; 32])],
        };
        let mut cp = Cp::new(&navi48());
        let unknown = cp.packet(p::PACKET3_DMA_DATA, &[0; 6], &mut mem);
        assert!(matches!(unknown, Err(SimError::Unsupported(_))));
        assert!(matches!(
            cp.regs
                .set(CONTEXT, (SPACES[2] - SPACES[1]) as usize - 1, &[0, 0]),
            Err(SimError::Fault(_))
        ));
        assert_eq!(mem.regions[0].1, vec![7; 32]);
    }
}
