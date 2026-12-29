//! The instance the card's rom starts speaks undocumented commands from an
//! inbox of its own, so it is halted and held in reset, as amdgpu does
//! (`dm_dmub_hw_init`), and the psp places linux's image.

use super::super::bus::Bus;
use super::super::error::{Error, ErrorKind};
use super::super::fw::MicroImage;
use super::super::gmc::v12_0::GmcConfig;
use super::super::le::Le;
use super::super::ledger::Wait;
use super::super::mem::{BLOCK_SIZE, VramBlock};
use super::super::nbif::v6_3_1::flush_hdp;
use super::super::platform::{LogLevel, Platform, rreg32};
use super::super::psp::gfx_if_defs::GFX_FW_TYPE_DMUB;
use super::super::psp::v14_0::PspContext;
use super::super::reg::Reg;
use super::super::step;
use super::micro_defs::{
    CMD_HEADER_PAYLOAD_BYTES, CMD_HEADER_RET_STATUS, CMD_HEADER_SIZE, CMD_HEADER_TYPE,
    DMUB_CMD__QUERY_FEATURE_CAPS, DMUB_CW3_BASE, DMUB_CW4_BASE, DMUB_CW5_BASE, DMUB_CW6_BASE,
    DMUB_FW_BOOT_STATUS_BIT_DAL_FIRMWARE, DMUB_FW_BOOT_STATUS_BIT_MAILBOX_READY,
    DMUB_GPINT__GET_FW_VERSION, DMUB_GPINT__STOP_FW, DMUB_GPINT__STOP_FW_RESPONSE,
    DMUB_RB_CMD_SIZE, DMUB_RB_SIZE, DMUB_REGION5_BASE, DMUB_WINDOW_2_BSS_DATA, DMUB_WINDOW_3_VBIOS,
    DMUB_WINDOW_4_MAILBOX, DMUB_WINDOW_5_TRACEBUFF, DMUB_WINDOW_6_FW_STATE, FEATURE_CAPS_SIZE,
    GPINT_COMMAND_CODE, GPINT_STATUS, TRACE_BUFFER_ENTRY_OFFSET,
};
use super::v4_1_0::split;
use super::v4_1_0_regs as r;

// Discovery calls this block 4.1.0; Linux names its firmware 4.0.1 (`amdgpu_discovery.c`).
pub(crate) const FIRMWARE: &str = "dcn_4_0_1_dmcub.bin";

pub(crate) type Command = [u8; DMUB_RB_CMD_SIZE as usize];

const WINDOWS: u8 = r::DMCUB_REGION3_CW0_TOP_ADDRESS.instances();
const _: () = assert!(WINDOWS == r::DMCUB_REGION3_CW0_OFFSET.instances());

const SPAN_START: u64 = 256;
const SPAN_WHOLE: u64 = 64;

const UP: u32 = DMUB_FW_BOOT_STATUS_BIT_DAL_FIRMWARE | DMUB_FW_BOOT_STATUS_BIT_MAILBOX_READY;

const BOOT_US: u32 = 100_000;
const HALT_US: u32 = 1_000_000;
const ANSWER_US: u32 = 100_000;
const POLL_US: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub version: u32,
    pub boot_status: u32,
    pub caps: [u8; FEATURE_CAPS_SIZE],
}

pub(crate) struct Micro {
    block: VramBlock,
    inbox: u64,
    wptr: u32,
}

fn request(code: u32) -> u32 {
    GPINT_COMMAND_CODE.set(GPINT_STATUS.set(0, 1), code)
}

async fn wait<P: Platform>(
    regs: Bus<'_, P>,
    what: &'static str,
    (reg, mask): (Reg, u32),
    want: u32,
    budget_us: u32,
) -> Result<(), Error> {
    let at = regs.at(reg)?;
    let read = || rreg32(regs.p, at) & mask;
    match step::until(regs.p, Wait::Micro, (POLL_US, budget_us), read, |got| {
        got == want
    })
    .await
    {
        Ok(_) => Ok(()),
        Err(read) => Err(ErrorKind::DisplayTimeout
            .at(what, at.dword(), read)
            .want(want)),
    }
}

impl Micro {
    pub(crate) async fn start<P: Platform>(
        regs: Bus<'_, P>,
        gmc: &GmcConfig,
        psp: &mut PspContext,
        block: VramBlock,
        image: &MicroImage<'_>,
        vbios: &[u8],
    ) -> Result<Self, Error> {
        let Bus { p, ips, .. } = regs;
        Self::stop(regs).await?;
        psp.load_ip_fw(p, ips, gmc, GFX_FW_TYPE_DMUB, image.code)
            .await?;

        let align = |n: u64, step: u64| n.saturating_add(step - 1) & !(step - 1);
        let mut end = 0u64;
        let mut span = |bytes: u64| {
            let at = align(end, SPAN_START);
            end = at.saturating_add(align(bytes, SPAN_WHOLE));
            (at, end.saturating_sub(at) as u32)
        };
        let (vbios_at, vbios_bytes) = span(vbios.len() as u64);
        let (mailbox_at, mailbox_bytes) = span(u64::from(2 * DMUB_RB_SIZE));
        let (trace_at, trace_bytes) = span(image.trace_bytes.into());
        let (state_at, state_bytes) = span(image.state_bytes.into());
        let (shared_at, shared_bytes) = span(image.shared_bytes.into());
        if end > BLOCK_SIZE || trace_bytes <= TRACE_BUFFER_ENTRY_OFFSET || shared_bytes == 0 {
            return Err(ErrorKind::FirmwareMalformed
                .at("memory the microcontroller wants", trace_bytes, end)
                .want(BLOCK_SIZE));
        }
        p.vram_zero(block.at(0), end as usize);
        p.vram_write_bytes(block.at(vbios_at), vbios);
        flush_hdp(p, ips)?;

        let mc = |at: u64| split(gmc.vram_to_mc(block.offset().wrapping_add(at)));
        let window = |n: u8, base: u32, at: u64, bytes: u32| {
            let [lo, hi] = mc(at);
            let top = r::DMCUB_REGION3_CW0_TOP_ADDRESS_DMCUB_REGION3_CW0_TOP_ADDRESS;
            let enable = r::DMCUB_REGION3_CW0_TOP_ADDRESS_DMCUB_REGION3_CW0_ENABLE;
            regs.nth(n).set(&[
                (r::DMCUB_REGION3_CW0_OFFSET.whole(), lo),
                (r::DMCUB_REGION3_CW0_OFFSET_HIGH.whole(), hi),
                (r::DMCUB_REGION3_CW0_BASE_ADDRESS.whole(), base),
                (top, base.wrapping_add(bytes)),
                (enable, 1),
            ])
        };
        window(DMUB_WINDOW_3_VBIOS, DMUB_CW3_BASE, vbios_at, vbios_bytes)?;
        window(
            DMUB_WINDOW_4_MAILBOX,
            DMUB_CW4_BASE,
            mailbox_at,
            mailbox_bytes,
        )?;
        window(
            DMUB_WINDOW_5_TRACEBUFF,
            DMUB_CW5_BASE,
            trace_at,
            trace_bytes,
        )?;
        window(DMUB_WINDOW_6_FW_STATE, DMUB_CW6_BASE, state_at, state_bytes)?;
        let [lo, hi] = mc(trace_at);
        regs.set(&[
            (r::DMCUB_REGION5_OFFSET.whole(), lo),
            (r::DMCUB_REGION5_OFFSET_HIGH.whole(), hi),
            (
                r::DMCUB_REGION5_TOP_ADDRESS_DMCUB_REGION5_TOP_ADDRESS,
                trace_bytes.saturating_sub(1),
            ),
            (r::DMCUB_REGION5_TOP_ADDRESS_DMCUB_REGION5_ENABLE, 1),
        ])?;
        let [lo, hi] = mc(shared_at);
        regs.set(&[
            (r::DMCUB_REGION6_OFFSET.whole(), lo),
            (r::DMCUB_REGION6_OFFSET_HIGH.whole(), hi),
            (
                r::DMCUB_REGION6_TOP_ADDRESS_DMCUB_REGION6_TOP_ADDRESS,
                shared_bytes.saturating_sub(1),
            ),
            (r::DMCUB_REGION6_TOP_ADDRESS_DMCUB_REGION6_ENABLE, 1),
        ])?;
        let trace_entries = DMUB_REGION5_BASE + TRACE_BUFFER_ENTRY_OFFSET;
        regs.set(&[
            (r::DMCUB_OUTBOX0_BASE_ADDRESS.whole(), trace_entries),
            (
                r::DMCUB_OUTBOX0_SIZE.whole(),
                trace_bytes.saturating_sub(TRACE_BUFFER_ENTRY_OFFSET),
            ),
            (r::DMCUB_INBOX1_BASE_ADDRESS.whole(), DMUB_CW4_BASE),
            (r::DMCUB_INBOX1_SIZE.whole(), DMUB_RB_SIZE),
            (
                r::DMCUB_OUTBOX1_BASE_ADDRESS.whole(),
                DMUB_CW4_BASE + DMUB_RB_SIZE,
            ),
            (r::DMCUB_OUTBOX1_SIZE.whole(), DMUB_RB_SIZE),
            (r::DMCUB_SCRATCH14.whole(), 0),
            (r::DMCUB_SCRATCH15.whole(), 0),
        ])?;
        regs.update(&[
            (r::MMHUBBUB_SOFT_RESET_DMUIF_SOFT_RESET, 0),
            (r::DMCUB_CNTL_DMCUB_ENABLE, 1),
            (r::DMCUB_CNTL_DMCUB_TRACEPORT_EN, 1),
            (r::DMCUB_CNTL2_DMCUB_SOFT_RESET, 0),
        ])?;

        let stands = || Self::stands(regs);
        let (Ok(up) | Err(up)) = step::until(p, Wait::Micro, (POLL_US, BOOT_US), stands, |up| {
            up != Ok(false)
        })
        .await;
        if !up? {
            return Err(ErrorKind::DisplayTimeout
                .at(
                    "microcontroller boot status",
                    regs.at(r::DMCUB_SCRATCH0)?.dword(),
                    regs.read(r::DMCUB_SCRATCH0)?,
                )
                .want(UP));
        }
        let micro = Self {
            block,
            inbox: mailbox_at,
            wptr: 0,
        };
        let runs = micro.call(regs, DMUB_GPINT__GET_FW_VERSION).await?;
        if runs != image.version {
            return Err(ErrorKind::Unsupported
                .at("microcontroller firmware version", 0u8, runs)
                .want(image.version));
        }
        Ok(micro)
    }

    pub(crate) fn stands<P: Platform>(regs: Bus<'_, P>) -> Result<bool, Error> {
        let on = regs.on(r::DMCUB_CNTL_DMCUB_ENABLE)?;
        let held = regs.on(r::DMCUB_CNTL2_DMCUB_SOFT_RESET)?;
        Ok(on && !held && regs.read(r::DMCUB_SCRATCH0)? & UP == UP)
    }

    pub(crate) const fn block(&self) -> VramBlock {
        self.block
    }

    pub(crate) async fn stop<P: Platform>(regs: Bus<'_, P>) -> Result<(), Error> {
        let on = regs.on(r::DMCUB_CNTL_DMCUB_ENABLE)?;
        let held = regs.on(r::DMCUB_CNTL2_DMCUB_SOFT_RESET)?;
        if on && !held {
            regs.write(r::DMCUB_GPINT_DATAIN1, request(DMUB_GPINT__STOP_FW))?;
            let idle = r::DMCUB_CNTL_DMCUB_PWAIT_MODE_STATUS.mask();
            let halted = wait(
                regs,
                "microcontroller halted",
                (r::DMCUB_SCRATCH7, u32::MAX),
                DMUB_GPINT__STOP_FW_RESPONSE,
                HALT_US,
            )
            .await;
            let halted = match halted {
                Ok(()) => {
                    wait(
                        regs,
                        "microcontroller idle",
                        (r::DMCUB_CNTL, idle),
                        idle,
                        HALT_US,
                    )
                    .await
                }
                Err(e) => Err(e),
            };
            if let Err(e) = halted {
                regs.p.log(
                    LogLevel::Warn,
                    format_args!("the display microcontroller is reset as it runs: {e}"),
                );
            }
        }
        if on {
            regs.update(&[(r::DMCUB_CNTL2_DMCUB_SOFT_RESET, 1)])?;
            step::pause_us(regs.p, 1).await;
            regs.update(&[(r::DMCUB_CNTL_DMCUB_ENABLE, 0)])?;
        }
        // PSP owns windows 0 and 1.
        for n in DMUB_WINDOW_2_BSS_DATA..WINDOWS {
            let enable = r::DMCUB_REGION3_CW0_TOP_ADDRESS_DMCUB_REGION3_CW0_ENABLE;
            regs.nth(n).update(&[(enable, 0)])?;
        }
        for reg in [
            r::DMCUB_INBOX1_RPTR,
            r::DMCUB_INBOX1_WPTR,
            r::DMCUB_OUTBOX1_RPTR,
            r::DMCUB_OUTBOX1_WPTR,
            r::DMCUB_OUTBOX0_RPTR,
            r::DMCUB_OUTBOX0_WPTR,
            r::DMCUB_SCRATCH0,
            r::DMCUB_GPINT_DATAIN1,
        ] {
            regs.write(reg, 0)?;
        }
        Ok(())
    }

    async fn call<P: Platform>(&self, regs: Bus<'_, P>, code: u32) -> Result<u32, Error> {
        let asked = request(code);
        regs.write(r::DMCUB_GPINT_DATAIN1, asked)?;
        wait(
            regs,
            "microcontroller side channel answered",
            (r::DMCUB_GPINT_DATAIN1, u32::MAX),
            GPINT_STATUS.set(asked, 0),
            ANSWER_US,
        )
        .await?;
        regs.read(r::DMCUB_SCRATCH7)
    }

    pub(crate) async fn send<P: Platform>(
        &mut self,
        regs: Bus<'_, P>,
        command: &Command,
    ) -> Result<(), Error> {
        let read = regs.read(r::DMCUB_INBOX1_RPTR)?;
        if read != self.wptr {
            return Err(ErrorKind::DisplayTimeout
                .at("microcontroller inbox read out", self.wptr, read)
                .want(self.wptr));
        }
        regs.p.vram_write_bytes(
            self.block.at(self.inbox.wrapping_add(u64::from(self.wptr))),
            command,
        );
        flush_hdp(regs.p, regs.ips)?;
        self.wptr = self.wptr.wrapping_add(DMUB_RB_CMD_SIZE) % DMUB_RB_SIZE;
        regs.write(r::DMCUB_INBOX1_WPTR, self.wptr)?;
        wait(
            regs,
            "microcontroller inbox read out",
            (r::DMCUB_INBOX1_RPTR, u32::MAX),
            self.wptr,
            ANSWER_US,
        )
        .await
    }

    pub(crate) async fn ask<P: Platform>(
        &mut self,
        regs: Bus<'_, P>,
        command: &Command,
    ) -> Result<Command, Error> {
        let entry = self.block.at(self.inbox.wrapping_add(u64::from(self.wptr)));
        self.send(regs, command).await?;
        let mut answer = [0; DMUB_RB_CMD_SIZE as usize];
        regs.p.vram_read_bytes(entry, &mut answer);
        Ok(answer)
    }

    pub(crate) async fn probe<P: Platform>(&mut self, regs: Bus<'_, P>) -> Result<Probe, Error> {
        let version = self.call(regs, DMUB_GPINT__GET_FW_VERSION).await?;
        let boot_status = regs.read(r::DMCUB_SCRATCH0)?;

        let header = CMD_HEADER_TYPE.set(0, DMUB_CMD__QUERY_FEATURE_CAPS);
        let header = CMD_HEADER_PAYLOAD_BYTES.set(header, FEATURE_CAPS_SIZE as u32);
        let mut command = [0; DMUB_RB_CMD_SIZE as usize];
        let (head, _) = command.split_at_mut(CMD_HEADER_SIZE);
        head.copy_from_slice(&CMD_HEADER_RET_STATUS.set(header, 1).to_le_bytes());
        let answer = self.ask(regs, &command).await?;
        // Firmware clears `RET_STATUS` when it writes the reply.
        let answer = Le::new(&answer, ErrorKind::Unsupported);
        let answered = answer.u32(0)?;
        if answered != header {
            return Err(answer
                .fail("microcontroller's answer to what it can do", 0, answered)
                .want(header));
        }
        let mut caps = [0; FEATURE_CAPS_SIZE];
        caps.copy_from_slice(answer.bytes(CMD_HEADER_SIZE, FEATURE_CAPS_SIZE)?);
        Ok(Probe {
            version,
            boot_status,
            caps,
        })
    }
}
