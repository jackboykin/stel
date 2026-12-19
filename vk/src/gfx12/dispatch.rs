use stel_compiler::{ComputeShader, MAX_COMPUTE_USER_SGPRS, PushLoc, WaveSize};
use stel_core::discovery_defs::GC_HWID;
use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_regs as gc;
use stel_core::platform::field_set;
use stel_core::pm4::{Pm4Builder, QueueKind};
use stel_core::pm4_defs::{
    PACKET3_DISPATCH_DIRECT, PACKET3_DISPATCH_INDIRECT, PACKET3_LOAD_SH_REG_INDEX,
    PACKET3_SET_BASE, PACKET3_SET_SH_REG, PACKET3_SET_SH_REG_START,
};
use stel_core::pm4_fields::{PFP_SET_BASE_BASE_INDEX, PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE};
use stel_core::props::IpTable;
use stel_core::reg::Reg;

use crate::cmd::State;
use crate::physical::MAX_PUSH_CONSTANT_BYTES;

/// A register space: the packet that writes it, and the space's first
/// register, which the packet's offsets count from.
#[derive(Clone, Copy)]
pub(crate) struct Space {
    pub packet: u32,
    pub start: u32,
}

pub(crate) const SH: Space = Space {
    packet: PACKET3_SET_SH_REG,
    start: PACKET3_SET_SH_REG_START,
};

pub(crate) fn set_regs(
    p: &mut Pm4Builder,
    ips: &IpTable,
    space: Space,
    reg: Reg,
    values: &[u32],
) -> Result<(), Error> {
    let at = ips.reg_offset(GC_HWID, reg)?.dword() - space.start;
    p.push(Pm4Builder::type3_header(space.packet, 1 + values.len()))?;
    p.push(at)?;
    for &v in values {
        p.push(v)?;
    }
    Ok(())
}

pub(crate) fn set_sh(
    p: &mut Pm4Builder,
    ips: &IpTable,
    reg: Reg,
    values: &[u32],
) -> Result<(), Error> {
    set_regs(p, ips, SH, reg, values)
}

#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub base: [u32; 3],
    pub count: [u32; 3],
}

/// The workgroups a dispatch runs: given, or three counts in memory.
#[derive(Clone, Copy)]
pub(crate) enum Groups {
    Given(Grid),
    At(u64),
}

impl From<[u32; 3]> for Groups {
    fn from(count: [u32; 3]) -> Self {
        Self::Given(Grid {
            base: [0; 3],
            count,
        })
    }
}

pub(crate) struct UserData {
    pub reg0: Reg,
    pub count: u8,
}

impl UserData {
    pub(crate) fn set(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        sgpr: Option<u8>,
        values: &[u32],
    ) -> Result<(), Error> {
        let Some(sgpr) = sgpr else { return Ok(()) };
        if sgpr as usize + values.len() > self.count as usize {
            return Err(ErrorKind::InvalidArgument.at(
                "user data past the stage's last register",
                sgpr,
                values.len(),
            ));
        }
        set_sh(p, ips, self.reg0.after(sgpr as u32), values)
    }

    pub(crate) fn set_va(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        sgpr: Option<u8>,
        va: u64,
    ) -> Result<(), Error> {
        self.set(p, ips, sgpr, &[va as u32, (va >> 32) as u32])
    }

    pub(crate) fn set_sets(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        sgprs: &[Option<u8>],
        st: &State,
    ) -> Result<(), Error> {
        let mut sets = sgprs.iter().zip(st.sets);
        sets.try_for_each(|(&sgpr, va)| self.set_va(p, ips, sgpr, va))
    }

    pub(crate) fn set_push(
        &self,
        p: &mut Pm4Builder,
        ips: &IpTable,
        push: PushLoc,
        st: &State,
        push_va: Option<u64>,
    ) -> Result<(), Error> {
        match push {
            PushLoc::None => Ok(()),
            PushLoc::Inline { sgpr, dwords } => {
                let mut words = [0u32; MAX_PUSH_CONSTANT_BYTES as usize / 4];
                for (w, b) in words.iter_mut().zip(st.push.as_chunks::<4>().0) {
                    *w = u32::from_le_bytes(*b);
                }
                let words = words.get(..dwords as usize).ok_or_else(|| {
                    ErrorKind::InvalidArgument.at(
                        "inline push constants past the block",
                        sgpr,
                        dwords,
                    )
                })?;
                self.set(p, ips, Some(sgpr), words)
            }
            PushLoc::Indirect { sgpr } => {
                let va = push_va.ok_or_else(|| {
                    ErrorKind::InvalidArgument.at("indirect push constant VA missing", sgpr, 0u8)
                })?;
                self.set_va(p, ips, Some(sgpr), va)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScratchRing {
    pub va: u64,
    pub tmpring_size: u32,
}

impl ScratchRing {
    /// Encodes `COMPUTE_TMPRING_SIZE` / `SPI_TMPRING_SIZE` for GFX12
    /// (`ac_get_scratch_tmpring_size`: WAVES per SE, WAVESIZE in 256-byte units).
    pub(crate) fn new(va: u64, waves_per_se: u32, bytes_per_wave: u32) -> Self {
        let mut tmpring_size = field_set(0, gc::COMPUTE_TMPRING_SIZE_WAVES, waves_per_se);
        tmpring_size = field_set(
            tmpring_size,
            gc::COMPUTE_TMPRING_SIZE_WAVESIZE,
            bytes_per_wave >> 8,
        );
        Self { va, tmpring_size }
    }
}

pub(crate) struct DispatchShader<'a> {
    pub code_va: u64,
    pub shader: &'a ComputeShader,
    pub push_va: Option<u64>,
    pub scratch: Option<ScratchRing>,
}

pub(crate) fn emit_dispatch(
    p: &mut Pm4Builder,
    ips: &IpTable,
    kind: QueueKind,
    ds: &DispatchShader<'_>,
    st: &State,
    groups: Groups,
    pending_acquire: Option<bool>,
) -> Result<(), Error> {
    let s = ds.shader;
    if s.user_data.count > MAX_COMPUTE_USER_SGPRS {
        return Err(ErrorKind::InvalidArgument.at(
            "compute user sgpr count exceeds COMPUTE_USER_DATA_0..15",
            MAX_COMPUTE_USER_SGPRS,
            s.user_data.count,
        ));
    }
    let va = ds.code_va;
    set_sh(
        p,
        ips,
        gc::COMPUTE_PGM_LO,
        &[(va >> 8) as u32, (va >> 40) as u32],
    )?;
    set_sh(p, ips, gc::COMPUTE_PGM_RSRC1, &s.rsrc[..2])?;
    set_sh(p, ips, gc::COMPUTE_PGM_RSRC3, &s.rsrc[2..])?;
    set_sh(p, ips, gc::COMPUTE_RESOURCE_LIMITS, &[s.resource_limits])?;
    set_sh(p, ips, gc::COMPUTE_NUM_THREAD_X, &s.workgroup)?;
    if let Some(sr) = ds.scratch {
        set_sh(
            p,
            ips,
            gc::COMPUTE_DISPATCH_SCRATCH_BASE_LO,
            &[(sr.va >> 8) as u32, (sr.va >> 40) as u32],
        )?;
        set_sh(p, ips, gc::COMPUTE_TMPRING_SIZE, &[sr.tmpring_size])?;
    } else {
        set_sh(p, ips, gc::COMPUTE_TMPRING_SIZE, &[0])?;
    }

    let user = UserData {
        reg0: gc::COMPUTE_USER_DATA_0,
        count: MAX_COMPUTE_USER_SGPRS,
    };
    let ud = &s.user_data;
    user.set_sets(p, ips, &ud.sets, st)?;
    user.set_push(p, ips, ud.push, st, ds.push_va)?;

    let wave32 = match s.wave {
        WaveSize::W32 => gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask(),
        WaveSize::W64 => 0,
    };
    let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
        | gc::COMPUTE_DISPATCH_INITIATOR_ORDER_MODE.mask()
        | wave32;
    let from_zero = gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask();
    match groups {
        Groups::Given(Grid { base, count }) => {
            user.set(p, ips, ud.grid_size, &count)?;
            // A base moves the first workgroup's id; the packet then takes
            // end values, not counts (radv_get_dispatch_params).
            if base != [0; 3] {
                set_sh(p, ips, gc::COMPUTE_START_X, &base)?;
            }
            if let Some(inv_l0) = pending_acquire {
                p.compute_acquire(inv_l0)?;
            }
            p.push(Pm4Builder::type3_compute_header(PACKET3_DISPATCH_DIRECT, 4))?;
            for (b, n) in base.iter().zip(count) {
                p.push(b + n)?;
            }
            p.push(if base == [0; 3] {
                initiator | from_zero
            } else {
                initiator
            })
        }
        // As `radv_emit_dispatch_packets`: the card loads the counts into
        // the registers of a shader that reads them, then dispatches from
        // the same three words, found at offset 0 of the base.
        Groups::At(va) => {
            if let Some(inv_l0) = pending_acquire {
                p.compute_acquire(inv_l0)?;
            }
            if let Some(sgpr) = ud.grid_size {
                let reg = ips.reg_offset(GC_HWID, user.reg0.after(sgpr.into()))?;
                p.push(Pm4Builder::type3_header(PACKET3_LOAD_SH_REG_INDEX, 4))?;
                p.push(va as u32)?;
                p.push((va >> 32) as u32)?;
                p.push(reg.dword() - PACKET3_SET_SH_REG_START)?;
                p.push(3)?;
            }
            if kind == QueueKind::Compute {
                p.push(Pm4Builder::type3_compute_header(
                    PACKET3_DISPATCH_INDIRECT,
                    3,
                ))?;
                p.push(va as u32)?;
                p.push((va >> 32) as u32)?;
                p.push(initiator | from_zero)
            } else {
                p.push(Pm4Builder::type3_compute_header(PACKET3_SET_BASE, 3))?;
                p.push(field_set(
                    0,
                    PFP_SET_BASE_BASE_INDEX.1,
                    PFP_SET_BASE_BASE_INDEX_PATCH_TABLE_BASE,
                ))?;
                p.push(va as u32)?;
                p.push((va >> 32) as u32)?;
                p.push(Pm4Builder::type3_compute_header(
                    PACKET3_DISPATCH_INDIRECT,
                    2,
                ))?;
                p.push(0)?;
                p.push(initiator | from_zero)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use stel_compiler::ComputeUserData;

    use super::*;
    use crate::testing::{navi48, packets};

    fn base_shader(user_data: ComputeUserData) -> ComputeShader {
        ComputeShader {
            wave: WaveSize::W32,
            code: Vec::new(),
            exec_size: 0,
            rsrc: [0x11, 0x22, 0x33],
            resource_limits: 0x1_0000,
            workgroup: [64, 1, 1],
            user_data,
            lds_bytes: 0,
            scratch_bytes_per_wave: 0,
            num_sgprs: 16,
            num_vgprs: 8,
        }
    }

    /// User data lands where the record says: set 1's address in sgprs 2..3
    /// (low, high), grid size in sgprs 4..6, and eight inline push dwords from
    /// sgpr 7; `COMPUTE_RESOURCE_LIMITS` is written; and `DISPATCH_DIRECT`
    /// sets `PACKET3_COMPUTE` (bit 1) and wave32.
    #[test]
    fn dispatch_writes_user_data_where_the_record_says() {
        let props = navi48();
        let shader = base_shader(ComputeUserData {
            sets: [None, Some(2), None, None],
            push: PushLoc::Inline { sgpr: 7, dwords: 8 },
            grid_size: Some(4),
            count: 15,
        });
        let mut st = State::default();
        st.sets[1] = 0x0000_0081_2345_6780;
        for (i, b) in st.push.iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut buf = [0u32; 160];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_dispatch(
            &mut pm4,
            &props.ips,
            QueueKind::Graphics,
            &DispatchShader {
                code_va: 0x1_0000_0000,
                shader: &shader,
                push_va: None,
                scratch: None,
            },
            &st,
            [3, 2, 1].into(),
            None,
        )
        .unwrap();

        let sh_off =
            |reg| props.ips.reg_offset(GC_HWID, reg).unwrap().dword() - PACKET3_SET_SH_REG_START;
        let user0 = sh_off(gc::COMPUTE_USER_DATA_0);
        let rlimits = sh_off(gc::COMPUTE_RESOURCE_LIMITS);
        let pk = packets(pm4.dwords());
        let sh: Vec<Vec<u32>> = pk
            .iter()
            .filter(|p| p.op == PACKET3_SET_SH_REG)
            .map(|p| p.body.to_vec())
            .collect();
        assert!(
            sh.contains(&vec![rlimits, 0x1_0000]),
            "COMPUTE_RESOURCE_LIMITS written"
        );
        assert!(
            sh.contains(&vec![user0 + 2, 0x2345_6780, 0x81]),
            "set 1 address in sgprs 2..3"
        );
        assert!(
            sh.contains(&vec![user0 + 4, 3, 2, 1]),
            "grid size in sgprs 4..6"
        );
        let push: Vec<u32> = (0..8u32)
            .map(|i| {
                u32::from_le_bytes([
                    4 * i as u8,
                    4 * i as u8 + 1,
                    4 * i as u8 + 2,
                    4 * i as u8 + 3,
                ])
            })
            .collect();
        assert!(
            sh.iter().any(|b| b[0] == user0 + 7 && b[1..] == push[..]),
            "inline push constants from sgpr 7"
        );
        let last = pk.last().unwrap();
        assert_eq!(last.op, PACKET3_DISPATCH_DIRECT);
        assert_ne!(
            last.header & (1 << 1),
            0,
            "PACKET3_COMPUTE shader type bit set"
        );
        assert_eq!(last.body[..3], [3, 2, 1]);
        assert_ne!(
            last.body[3] & gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask(),
            0,
            "wave32"
        );
    }

    #[test]
    fn the_initiator_launches_the_waves_the_shader_was_compiled_for() {
        let props = navi48();
        let wave32 = |wave, groups: Groups| {
            let mut shader = base_shader(ComputeUserData {
                sets: [None; 4],
                push: PushLoc::None,
                grid_size: None,
                count: 8,
            });
            shader.wave = wave;
            let mut buf = [0u32; 160];
            let mut pm4 = Pm4Builder::new(&mut buf);
            let ds = DispatchShader {
                code_va: 1 << 32,
                shader: &shader,
                push_va: None,
                scratch: None,
            };
            emit_dispatch(
                &mut pm4,
                &props.ips,
                QueueKind::Graphics,
                &ds,
                &State::default(),
                groups,
                None,
            )
            .unwrap();
            let pk = packets(pm4.dwords());
            let initiator = *pk.last().unwrap().body.last().unwrap();
            initiator & gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask() != 0
        };
        let given = || Groups::from([3, 2, 1]);
        let read = || Groups::At(0x2_0000_0040);
        assert!(wave32(WaveSize::W32, given()) && wave32(WaveSize::W32, read()));
        assert!(!wave32(WaveSize::W64, given()) && !wave32(WaveSize::W64, read()));
    }

    /// A dispatch whose counts are in memory at 0x2_0000_0040, as
    /// `radv_emit_dispatch_packets` writes it on a gfx queue: a shader that
    /// reads the grid has it loaded into its three registers (sgprs 4..6)
    /// from that address, the address is the base, and the dispatch reads
    /// offset 0 of it, starting at workgroup 0.
    #[test]
    fn a_dispatch_from_memory_is_radvs_packets() {
        let props = navi48();
        let dispatched = |grid_size| {
            let shader = base_shader(ComputeUserData {
                sets: [None; 4],
                push: PushLoc::None,
                grid_size,
                count: 8,
            });
            let mut buf = [0u32; 160];
            let mut pm4 = Pm4Builder::new(&mut buf);
            let groups = Groups::At(0x2_0000_0040);
            let st = State::default();
            emit_dispatch(
                &mut pm4,
                &props.ips,
                QueueKind::Graphics,
                &DispatchShader {
                    code_va: 1 << 32,
                    shader: &shader,
                    push_va: None,
                    scratch: None,
                },
                &st,
                groups,
                None,
            )
            .unwrap();
            let all: Vec<(u32, Vec<u32>)> = (packets(pm4.dwords()).iter())
                .filter(|p| p.op != PACKET3_SET_SH_REG)
                .map(|p| (p.header, p.body.to_vec()))
                .collect();
            all
        };
        let user0 = props
            .ips
            .reg_offset(GC_HWID, gc::COMPUTE_USER_DATA_0)
            .unwrap()
            .dword()
            - PACKET3_SET_SH_REG_START;
        let initiator = gc::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_ORDER_MODE.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_CS_W32_EN.mask()
            | gc::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.mask();
        let tail = [
            (0xc002_1102, vec![1, 0x40, 2]),
            (0xc001_1602, vec![0, initiator]),
        ];
        assert_eq!(dispatched(None), tail);
        let load = (0xc003_6300, vec![0x40, 2, user0 + 4, 3]);
        assert_eq!(dispatched(Some(4)), [vec![load], tail.to_vec()].concat());
    }

    #[test]
    fn dispatch_writes_indirect_push_va() {
        let props = navi48();
        let shader = base_shader(ComputeUserData {
            sets: [Some(0), None, None, None],
            push: PushLoc::Indirect { sgpr: 2 },
            grid_size: None,
            count: 4,
        });
        let st = State::default();
        let mut buf = [0u32; 160];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_dispatch(
            &mut pm4,
            &props.ips,
            QueueKind::Graphics,
            &DispatchShader {
                code_va: 0x1_0000_0000,
                shader: &shader,
                push_va: Some(0x0000_0099_abcd_ef00),
                scratch: None,
            },
            &st,
            [1, 1, 1].into(),
            None,
        )
        .unwrap();
        let user0 = props
            .ips
            .reg_offset(GC_HWID, gc::COMPUTE_USER_DATA_0)
            .unwrap()
            .dword()
            - PACKET3_SET_SH_REG_START;
        let pk = packets(pm4.dwords());
        assert!(
            pk.iter()
                .any(|p| p.op == PACKET3_SET_SH_REG && p.body == [user0 + 2, 0xabcd_ef00, 0x99]),
            "indirect push VA written to sgprs 2..3"
        );
    }

    #[test]
    fn dispatch_writes_scratch_base_and_tmpring_size() {
        let props = navi48();
        let shader = base_shader(ComputeUserData::default());
        let st = State::default();
        let sr = ScratchRing::new(0x0000_0881_2345_6700, 512, 4096);
        let mut buf = [0u32; 160];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_dispatch(
            &mut pm4,
            &props.ips,
            QueueKind::Graphics,
            &DispatchShader {
                code_va: 0x1_0000_0000,
                shader: &shader,
                push_va: None,
                scratch: Some(sr),
            },
            &st,
            [1, 1, 1].into(),
            None,
        )
        .unwrap();
        let sh_off =
            |reg| props.ips.reg_offset(GC_HWID, reg).unwrap().dword() - PACKET3_SET_SH_REG_START;
        let base_lo = sh_off(gc::COMPUTE_DISPATCH_SCRATCH_BASE_LO);
        let tmpring = sh_off(gc::COMPUTE_TMPRING_SIZE);
        let pk = packets(pm4.dwords());
        assert!(
            pk.iter()
                .any(|p| p.op == PACKET3_SET_SH_REG && p.body == [base_lo, 0x8123_4567, 0x8]),
            "COMPUTE_DISPATCH_SCRATCH_BASE_LO/HI"
        );
        assert!(
            pk.iter()
                .any(|p| p.op == PACKET3_SET_SH_REG && p.body == [tmpring, 0x0001_0200]),
            "COMPUTE_TMPRING_SIZE"
        );
    }

    #[test]
    fn mec_indirect_dispatch_omits_set_base_and_passes_va() {
        let props = navi48();
        let shader = base_shader(ComputeUserData::default());
        let st = State::default();
        let mut buf = [0u32; 160];
        let mut pm4 = Pm4Builder::new(&mut buf);
        emit_dispatch(
            &mut pm4,
            &props.ips,
            QueueKind::Compute,
            &DispatchShader {
                code_va: 1 << 32,
                shader: &shader,
                push_va: None,
                scratch: None,
            },
            &st,
            Groups::At(0x2_0000_0040),
            None,
        )
        .unwrap();
        let non_sh: Vec<_> = packets(pm4.dwords())
            .into_iter()
            .filter(|p| p.op != PACKET3_SET_SH_REG)
            .collect();
        assert_eq!(non_sh.len(), 1);
        assert_eq!(non_sh[0].op, PACKET3_DISPATCH_INDIRECT);
        assert_eq!(non_sh[0].body.len(), 3);
        assert_eq!(non_sh[0].body[0], 0x0000_0040);
        assert_eq!(non_sh[0].body[1], 0x0000_0002);
    }
}
