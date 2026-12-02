
use super::super::discovery_defs::UVD_HWID;
use super::super::error::{Error, ErrorKind};
use super::super::gmc::v12_0::GmcConfig;
use super::super::mem::{BlockAllocator, PAGE_SIZE, VramBlock};
use super::super::nbif::v6_3_1::{VCN_DOORBELLS, flush_hdp, route_vcn_doorbells};
use super::super::platform::{Platform, field_set, ring_doorbell32, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::psp::gfx_if_defs::GFX_FW_TYPE_VCN0_RAM;
use super::super::psp::v14_0::PspContext;
use super::super::reg::Reg;
use super::super::smu::v14_0_2::SmuState;
use super::super::smu::v14_0_2_defs::{PPSMC_MSG_POWERDOWNVCN, PPSMC_MSG_POWERUPVCN};
use super::v5_0_0_regs::{
    AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE, AMDGPU_VCN_CONTEXT_SIZE,
    AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG, AMDGPU_VCN_STACK_SIZE, FW_QUEUE_RING_RESET,
    FW_SHARED_PRESENT_FLAG_0, FW_SHARED_SIZE, FW_SHARED_SQ_IS_ENABLED, FW_SHARED_SQ_QUEUE_MODE,
    UVD_GFX10_ADDR_CONFIG, UVD_LMI_CTRL, UVD_LMI_CTRL_CRC_RESET, UVD_LMI_CTRL_DATA_COHERENCY_EN,
    UVD_LMI_CTRL_MASK_MC_URGENT, UVD_LMI_CTRL_REQ_MODE, UVD_LMI_CTRL_VCPU_DATA_COHERENCY_EN,
    UVD_LMI_CTRL_WRITE_CLEAN_TIMER, UVD_LMI_CTRL_WRITE_CLEAN_TIMER_EN, UVD_LMI_CTRL2,
    UVD_LMI_CTRL2_RE_OFLD_MIF_WR_REQ_NUM, UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH,
    UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW, UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH,
    UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW, UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH,
    UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW, UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH,
    UVD_LMI_VCPU_NC0_64BIT_BAR_LOW, UVD_MASTINT_EN, UVD_MASTINT_EN_VCPU_EN, UVD_POWER_STATUS,
    UVD_POWER_STATUS_UVD_PG_EN, UVD_POWER_STATUS_UVD_PG_MODE, UVD_POWER_STATUS_UVD_POWER_STATUS,
    UVD_RB_BASE_HI, UVD_RB_BASE_LO, UVD_RB_RPTR, UVD_RB_SIZE, UVD_RB_WPTR, UVD_RB_WPTR_RB_WPTR,
    UVD_VCPU_CACHE_OFFSET0, UVD_VCPU_CACHE_OFFSET1, UVD_VCPU_CACHE_OFFSET2, UVD_VCPU_CACHE_SIZE0,
    UVD_VCPU_CACHE_SIZE1, UVD_VCPU_CACHE_SIZE2, UVD_VCPU_CNTL, UVD_VCPU_CNTL_BLK_RST,
    UVD_VCPU_CNTL_CLK_EN, UVD_VCPU_CNTL_PRB_TIMEOUT_VAL, UVD_VCPU_NONCACHE_OFFSET0,
    UVD_VCPU_NONCACHE_SIZE0, VCN_AON_IP_ADDRESS, VCN_AON_SOC_ADDRESS, VCN_ENC_CMD_END,
    VCN_ENC_CMD_NO_OP, VCN_RB_ENABLE, VCN_RB_ENABLE_RB1_EN, VCN_RB1_DB_CTRL, VCN_RB1_DB_CTRL_EN,
    VCN_RB1_DB_CTRL_OFFSET, VCN_VID_IP_ADDRESS, VCN_VID_SOC_ADDRESS,
};

const CONTEXT_AT: u64 = AMDGPU_VCN_STACK_SIZE as u64;
const SHARED_AT: u64 = CONTEXT_AT + AMDGPU_VCN_CONTEXT_SIZE as u64;
const SHARED_BYTES: u64 = FW_SHARED_SIZE.next_multiple_of(PAGE_SIZE);
const RING_AT: u64 = SHARED_AT + SHARED_BYTES;
const RING_WORDS: u32 = (PAGE_SIZE / 4) as u32;

/// The ring's pointers have no bits below this many words, so every
/// submission is padded to it.
const SUBMIT_WORDS: u32 = 1 << UVD_RB_WPTR_RB_WPTR.shift();

const START_REGS: usize = 23;

const DOORBELL: u32 = VCN_DOORBELLS + 2;

const TIMEOUT_MS: u32 = 1000;

pub(crate) struct Vcn {
    block: VramBlock,
    wptr: u32,
}

/// A register's word as the ram the psp loads names it.
fn within(ips: &IpTable, reg: Reg) -> Result<u32, Error> {
    let addr = ips.reg_offset(UVD_HWID, reg)?.dword() << 2;
    let window =
        |soc: u32, len: u32, ip: u32| (soc..soc + len).contains(&addr).then(|| addr - soc + ip);
    window(VCN_VID_SOC_ADDRESS, 0x2600, VCN_VID_IP_ADDRESS)
        .or_else(|| window(VCN_AON_SOC_ADDRESS, 0x600, VCN_AON_IP_ADDRESS))
        .map(|byte| byte >> 2)
        .ok_or(ErrorKind::UnsupportedHardware.at(
            "video register in the block's windows",
            addr,
            0u8,
        ))
}

impl Vcn {
    pub(crate) fn start<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        psp: &mut PspContext,
        smu: &mut SmuState,
        vram: &mut BlockAllocator,
        gb_addr_config: u32,
    ) -> Result<Self, Error> {
        let block = vram.alloc_block()?;
        p.vram_zero(block.at(0), (RING_AT + PAGE_SIZE) as usize);
        p.vram_write32(
            block.at(SHARED_AT + FW_SHARED_PRESENT_FLAG_0),
            AMDGPU_FW_SHARED_FLAG_0_UNIFIED_QUEUE | AMDGPU_VCN_SMU_DPM_INTERFACE_FLAG,
        );
        p.vram_write_bytes(block.at(SHARED_AT + FW_SHARED_SQ_IS_ENABLED), &[1]);
        smu.send_msg(p, ips, PPSMC_MSG_POWERUPVCN, Some(0))?;
        let started = Self::start_powered(p, ips, gmc, psp, block, gb_addr_config);
        if started.is_err() {
            Self::stop(p, ips, smu).ok();
            vram.free_block(block);
        }
        started
    }

    pub(crate) fn stop<P: Platform>(p: &P, ips: &IpTable, smu: &mut SmuState) -> Result<(), Error> {
        let power = ips.reg_offset(UVD_HWID, UVD_POWER_STATUS)?;
        wreg32(
            p,
            power,
            rreg32(p, power) & !UVD_POWER_STATUS_UVD_PG_MODE.mask(),
        );
        smu.send_msg(p, ips, PPSMC_MSG_POWERDOWNVCN, Some(0))
            .map(|_| ())
    }

    fn start_powered<P: Platform>(
        p: &P,
        ips: &IpTable,
        gmc: &GmcConfig,
        psp: &mut PspContext,
        block: VramBlock,
        gb_addr_config: u32,
    ) -> Result<Self, Error> {
        let reg = |r: Reg| ips.reg_offset(UVD_HWID, r);
        let mc = |at: u64| gmc.vram_to_mc(block.offset() + at);
        let power = reg(UVD_POWER_STATUS)?;
        wreg32(
            p,
            power,
            field_set(rreg32(p, power), UVD_POWER_STATUS_UVD_POWER_STATUS, 1),
        );
        wreg32(
            p,
            power,
            rreg32(p, power)
                | UVD_POWER_STATUS_UVD_PG_MODE.mask()
                | UVD_POWER_STATUS_UVD_PG_EN.mask(),
        );

        let vcpu = field_set(0, UVD_VCPU_CNTL_PRB_TIMEOUT_VAL, 0xff) | UVD_VCPU_CNTL_CLK_EN.mask();
        let (context, shared) = (mc(CONTEXT_AT), mc(SHARED_AT));
        // The host cannot write these registers itself: only the psp can.
        let regs: [(Reg, u32); START_REGS] = [
            (UVD_VCPU_CNTL, vcpu | UVD_VCPU_CNTL_BLK_RST.mask()),
            (UVD_MASTINT_EN, 0),
            (
                UVD_LMI_CTRL,
                UVD_LMI_CTRL_WRITE_CLEAN_TIMER_EN.mask()
                    | UVD_LMI_CTRL_REQ_MODE.mask()
                    | UVD_LMI_CTRL_CRC_RESET.mask()
                    | UVD_LMI_CTRL_MASK_MC_URGENT.mask()
                    | UVD_LMI_CTRL_DATA_COHERENCY_EN.mask()
                    | UVD_LMI_CTRL_VCPU_DATA_COHERENCY_EN.mask()
                    | field_set(0, UVD_LMI_CTRL_WRITE_CLEAN_TIMER, 8)
                    | 0x0010_0000,
            ),
            (UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW, 0),
            (UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH, 0),
            (UVD_VCPU_CACHE_OFFSET0, 0),
            (UVD_VCPU_CACHE_SIZE0, 0),
            (UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW, 0),
            (UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH, 0),
            (UVD_VCPU_CACHE_OFFSET1, 0),
            (UVD_VCPU_CACHE_SIZE1, AMDGPU_VCN_STACK_SIZE),
            (UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW, context as u32),
            (UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH, (context >> 32) as u32),
            (UVD_VCPU_CACHE_OFFSET2, 0),
            (UVD_VCPU_CACHE_SIZE2, AMDGPU_VCN_CONTEXT_SIZE),
            (UVD_LMI_VCPU_NC0_64BIT_BAR_LOW, shared as u32),
            (UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH, (shared >> 32) as u32),
            (UVD_VCPU_NONCACHE_OFFSET0, 0),
            (UVD_VCPU_NONCACHE_SIZE0, SHARED_BYTES as u32),
            (UVD_GFX10_ADDR_CONFIG, gb_addr_config),
            (UVD_VCPU_CNTL, vcpu),
            (
                UVD_LMI_CTRL2,
                field_set(0, UVD_LMI_CTRL2_RE_OFLD_MIF_WR_REQ_NUM, 0x1f),
            ),
            (UVD_MASTINT_EN, UVD_MASTINT_EN_VCPU_EN.mask()),
        ];
        let mut sram = [0u8; START_REGS * 8];
        for (pair, (r, value)) in sram.as_chunks_mut::<8>().0.iter_mut().zip(regs) {
            pair[..4].copy_from_slice(&within(ips, r)?.to_le_bytes());
            pair[4..].copy_from_slice(&value.to_le_bytes());
        }
        psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_VCN0_RAM, &sram)?;

        let ring = mc(RING_AT);
        wreg32(p, reg(UVD_RB_BASE_LO)?, ring as u32);
        wreg32(p, reg(UVD_RB_BASE_HI)?, (ring >> 32) as u32);
        wreg32(p, reg(UVD_RB_SIZE)?, RING_WORDS);
        let (enable, mode) = (
            reg(VCN_RB_ENABLE)?,
            block.at(SHARED_AT + FW_SHARED_SQ_QUEUE_MODE),
        );
        wreg32(p, enable, rreg32(p, enable) & !VCN_RB_ENABLE_RB1_EN.mask());
        p.vram_write_bytes(mode, &[FW_QUEUE_RING_RESET as u8]);
        wreg32(p, reg(UVD_RB_RPTR)?, 0);
        wreg32(p, reg(UVD_RB_WPTR)?, 0);
        wreg32(p, enable, rreg32(p, enable) | VCN_RB_ENABLE_RB1_EN.mask());
        p.vram_write_bytes(mode, &[0]);
        flush_hdp(p, ips)?;
        route_vcn_doorbells(p, ips)?;
        wreg32(
            p,
            reg(VCN_RB1_DB_CTRL)?,
            field_set(0, VCN_RB1_DB_CTRL_OFFSET, DOORBELL) | VCN_RB1_DB_CTRL_EN.mask(),
        );
        Ok(Self { block, wptr: 0 })
    }

    pub(crate) fn idle<P: Platform>(&mut self, p: &P, ips: &IpTable) -> Result<(), Error> {
        for i in 0..SUBMIT_WORDS {
            p.vram_write32(
                self.block.at(RING_AT + u64::from(self.wptr + i) * 4),
                if i == 0 {
                    VCN_ENC_CMD_END
                } else {
                    VCN_ENC_CMD_NO_OP
                },
            );
        }
        flush_hdp(p, ips)?;
        self.wptr = (self.wptr + SUBMIT_WORDS) % RING_WORDS;
        ring_doorbell32(p, DOORBELL, self.wptr);
        let rptr = ips.reg_offset(UVD_HWID, UVD_RB_RPTR)?;
        for _ in 0..TIMEOUT_MS {
            if rreg32(p, rptr) == self.wptr {
                return Ok(());
            }
            p.sleep_ms(1);
        }
        Err(ErrorKind::QueueTimeout
            .at("video ring read to", self.wptr, rreg32(p, rptr))
            .want(self.wptr))
    }
}
