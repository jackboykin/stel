use std::vec;
use std::vec::Vec;

use super::dcn::micro_defs::{
    DMUB_CMD__QUERY_FEATURE_CAPS, DMUB_GPINT__STOP_FW, DMUB_RB_CMD_SIZE, DMUB_RB_SIZE,
};
use super::dcn::v4_1_0::{Plug, Scan, Seen};
use super::dcn::v4_1_0_regs as dcn;
use super::dcn::v4_1_0_regs::{DCN_1_0__SRCID__DC_HPD1_INT, DCN_1_0__SRCID__HUBP0_FLIP_INTERRUPT};
use super::device::{CURSOR_SIDE, CursorAt, Device, Found, Work, handoff_record};
use super::discovery::parse_discovery_binary;
use super::discovery_defs::{DMU_HWID, GC_HWID, MMHUB_HWID, MP0_HWID, MP1_HWID, NBIF_HWID};
use super::dp::edid::{self, BLOCK};
use super::edid::Mode;
use super::error::{Error, ErrorKind};
use super::fw::MicroImage;
use super::fw_defs::{DMCUB_HDR_V1_0_BSS_DATA_BYTES, KICKER_DEVICES, PSP_FOOTER_BYTES_256};
use super::gmc::v12_0::GmcConfig;
use super::iface::{Blocks, Engine, IndirectBuffer, Interface, Local, Memory};
use super::ih::v7_0::{IrqEvent, IrqHandler, PlatformIrqIo};
use super::ih::v7_0_regs::SOC15_IH_CLIENTID_DCE;
use super::mem::{BLOCK_SIZE, BlockAllocator, PAGES_PER_BLOCK, PageCarver, VramBlock};
use super::mes::v12_api_defs::{
    MES_SCH_API_ADD_QUEUE, MES_SCH_API_INV_TLBS, MES_SCH_API_QUERY_SCHEDULER_STATUS,
    MES_SCH_API_REMOVE_QUEUE, MES_SCH_API_RESUME, MES_SCH_API_SET_HW_RSRC,
    MES_SCH_API_SET_HW_RSRC_1, MES_SCH_API_SUSPEND,
};
use super::mock::sink::Sink;
use super::mock::{
    MICRO_CAPS, MICRO_VERSION, MOCK_FB_OFFSET, MOCK_VRAM_BYTES, MockPlatform, NAVI48_DISCOVERY,
    What, Which, vram_at,
};
use super::platform::{Bar, Platform, block, rreg32, wreg32};
use super::pm4::{GFX_RING_BYTES, HANG_MS, Pm4Builder, Ring};
use super::props::{Axis, ConnectorKind, DeviceProps, FORMATS, IpVersion, Pixels, Scanout, Timing};
use super::psp::gfx_if_defs::{
    GFX_CMD_ID_LOAD_IP_FW, GFX_FW_TYPE_CP_MES, GFX_FW_TYPE_CP_MES_KIQ, GFX_FW_TYPE_DMUB,
    GFX_FW_TYPE_IMU_D, GFX_FW_TYPE_IMU_I, GFX_FW_TYPE_MES_KIQ_STACK, GFX_FW_TYPE_MES_STACK,
    GFX_FW_TYPE_REG_LIST, GFX_FW_TYPE_RLC_DRAM_BOOT, GFX_FW_TYPE_RLC_G, GFX_FW_TYPE_RLC_IRAM,
    GFX_FW_TYPE_RLC_RESTORE_LIST_GPM_MEM, GFX_FW_TYPE_RLC_RESTORE_LIST_SRM_MEM,
    GFX_FW_TYPE_RS64_ME, GFX_FW_TYPE_RS64_ME_P0_STACK, GFX_FW_TYPE_RS64_MEC,
    GFX_FW_TYPE_RS64_MEC_P0_STACK, GFX_FW_TYPE_RS64_MEC_P1_STACK, GFX_FW_TYPE_RS64_PFP,
    GFX_FW_TYPE_RS64_PFP_P0_STACK, GFX_FW_TYPE_SDMA_UCODE_TH0, GFX_FW_TYPE_SMU, GFX_FW_TYPE_VCN,
    GFX_FW_TYPE_VCN0_RAM, MBOX_STATUS_MASK, PSP_BL__LOAD_SYSDRV,
};
use super::psp::v14_0_regs::MPASP_SMN_C2PMSG_69;
use super::smu::v14_0_2::DALSMC_MSG_SET_HARD_MIN_BY_FREQ;
use super::smu::v14_0_2_defs::{
    PPCLK_DISPCLK, PPCLK_DPPCLK, PPSMC_MSG_POWERDOWNVCN, PPSMC_MSG_POWERUPVCN,
};
use super::vcn::messages::{framed, write_memory};
use super::vcn::messages_defs as msg;
use super::vcn::v5_0_0::VIDEO_IDLE_MS;
use super::vm::{AddressSpace, BusRun, MemType, PagePerms, USER_VA_BASE, VA_WINDOW_BYTES};
use super::vm_defs::{
    AMDGPU_PDE_PTE_GFX12, AMDGPU_PTE_EXECUTABLE, AMDGPU_PTE_READABLE, AMDGPU_PTE_VALID,
    AMDGPU_PTE_WRITEABLE, MTYPE_NC, MTYPE_UC,
};

/// navi 48's table parses to what amdgpu's sysfs `ip_discovery` and
/// the rx 9070 xt's published 64 compute units say it holds.
#[test]
fn discovery_reads_the_cards_own_table() {
    let mut props = DeviceProps::new();
    parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");

    let ip = |hw_id| props.ips.find(hw_id, 0).expect("ip block present");
    let bases = |hw_id| {
        let e = ip(hw_id);
        e.bases[..e.num_bases as usize].to_vec()
    };
    assert_eq!(ip(GC_HWID).version, IpVersion::new(12, 0, 1));
    assert_eq!(ip(MP0_HWID).version, IpVersion::new(14, 0, 3));
    assert_eq!(ip(MP1_HWID).version, IpVersion::new(14, 0, 3));
    assert_eq!(ip(NBIF_HWID).version, IpVersion::new(6, 3, 1));
    assert_eq!(bases(GC_HWID), [0x1260, 0xa000, 0x1c000, 0x2402c00]);
    assert_eq!(bases(MMHUB_HWID), [0x1a000, 0x2408800]);
    assert_eq!(
        bases(NBIF_HWID),
        [0, 0x14, 0xd20, 0x10400, 0x241b000, 0x4040000]
    );
    assert_eq!(&bases(MP1_HWID)[..3], [0x16000, 0x16200, 0x1ce00]);

    assert_eq!(props.gc.num_shader_engines, 4);
    assert_eq!(props.gc.num_shader_arrays_per_se, 2);
    assert_eq!(props.gc.num_cu_total, 64);
    assert_eq!(props.gc.wave_size, 32);
}

#[test]
fn discovery_refuses_a_corrupt_table() {
    let mut bin = NAVI48_DISCOVERY.to_vec();
    bin[0x100] ^= 1;
    let err = parse_discovery_binary(&bin, &mut DeviceProps::new()).unwrap_err();
    assert_eq!((err.kind, err.at), (ErrorKind::DiscoveryChecksum, 10));
}

#[test]
fn vram_bitmap_reservations_exhaustion_and_carver_reclaim() {
    let mut vram = BlockAllocator::new();
    vram.init(16 * BLOCK_SIZE).unwrap();
    assert_eq!(vram.free_blocks(), 16);

    vram.reserve_range(0, 3 * 1024 * 1024);
    vram.reserve_range(14 * BLOCK_SIZE, 2 * BLOCK_SIZE);
    assert_eq!(vram.free_blocks(), 12);
    assert!(vram.is_used(0) && vram.is_used(1) && !vram.is_used(2));
    assert!(vram.is_used(14) && vram.is_used(15));

    let mut carver = PageCarver::new();
    let pages: std::vec::Vec<_> = (0..PAGES_PER_BLOCK + 1)
        .map(|_| carver.alloc_page(&mut vram).unwrap())
        .collect();
    assert_eq!(vram.free_blocks(), 10);
    // A page freed, even twice, is one page free, and the next handed out.
    carver.free_page(&mut vram, pages[70]);
    carver.free_page(&mut vram, pages[70]);
    assert_eq!(carver.alloc_page(&mut vram).unwrap(), pages[70]);
    // The second block returns with its only page, the first with its last.
    carver.free_page(&mut vram, pages[PAGES_PER_BLOCK]);
    assert_eq!(vram.free_blocks(), 11);
    for &page in &pages[1..PAGES_PER_BLOCK] {
        carver.free_page(&mut vram, page);
    }
    assert_eq!(vram.free_blocks(), 11);
    carver.free_page(&mut vram, pages[0]);
    assert_eq!(vram.free_blocks(), 12);

    let mut held = vec![];
    for _ in 0..12 {
        held.push(vram.alloc_block().unwrap());
    }
    assert_eq!(
        vram.alloc_block().map_err(|e| e.kind),
        Err(ErrorKind::OutOfVram)
    );
    for b in held {
        vram.free_block(b);
    }
    assert_eq!(vram.free_blocks(), 12);
}

#[test]
fn the_carver_gives_every_page_asked_for_or_none() {
    let mut vram = BlockAllocator::new();
    vram.init(BLOCK_SIZE).unwrap();
    let mut carver = PageCarver::new();
    for _ in 0..PAGES_PER_BLOCK - 2 {
        carver.alloc_page(&mut vram).unwrap();
    }
    // Two pages are left and no block: three cannot be had, and the two
    // are there for whoever asks next.
    let three = carver.alloc_pages::<3>(&mut vram);
    assert_eq!(three.map_err(|e| e.kind), Err(ErrorKind::OutOfVram));
    let [a, b] = carver.alloc_pages(&mut vram).unwrap();
    assert_ne!(a, b);
    let none = carver.alloc_page(&mut vram);
    assert_eq!(none.map_err(|e| e.kind), Err(ErrorKind::OutOfVram));
}

#[test]
fn what_the_carver_promised_no_other_gets() {
    let mut vram = BlockAllocator::new();
    vram.init(3 * BLOCK_SIZE).unwrap();
    let mut carver = PageCarver::new();
    let first = carver.alloc_page(&mut vram).unwrap();
    let count = PAGES_PER_BLOCK + 7;
    carver.promise(&mut vram, count).unwrap();
    carver.free_page(&mut vram, first);
    assert_eq!(vram.free_blocks(), 1);

    let mut others = Vec::new();
    while let Ok(page) = carver.alloc_page(&mut vram) {
        others.push(page);
    }
    assert_eq!(others.len(), 3 * PAGES_PER_BLOCK - count);
    let promised: Vec<_> = (0..count).map(|_| carver.take().unwrap()).collect();

    for page in others.into_iter().chain(promised) {
        carver.free_page(&mut vram, page);
    }
    assert_eq!(vram.free_blocks(), 3);
}

#[test]
fn a_block_carved_for_a_promise_kept_from_another_goes_back() {
    let mut vram = BlockAllocator::new();
    vram.init(2 * BLOCK_SIZE).unwrap();
    let mut carver = PageCarver::new();
    let pages: Vec<_> = (0..PAGES_PER_BLOCK)
        .map(|_| carver.alloc_page(&mut vram).unwrap())
        .collect();
    carver.promise(&mut vram, 1).unwrap();
    carver.free_page(&mut vram, pages[0]);
    let taken = carver.take().unwrap();
    carver.free_page(&mut vram, taken);
    assert_eq!(vram.free_blocks(), 1);
}

#[test]
fn gfx12_page_tables_map_2mib_huge_pdes_and_reject_conflicts() {
    let p = MockPlatform::new(false, false);
    let mut vram = BlockAllocator::new();
    vram.init(MOCK_VRAM_BYTES as u64).unwrap();
    vram.reserve_range(0, BLOCK_SIZE);
    let mut carver = PageCarver::new();

    let gmc = GmcConfig {
        fb_offset: MOCK_FB_OFFSET,
        vram_size: MOCK_VRAM_BYTES as u64,
        ..Default::default()
    };
    let mut space = AddressSpace::init(&p, &gmc, &mut vram, &mut carver, 7).unwrap();
    let b0 = vram.alloc_block().unwrap();
    let b1 = vram.alloc_block().unwrap();
    let va = space.reserve_va(2).unwrap();

    let mut props = DeviceProps::new();
    parse_discovery_binary(NAVI48_DISCOVERY, &mut props).unwrap();
    let hdp = super::nbif::v6_3_1::Hdp::find(&props.ips).unwrap();
    space
        .ensure_tables(&p, &mut vram, &mut carver, hdp, va, 2)
        .unwrap();
    space.map_block(&p, va, b0, MemType::Uc).unwrap();
    space
        .map_block(&p, va + BLOCK_SIZE, b1, MemType::Uc)
        .unwrap();

    let pde0 = space.read_pdb0_entry(&p, va).unwrap().unwrap();
    let pde1 = space.read_pdb0_entry(&p, va + BLOCK_SIZE).unwrap().unwrap();

    let expected_flags = AMDGPU_PDE_PTE_GFX12
        | AMDGPU_PTE_VALID
        | AMDGPU_PTE_READABLE
        | AMDGPU_PTE_WRITEABLE
        | AMDGPU_PTE_EXECUTABLE
        | (MTYPE_UC << 54)
        // 2 MiB is 4 KiB << 9, in the fragment field at bit 7.
        | (9 << 7);
    assert_eq!(pde0, gmc.vram_to_phys(b0.offset()) | expected_flags);
    assert_eq!(pde1, gmc.vram_to_phys(b1.offset()) | expected_flags);
    assert_ne!(MTYPE_NC, MTYPE_UC);

    assert_eq!(
        space.map_block(&p, va, b0, MemType::Nc).map_err(|e| e.kind),
        Err(ErrorKind::MappingConflict)
    );

    space.unmap_blocks(&p, va, 2).unwrap();
    assert_eq!(space.read_pdb0_entry(&p, va).unwrap(), Some(0));

    // A mapping across a gigabyte has a table on each side of it.
    let far = space.reserve_va(1024).unwrap();
    let edge = far.next_multiple_of(1 << 30) - BLOCK_SIZE;
    space
        .ensure_tables(&p, &mut vram, &mut carver, hdp, edge, 2)
        .unwrap();
    space.map_block(&p, edge, b0, MemType::Uc).unwrap();
    space
        .map_block(&p, edge + BLOCK_SIZE, b1, MemType::Uc)
        .unwrap();
    space.destroy_in_place(&mut vram, &mut carver);
}

#[test]
fn two_address_spaces_share_the_first_blocks_address_and_no_other() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut spaces = [(); 2].map(|()| dev.create_address_space().unwrap());
    let blocks = VA_WINDOW_BYTES as usize / BLOCK_SIZE as usize - 1;
    let [one, other] = spaces.each_mut().map(|space| {
        let run = space.reserve_va(blocks).unwrap();
        assert_eq!(space.reserve_va(1), Ok(USER_VA_BASE));
        let full = space.reserve_va(1).map_err(|e| e.kind);
        assert_eq!(full, Err(ErrorKind::AddressSpaceFull));
        space.release_va(run, blocks);
        assert_eq!(space.reserve_va(blocks), Ok(run));
        run..run + VA_WINDOW_BYTES - BLOCK_SIZE
    });
    assert!(one.end <= other.start || other.end <= one.start);
    assert!(one.end.max(other.end) <= 1 << 47);
    assert!(one.start.min(other.start) > USER_VA_BASE);
    for space in spaces {
        dev.destroy_address_space(space).unwrap();
    }
    dev.shutdown().unwrap();
}

/// A physical address has a place in vram from the first byte of vram to
/// its last, and nowhere else: a table entry read back as garbage leads
/// nowhere.
#[test]
fn only_an_address_in_vram_has_a_place_in_vram() {
    let gmc = GmcConfig {
        fb_offset: MOCK_FB_OFFSET,
        vram_size: MOCK_VRAM_BYTES as u64,
        ..Default::default()
    };
    let end = MOCK_FB_OFFSET + MOCK_VRAM_BYTES as u64;
    assert_eq!(gmc.phys_to_vram(MOCK_FB_OFFSET - 1), None);
    assert_eq!(gmc.phys_to_vram(MOCK_FB_OFFSET), Some(0));
    assert_eq!(gmc.phys_to_vram(end - 1), Some(MOCK_VRAM_BYTES as u64 - 1));
    assert_eq!(gmc.phys_to_vram(end), None);
    assert_eq!(gmc.phys_to_vram(0x0000_ffff_ffff_f000), None);
}

#[test]
fn an_address_space_reuses_the_va_it_unmapped() {
    let p = MockPlatform::new(false, false);
    let mut vram = BlockAllocator::new();
    vram.init(MOCK_VRAM_BYTES as u64).unwrap();
    vram.reserve_range(0, BLOCK_SIZE);
    let mut carver = PageCarver::new();
    let gmc = GmcConfig {
        fb_offset: MOCK_FB_OFFSET,
        vram_size: MOCK_VRAM_BYTES as u64,
        ..Default::default()
    };
    let mut space = AddressSpace::init(&p, &gmc, &mut vram, &mut carver, 7).unwrap();
    let blk = vram.alloc_block().unwrap();
    let first = space.reserve_va(1).unwrap();
    space.unmap_blocks(&p, first, 1).unwrap();
    let mut props = DeviceProps::new();
    parse_discovery_binary(NAVI48_DISCOVERY, &mut props).unwrap();
    let hdp = super::nbif::v6_3_1::Hdp::find(&props.ips).unwrap();
    for _ in 0..40_000 {
        let va = space.reserve_va(1).unwrap();
        assert_eq!(va, first);
        space
            .ensure_tables(&p, &mut vram, &mut carver, hdp, va, 1)
            .unwrap();
        space.map_block(&p, va, blk, MemType::Nc).unwrap();
        space.unmap_blocks(&p, va, 1).unwrap();
    }
    space.destroy_in_place(&mut vram, &mut carver);
}

#[test]
fn bring_up_places_its_pages_where_the_display_does_not_move_them() {
    let placed = |surface: u64| {
        let card = MockPlatform::new(false, true);
        card.display_reg(dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS, |w| {
            w.wrapping_add(surface as u32)
        });
        let mut dev = Device::bring_up(card).expect("bring-up");
        assert!(dev.display().lit.lit);
        assert_eq!(dev.display().lit.surface.vram_offset, surface);
        let trace = dev.platform().trace();
        let zeroed: Vec<_> = (trace.lines())
            .filter(|l| l.starts_with("z "))
            .map(std::string::String::from)
            .collect();
        zeroed
    };
    let firmwares = placed(0);
    assert!(!firmwares.is_empty());
    assert_eq!(firmwares, placed(8 * BLOCK_SIZE));

    let card = MockPlatform::new(false, true);
    let arena_start = card.vram_size() / 2 / BLOCK_SIZE * BLOCK_SIZE;
    card.display_reg(dcn::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS, |w| {
        w.wrapping_add(arena_start as u32)
    });
    let mut err = Device::bring_up(card).expect("overlap darkens instead of failing bring-up");
    assert!(!err.display().lit.lit);
    let zeroed: Vec<_> = err
        .platform()
        .trace()
        .lines()
        .filter(|l| l.starts_with("z "))
        .map(std::string::String::from)
        .collect();
    assert_eq!(firmwares, zeroed);
}

#[test]
fn handoff_adopts_live_card_keeps_display_lit_and_runs_pm4() {
    let mut card = MockPlatform::new(false, true);
    let mut expected_free = 0;
    let mut expected_versions = [0u32; 4];

    for round in 0..4 {
        let mut dev = Device::bring_up(card).expect("bring-up");
        let found = if round > 0 {
            Found::HandedOff
        } else {
            Found::Cold
        };
        assert_eq!(dev.found(), found, "round {round}");
        assert_eq!(dev.platform().smu_mode1_resets(), 0, "round {round}");
        assert!(dev.display().lit.lit, "round {round}");

        let versions = [
            dev.props().psp_sos_version,
            dev.props().smu_version,
            dev.props().mes_sched_version,
            dev.props().mes_kiq_version,
        ];
        if round == 0 {
            expected_free = dev.free_vram_bytes();
            expected_versions = versions;
        } else {
            assert_eq!(dev.free_vram_bytes(), expected_free, "round {round}");
            assert_eq!(versions, expected_versions, "round {round}");
        }

        let mut space = dev.create_address_space().expect("space");
        let va = dev
            .alloc_and_map(&mut space, 1, false, MemType::Nc)
            .expect("alloc");
        let block = space
            .mapped_block(dev.platform(), va)
            .expect("mapped_block")
            .expect("block");
        let queue = dev.create_gfx_queue(&mut space, 0).expect("queue");
        let mut ring = Ring::new(queue);
        let mut pkt = [0u32; 16];
        let mut pm4 = Pm4Builder::new(&mut pkt);
        let pattern = [0x1111_0000 + round, 0x2222_0000 + round];
        pm4.write_data(va, &pattern, false).expect("pm4");
        dev.platform()
            .vram_write_dwords(block.at(4096), pm4.dwords());
        let ib = IndirectBuffer {
            va: va + 4096,
            dwords: pm4.dwords().len() as u32,
        };
        let seq = dev.submit(&mut ring, &[ib]).expect("submit");
        dev.platform().run_gpu();
        assert!(ring.completed() >= seq, "round {round}");
        assert_eq!(dev.platform().vram_read32(block.at(0)), pattern[0]);
        assert_eq!(dev.platform().vram_read32(block.at(4)), pattern[1]);

        let mut irq = dev.irq_handler();
        let mut events = [IrqEvent {
            client_id: 0,
            src_id: 0,
            ring_id: 0,
            vmid: 0,
            pasid: 0,
            src_data: [0; 4],
        }; 8];
        let drained = irq.poll(&PlatformIrqIo(dev.platform()), &mut events);
        assert!(drained.events > 0, "fence irq after round {round}");

        let hdr = handoff_record(dev.props().vram_size_bytes);
        assert_eq!(dev.platform().vram_read64(hdr.at(0)), 0, "round {round}");

        let queue = ring.into_queue();
        dev.destroy_gfx_queue(queue, &mut space)
            .expect("destroy queue");
        dev.unmap_and_free(&mut space, va, 1).expect("free");
        dev.destroy_address_space(space).expect("destroy space");

        card = dev.handoff().expect("handoff");
    }

    let hdr = handoff_record(card.vram_size());
    assert_ne!(card.vram_read64(hdr.at(0)), 0);
    card.vram_write64(hdr.at(8), card.vram_read64(hdr.at(8)) ^ 1);
    let dev = Device::bring_up(card).expect("fallback bring-up");
    assert_eq!(dev.found(), Found::Running);
    assert_eq!(dev.platform().smu_mode1_resets(), 1);
}

#[test]
fn an_adopted_card_has_its_fence_interrupts_armed() {
    use super::gc::v12_0_regs as r;
    let dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let card = dev.handoff().expect("handoff");
    let sources = [
        r::CP_INT_CNTL_RING0,
        r::CP_ME1_PIPE0_INT_CNTL,
        r::CP_ME1_PIPE1_INT_CNTL,
    ];
    for reg in sources {
        card.gc_reg(reg, |_| 0);
    }
    let dev = Device::bring_up(card).expect("adoption");
    assert_eq!(dev.found(), Found::HandedOff);
    let armed = r::CP_ME1_PIPE0_INT_CNTL_TIME_STAMP_INT_ENABLE.mask()
        | r::CP_ME1_PIPE0_INT_CNTL_GENERIC0_INT_ENABLE.mask();
    for reg in sources {
        assert_eq!(dev.platform().gc_reg(reg, |w| w) & armed, armed);
    }
}

#[test]
fn an_adopted_card_invalidates_whatever_brought_it_up() {
    use super::gmc::{gfxhub_v12_0_regs as gh, mmhub_v4_1_0_regs as mh};
    let dev = Device::bring_up(MockPlatform::new(false, true)).unwrap();
    let ips = &dev.props().ips;
    let engine = |hub, [lo, hi, next]: [super::reg::Reg; 3]| {
        let ours = (next.offset() - lo.offset()) * 17;
        [lo, hi].map(|reg| ips.reg_offset(hub, reg).unwrap().after(ours))
    };
    let ranges = [
        engine(
            MMHUB_HWID,
            [
                mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_LO32,
                mh::MMVM_INVALIDATE_ENG0_ADDR_RANGE_HI32,
                mh::MMVM_INVALIDATE_ENG1_ADDR_RANGE_LO32,
            ],
        ),
        engine(
            GC_HWID,
            [
                gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_LO32,
                gh::GCVM_INVALIDATE_ENG0_ADDR_RANGE_HI32,
                gh::GCVM_INVALIDATE_ENG1_ADDR_RANGE_LO32,
            ],
        ),
    ];
    let card = dev.handoff().unwrap();
    for at in ranges.as_flattened() {
        wreg32(&card, *at, 0);
    }

    let mut dev = Device::bring_up(card).unwrap();
    assert_eq!(dev.found(), Found::HandedOff);
    for at in ranges.as_flattened() {
        assert_ne!(rreg32(dev.platform(), *at), 0);
    }
    let spaces = [1, 2].map(|value| (dev.create_address_space().unwrap(), value));
    for (mut space, value) in spaces {
        let va = dev
            .alloc_and_map(&mut space, 1, false, MemType::Nc)
            .unwrap();
        let block = space.mapped_block(dev.platform(), va).unwrap().unwrap();
        let words = write_memory(va + VIDEO_WRITTEN, value);
        dev.platform().vram_write_dwords(block.at(0), &words);
        let mut queue = dev.create_video_queue(&mut space).unwrap();
        let ib = IndirectBuffer {
            va,
            dwords: words.len() as u32,
        };
        dev.submit_video(&mut queue, &[ib]).unwrap();
        while dev.pump_video().unwrap() {
            dev.platform().run_gpu();
        }
        assert_eq!(dev.platform().take_refused(), None);
        assert_eq!(dev.platform().vram_read32(block.at(VIDEO_WRITTEN)), value);
        dev.destroy_video_queue(queue, &mut space).unwrap();
        dev.unmap_and_free(&mut space, va, 1).unwrap();
        dev.destroy_address_space(space).unwrap();
    }
}

#[test]
fn a_card_another_driver_has_run_since_the_handoff_is_reset_not_adopted() {
    let dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let ring_lo = dev
        .props()
        .ips
        .reg_offset(MP0_HWID, MPASP_SMN_C2PMSG_69)
        .unwrap();
    let card = dev.handoff().expect("handoff");
    wreg32(&card, ring_lo, rreg32(&card, ring_lo) ^ 0x1000);
    let dev = Device::bring_up(card).expect("bring-up after another driver");
    assert_eq!(dev.found(), Found::Running);
    assert_eq!(dev.platform().smu_mode1_resets(), 1);
}

#[test]
fn cold_bring_up_satisfies_oracle_invariants_and_lands_pm4_write() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("cold bring-up");
    dev.platform().assert_all_hardware_invariants();
    assert_eq!(dev.found(), Found::Cold);
    assert_eq!(dev.platform().smu_mode1_resets(), 0);
    assert!(!dev.platform().aspm_l1_enabled());

    let props = *dev.props();
    let surface = props.display.surface;
    assert!(props.display.lit);
    assert_eq!((surface.width, surface.height), (800, 600));
    assert_eq!(dev.platform().vram_read32(vram_at(0)), 0x5ca0_1234);

    assert_eq!(
        (props.clocks.gfxclk.min_mhz, props.clocks.gfxclk.max_mhz),
        (500, 2970)
    );
    assert_eq!(
        (props.clocks.uclk.min_mhz, props.clocks.uclk.max_mhz),
        (97, 1259)
    );
    assert_ne!(props.clocks.dpm_features_enabled, 0);

    // amdgpu's ucode order and tinygrad's: imu and rlc last, RLC_G just
    // before autoload, the register list after.
    assert_eq!(
        dev.platform().psp_loaded_fw_types(),
        vec![
            GFX_FW_TYPE_SMU,
            GFX_FW_TYPE_SDMA_UCODE_TH0,
            GFX_FW_TYPE_RS64_PFP,
            GFX_FW_TYPE_RS64_PFP_P0_STACK,
            GFX_FW_TYPE_RS64_ME,
            GFX_FW_TYPE_RS64_ME_P0_STACK,
            GFX_FW_TYPE_RS64_MEC,
            GFX_FW_TYPE_RS64_MEC_P0_STACK,
            GFX_FW_TYPE_RS64_MEC_P1_STACK,
            GFX_FW_TYPE_CP_MES,
            GFX_FW_TYPE_MES_STACK,
            GFX_FW_TYPE_CP_MES_KIQ,
            GFX_FW_TYPE_MES_KIQ_STACK,
            GFX_FW_TYPE_IMU_I,
            GFX_FW_TYPE_IMU_D,
            GFX_FW_TYPE_RLC_RESTORE_LIST_GPM_MEM,
            GFX_FW_TYPE_RLC_RESTORE_LIST_SRM_MEM,
            GFX_FW_TYPE_RLC_IRAM,
            GFX_FW_TYPE_RLC_DRAM_BOOT,
            GFX_FW_TYPE_RLC_G,
            GFX_FW_TYPE_REG_LIST,
        ]
    );

    let mes_ops = dev.platform().mes_opcodes();
    assert!(mes_ops.contains(&(1, MES_SCH_API_SET_HW_RSRC)));
    assert!(mes_ops.contains(&(1, MES_SCH_API_SET_HW_RSRC_1)));
    assert!(mes_ops.contains(&(1, MES_SCH_API_ADD_QUEUE)));
    assert!(mes_ops.contains(&(0, MES_SCH_API_SET_HW_RSRC)));
    assert!(mes_ops.contains(&(0, MES_SCH_API_SET_HW_RSRC_1)));
    assert!(mes_ops.contains(&(0, MES_SCH_API_QUERY_SCHEDULER_STATUS)));

    let mut space = dev.create_address_space().unwrap();
    let target_va = dev
        .alloc_and_map(&mut space, 1, false, MemType::Uc)
        .unwrap();
    let target = space
        .mapped_block(dev.platform(), target_va)
        .unwrap()
        .unwrap();
    assert!(target.offset() >= surface.bytes());
    assert!(
        dev.platform()
            .mes_opcodes()
            .contains(&(1, MES_SCH_API_INV_TLBS))
    );
    assert!(
        !dev.platform()
            .mes_opcodes()
            .contains(&(0, MES_SCH_API_INV_TLBS))
    );

    let queue = dev.create_gfx_queue(&mut space, 0).unwrap();
    let mut ring = Ring::new(queue);
    let magic = [0xdead_beef, 0xcafe_babe, 0x1337_c0de, 0xfeed_face];
    let mut pkt_buf = [0u32; 16];
    let mut pm4 = Pm4Builder::new(&mut pkt_buf);
    pm4.write_data(target_va + 64, &magic, false).unwrap();
    for (i, &dw) in pm4.dwords().iter().enumerate() {
        dev.platform()
            .vram_write32(target.at(4096 + (i as u64) * 4), dw);
    }

    let ib = IndirectBuffer {
        va: target_va + 4096,
        dwords: pm4.dwords().len() as u32,
    };
    let seq = dev.submit(&mut ring, &[ib]).unwrap();
    dev.platform().run_gpu();
    assert!(ring.completed() >= seq);

    for (i, &expected) in magic.iter().enumerate() {
        let got = dev.platform().vram_read32(target.at(64 + (i as u64) * 4));
        assert_eq!(got, expected);
    }

    // The fence's end-of-pipe interrupt, as the card writes it.
    let mut irq = dev.irq_handler();
    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; 4];
    let io = PlatformIrqIo(dev.platform());
    assert_eq!(irq.poll(&io, &mut events).events, 1);
    assert_eq!((events[0].client_id, events[0].src_id), (0x14, 0xb5));

    dev.unmap_and_free(&mut space, target_va, 1).unwrap();
    let ops_after = dev.platform().mes_opcodes();
    assert!(ops_after.contains(&(0, MES_SCH_API_SUSPEND)));
    assert!(ops_after.contains(&(0, MES_SCH_API_RESUME)));

    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    assert!(
        dev.platform()
            .mes_opcodes()
            .contains(&(0, MES_SCH_API_REMOVE_QUEUE))
    );
    dev.destroy_address_space(space).unwrap();

    let mock = dev.shutdown().expect("clean shutdown");
    assert_eq!(mock.vram_read32(vram_at(0)), 0x5ca0_1234);
}

/// The lit pipe shows a surface it is flipped to from its next vertical
/// blank on, and not before; flipped back, the firmware's again. A surface
/// it could not show as it shows the firmware's is refused, and with no lit
/// pipe so is any flip.
#[test]
fn the_lit_pipe_shows_what_it_is_flipped_to_from_the_next_blank() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let s = dev.display().lit.surface;
    let pitch = s.pitch_bytes;
    let firmware = s.vram_offset;
    let other = (s.vram_offset + s.bytes()).next_multiple_of(BLOCK_SIZE);
    assert_eq!(dev.shows(firmware), Ok(true));

    dev.flip(xr24(other, pitch)).unwrap();
    assert_eq!(dev.shows(other), Ok(false), "shown before a vertical blank");
    dev.platform().sleep_ms(17);
    assert_eq!(dev.shows(other), Ok(true));
    assert_eq!(dev.shows(firmware), Ok(false));
    dev.flip(xr24(firmware, pitch)).unwrap();
    dev.platform().sleep_ms(17);
    assert_eq!(dev.shows(firmware), Ok(true));

    let vram = dev.props().vram_size_bytes;
    let rows = s.bytes();
    for (at, pitch) in [
        (other, pitch - 256),
        (other, pitch + 4),
        (other + 64, pitch),
        (vram - rows + 256, pitch),
        (u64::MAX - 255, pitch),
    ] {
        let kind = dev.flip(xr24(at, pitch)).map_err(|e| e.kind);
        assert_eq!(
            kind,
            Err(ErrorKind::InvalidArgument),
            "a flip to {at:#x}, {pitch}"
        );
    }
    assert_eq!(dev.shows(firmware), Ok(true));
    dev.flip(xr24(vram - rows, pitch)).unwrap();
    dev.platform().sleep_ms(17);
    assert_eq!(
        dev.shows(vram - rows),
        Ok(true),
        "a surface ending where vram does"
    );

    let mut dark = Device::bring_up(MockPlatform::new(false, false)).expect("bring-up");
    assert_eq!(
        dark.flip(xr24(0, pitch)).map_err(|e| e.kind),
        Err(ErrorKind::Unsupported)
    );
}

#[test]
fn the_lit_pipe_draws_a_cursor_only_from_vram() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let vram = dev.props().vram_size_bytes;
    let bytes = u64::from(CURSOR_SIDE).pow(2) * 4;
    dev.cursor(Some(CursorAt {
        vram_offset: vram - bytes,
        x: -5,
        y: 7,
    }))
    .unwrap();
    dev.cursor(None).unwrap();
    for at in [vram - bytes + 4096, 256, u64::MAX - 4095] {
        assert_eq!(
            dev.cursor(Some(CursorAt {
                vram_offset: at,
                x: 0,
                y: 0,
            }))
            .map_err(|e| e.kind),
            Err(ErrorKind::InvalidArgument),
            "a cursor at {at:#x}"
        );
    }
    assert_eq!(dev.platform().take_refused(), None);

    let mut dark = Device::bring_up(MockPlatform::new(false, false)).expect("bring-up");
    assert_eq!(
        dark.cursor(None).map_err(|e| e.kind),
        Err(ErrorKind::Unsupported)
    );
}

fn unread(dev: &Device<MockPlatform>, irq: &mut IrqHandler) -> Vec<IrqEvent> {
    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; 16];
    let read = irq.poll(&PlatformIrqIo(dev.platform()), &mut events).events;
    events[..read].to_vec()
}

/// taken.
fn seen(dev: &Device<MockPlatform>, irq: &mut IrqHandler, scan: &Scan) -> Vec<Seen> {
    let io = PlatformIrqIo(dev.platform());
    unread(dev, irq)
        .iter()
        .filter_map(|event| scan.take(&io, event))
        .collect()
}

#[test]
fn the_lit_display_tells_of_each_blank_while_watched_and_of_each_flip() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let scan = dev.scan().expect("a lit display has a scan");
    let mut irq = dev.irq_handler();
    let frame = |dev: &Device<MockPlatform>| dev.platform().delay_us(16_667);
    let watch = |dev: &Device<MockPlatform>, on| {
        scan.watch_blanks(&PlatformIrqIo(dev.platform()), on);
    };

    frame(&dev);
    assert_eq!(seen(&dev, &mut irq, &scan), [], "unwatched");
    watch(&dev, true);
    assert_eq!(seen(&dev, &mut irq, &scan), [], "a blank before the watch");
    for _ in 0..3 {
        frame(&dev);
        assert_eq!(seen(&dev, &mut irq, &scan), [Seen::Blank]);
    }

    let s = dev.display().lit.surface;
    let other = (s.vram_offset + s.bytes()).next_multiple_of(BLOCK_SIZE);
    dev.flip(xr24(other, s.pitch_bytes)).unwrap();
    assert_eq!(seen(&dev, &mut irq, &scan), [], "a flip not yet taken");
    frame(&dev);
    assert_eq!(seen(&dev, &mut irq, &scan), [Seen::Blank, Seen::Flip]);
    frame(&dev);
    assert_eq!(seen(&dev, &mut irq, &scan), [Seen::Blank], "one flip");

    watch(&dev, false);
    dev.flip(xr24(s.vram_offset, s.pitch_bytes)).unwrap();
    frame(&dev);
    assert_eq!(seen(&dev, &mut irq, &scan), [Seen::Flip]);
    frame(&dev);
    assert_eq!(seen(&dev, &mut irq, &scan), []);

    let recover = |dev: &Device<MockPlatform>| scan.recover(&PlatformIrqIo(dev.platform()));
    watch(&dev, true);
    dev.flip(xr24(other, s.pitch_bytes)).unwrap();
    assert!(!recover(&dev), "a flip not yet taken");
    frame(&dev);
    assert_eq!(unread(&dev, &mut irq).len(), 2);
    assert!(recover(&dev));
    frame(&dev);
    assert_eq!(seen(&dev, &mut irq, &scan), [Seen::Blank]);

    let mut dark = Device::bring_up(MockPlatform::new(false, false)).expect("bring-up");
    assert_eq!(dark.scan(), None);
}

#[test]
fn the_blanks_begun_step_where_the_scan_leaves_the_active_lines() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let scan = dev.scan().expect("a lit display has a scan");
    let timing = dev.display().lit.timing;
    let io = PlatformIrqIo(dev.platform());
    let (h, v) = (timing.h, timing.v);
    let lead = u32::from(h.total - h.active - h.front_porch);
    let blanked = || {
        let at = scan.position(&io);
        let since = u32::from(at.line) * u32::from(h.total) + u32::from(at.pixel);
        since + lead >= u32::from(v.active) * u32::from(h.total)
    };
    let mut blank = blanked();
    let mut count = scan.blanks(&io);
    let mut begun = 0;
    for _ in 0..2500 {
        dev.platform().delay_us(20);
        let was = core::mem::replace(&mut blank, blanked());
        if blank && !was {
            count = (count + 1) % Scan::BLANKS;
            begun += 1;
        }
        assert_eq!(scan.blanks(&io), count);
    }
    assert_eq!(begun, 3);
}

#[test]
fn a_frames_sums_are_of_the_surface_it_showed() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let scan = dev.scan().expect("a lit display has a scan");
    let s = dev.display().lit.surface;
    let mut blocks = vec![VramBlock(0); s.bytes().div_ceil(BLOCK_SIZE) as usize];
    dev.alloc_blocks(&mut blocks, true).unwrap();
    let other = blocks[0].offset();
    dev.platform().vram_write32(vram_at(other), 0x0011_2233);
    let sums = |dev: &Device<MockPlatform>, surface: u64| {
        let mut sums = [0u16; 3];
        for row in 0..u64::from(s.height) {
            for pixel in 0..u64::from(s.width) {
                let at = surface + row * u64::from(s.pitch_bytes) + pixel * 4;
                let [blue, green, red, _] = dev.platform().vram_read32(vram_at(at)).to_le_bytes();
                for (sum, byte) in sums.iter_mut().zip([red, green, blue]) {
                    *sum = sum.wrapping_add(byte.into());
                }
            }
        }
        sums
    };
    let frames = |dev: &Device<MockPlatform>| dev.platform().delay_us(2 * 16_667);
    let crc = |dev: &Device<MockPlatform>| scan.crc(&PlatformIrqIo(dev.platform()));
    let (firmware, flipped) = (sums(&dev, s.vram_offset), sums(&dev, other));
    assert_eq!(firmware, [0xa0, 0x12, 0x34], "its one pixel, 0x5ca0_1234");
    assert_eq!(flipped, [0x11, 0x22, 0x33]);

    frames(&dev);
    assert_eq!(crc(&dev), [0; 3], "unwatched");
    scan.watch_crc(&PlatformIrqIo(dev.platform()), true);
    frames(&dev);
    assert_eq!(crc(&dev), firmware);
    dev.flip(xr24(other, s.pitch_bytes)).unwrap();
    frames(&dev);
    assert_eq!(crc(&dev), flipped);

    scan.watch_crc(&PlatformIrqIo(dev.platform()), false);
    dev.flip(xr24(s.vram_offset, s.pitch_bytes)).unwrap();
    frames(&dev);
    assert_eq!(crc(&dev), flipped, "no longer watched");
}

#[test]
fn a_picture_is_sent_the_same_from_every_format() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let scan = dev.scan().expect("a lit display has a scan");
    let s = dev.display().lit.surface;
    let picture = [[0xff, 0x01, 0x80], [0x12, 0xa5, 0x00], [0x00, 0x00, 0xff]];
    let sent = [0x111, 0x0a6, 0x17f];
    scan.watch_crc(&PlatformIrqIo(dev.platform()), true);
    for (code, pixels) in FORMATS {
        let [alpha, low, depth, _] = code.to_le_bytes();
        let bits = if depth == b'3' { 10 } else { 8 };
        let mut blocks = vec![VramBlock(0); s.bytes().div_ceil(BLOCK_SIZE) as usize];
        dev.alloc_blocks(&mut blocks, true).unwrap();
        let at = blocks[0].offset();
        for (i, rgb) in picture.into_iter().enumerate() {
            let [lowest, middle, highest] = match low {
                b'B' => rgb,
                _ => [rgb[2], rgb[1], rgb[0]],
            }
            .map(|color: u32| color << (bits - 8));
            let no_color = if alpha == b'A' { i as u32 } else { u32::MAX };
            let word = lowest | middle << bits | highest << (2 * bits) | no_color << (3 * bits);
            dev.platform()
                .vram_write32(vram_at(at + i as u64 * 4), word);
        }
        assert_eq!(Pixels::of(code), Some(pixels));
        let shown = Scanout {
            pixels,
            ..xr24(at, s.pitch_bytes)
        };
        dev.flip(shown).unwrap();
        for frame in 0..3 {
            dev.platform().delay_us(16_667);
            let crc = scan.crc(&PlatformIrqIo(dev.platform()));
            let name = code.to_le_bytes();
            let name = name.escape_ascii();
            assert!(
                crc == sent || code == FORMATS[0].0 && frame == 0,
                "{name} sent as {crc:x?}, frame {frame}"
            );
        }
        assert_eq!(dev.platform().take_refused(), None);
    }
    for unknown in [*b"NV12", *b"AR12", *b"RA24", [0; 4]] {
        assert_eq!(Pixels::of(u32::from_le_bytes(unknown)), None);
    }
}

#[test]
fn seventy_thousand_opens_never_share_or_zero_a_pasid() {
    let mut dev = Device::bring_up(MockPlatform::new(false, true)).expect("cold bring-up");
    let held = dev.create_address_space().unwrap();
    for _ in 0..70_000 {
        let space = dev.create_address_space().unwrap();
        assert_ne!(space.pasid, 0);
        assert_ne!(space.pasid, held.pasid);
        dev.destroy_address_space(space).unwrap();
    }
    dev.destroy_address_space(held).unwrap();
}

#[test]
fn warm_bring_up_triggers_mode1_reset_and_proves_c81_cleared() {
    let dev = Device::bring_up(MockPlatform::new(true, false)).expect("warm bring-up");
    dev.platform().assert_all_hardware_invariants();
    assert_eq!(dev.found(), Found::Running);
    assert_eq!(dev.platform().smu_mode1_resets(), 1);
    assert_eq!(dev.platform().psp_bl_cmds().len(), 9);

    let mut card = Local::from_device(dev).unwrap();
    let mem = card.alloc(1, Blocks::Any, MemType::Nc).unwrap();
    // PSP reported top-of-VRAM reservations (34+4 MiB) as VRAM offsets; if the
    // driver wrongly subtracted mc_base it would saturate to 0 and eat bottom VRAM.
    let vram_off = card.block_at(mem.va).unwrap().unwrap().offset();
    assert!(
        vram_off < 16 * 1024 * 1024,
        "bottom VRAM was falsely reserved (got block at 0x{vram_off:x})"
    );
    let queue = card.create_queue(Engine::Graphics).unwrap();

    let mut buf = [0u32; 8];
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.write_data(mem.va, &[0x4242_1337], true).unwrap();
    for (i, &dw) in pm4.dwords().iter().enumerate() {
        // SAFETY: `mem` is live and its cpu view spans its blocks.
        unsafe { core::ptr::write_volatile(mem.cpu.add(4096).cast::<u32>().add(i), dw) };
    }
    let ib = IndirectBuffer {
        va: mem.va + 4096,
        dwords: pm4.dwords().len() as u32,
    };
    let seq = card.submit(&queue, &[ib]).unwrap();
    assert!(card.wait(&queue, seq, 1_000_000).unwrap());
    assert!(queue.completed() >= seq);
    // SAFETY: `mem` is live and its cpu view spans its blocks.
    let word = unsafe { core::ptr::read_volatile(mem.cpu.cast::<u32>()) };
    assert_eq!(word, 0x4242_1337);

    card.destroy_queue(queue).unwrap();
    card.free(mem).unwrap();
    card.close().expect("clean shutdown");
}

/// Bring-up, a queue with one submission, free and shutdown write exactly
/// the recorded sequence, cold and after a reset. The card ran this
/// sequence; nothing else here pins its order. When a change is meant, set
/// `STEL_TRACE` to a directory, compare `cold.txt` and `warm.txt` in it
/// with the previous build's, and record the new sums.
#[test]
fn bring_up_and_shutdown_write_the_recorded_sequence() {
    let run = |warm: bool| {
        let dev = Device::bring_up(MockPlatform::new(warm, !warm)).expect("bring-up");
        let mut card = Local::from_device(dev).unwrap();
        let mem = card
            .alloc(3 * BLOCK_SIZE, Blocks::Any, MemType::Nc)
            .unwrap();
        let queue = card.create_queue(Engine::Graphics).unwrap();
        let mut buf = [0u32; 8];
        let mut pm4 = Pm4Builder::new(&mut buf);
        pm4.write_data(mem.va, &[0x4242_1337], true).unwrap();
        for (i, &dw) in pm4.dwords().iter().enumerate() {
            // SAFETY: `mem` is live and its cpu view spans its blocks.
            unsafe { core::ptr::write_volatile(mem.cpu.add(4096).cast::<u32>().add(i), dw) };
        }
        let ib = IndirectBuffer {
            va: mem.va + 4096,
            dwords: pm4.dwords().len() as u32,
        };
        let seq = card.submit(&queue, &[ib]).unwrap();
        assert!(card.wait(&queue, seq, 1_000_000).unwrap());
        card.free(mem).unwrap();
        card.destroy_queue(queue).unwrap();
        let text = card.close().expect("shutdown").trace();
        if let Some(dir) = std::env::var_os("STEL_TRACE") {
            let name = if warm { "warm.txt" } else { "cold.txt" };
            std::fs::write(std::path::Path::new(&dir).join(name), &text).unwrap();
        }
        let sum = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
        });
        (text.lines().count(), sum)
    };
    assert_eq!(run(false), (1676, 0xa580_c2a2_4d93_be86), "cold");
    assert_eq!(run(true), (1300, 0x4e9e_f1b2_5853_9627), "warm");
}

#[test]
fn a_device_reaches_the_sink_on_a_connector_over_aux() {
    let card = MockPlatform::new(false, true);
    let monitor = Sink::monitor(Sink::edid_of(2));
    card.plug(0, 2, Some(monitor.clone()));
    let mut dev = Device::bring_up(card.clone()).expect("bring-up");
    assert_eq!(dev.plugged(2), Ok(true));
    let mut edid = [0; 2 * BLOCK];
    {
        let mut aux = dev.aux(2).expect("the third connector is a displayport");
        assert_eq!(block(&card, edid::read(&mut aux, &mut edid)), Ok(2 * BLOCK));
        assert_eq!(edid[..], monitor.edid[..]);
    }
    assert_eq!(
        dev.aux(3).err().map(|e| e.kind),
        Some(ErrorKind::Unsupported)
    );
    assert_eq!(
        dev.aux(4).err().map(|e| e.kind),
        Some(ErrorKind::InvalidArgument)
    );
}

fn heard(dev: &Device<MockPlatform>, irq: &mut IrqHandler) -> Vec<Plug> {
    let plugs = dev.plugs();
    let io = PlatformIrqIo(dev.platform());
    unread(dev, irq)
        .iter()
        .filter_map(|event| plugs.take(&io, event))
        .collect()
}

struct Watching {
    dev: Device<MockPlatform>,
    irq: IrqHandler,
    monitor: Sink,
}

fn watching() -> Watching {
    let card = MockPlatform::new(false, true);
    let monitor = Sink::monitor(Sink::edid_of(2));
    card.plug(0, 2, Some(monitor.clone()));
    let dev = Device::bring_up(card).expect("bring-up");
    let irq = dev.irq_handler();
    Watching { dev, irq, monitor }
}

#[test]
fn a_connectors_line_is_heard_as_it_settles_through_its_filter() {
    let Watching {
        dev,
        mut irq,
        monitor,
    } = watching();
    let p = dev.platform();
    let line = |connector, up| Plug::Line { connector, up };
    assert_eq!(heard(&dev, &mut irq), []);
    p.plug(0, 2, None);
    assert_eq!(heard(&dev, &mut irq), [line(2, false)]);
    assert_eq!(dev.plugged(2), Ok(false));
    p.plug(0, 2, Some(monitor.clone()));
    p.delay_us(79_999);
    assert_eq!((heard(&dev, &mut irq), dev.plugged(2)), (vec![], Ok(false)));
    p.delay_us(1);
    assert_eq!(
        (heard(&dev, &mut irq), dev.plugged(2)),
        (vec![line(2, true)], Ok(true))
    );
    p.plug(0, 2, None);
    p.plug(0, 2, Some(monitor.clone()));
    p.delay_us(50_000);
    p.plug(0, 2, None);
    p.delay_us(100_000);
    assert_eq!(heard(&dev, &mut irq), [line(2, false)]);

    p.plug(3, 3, Some(monitor));
    p.delay_us(499_999);
    assert_eq!(heard(&dev, &mut irq), []);
    p.delay_us(1);
    assert_eq!(heard(&dev, &mut irq), [line(3, true)]);
    p.plug(3, 3, None);
    p.delay_us(99_999);
    assert_eq!(heard(&dev, &mut irq), []);
    p.delay_us(1);
    assert_eq!(heard(&dev, &mut irq), [line(3, false)]);
}

#[test]
fn a_sinks_short_pulses_are_heard_each_on_its_connector() {
    let card = MockPlatform::new(false, true);
    card.plug(0, 2, Some(Sink::monitor(Sink::edid_of(2))));
    card.pulse(2);
    let dev = Device::bring_up(card).expect("bring-up");
    let mut irq = dev.irq_handler();
    assert_eq!(heard(&dev, &mut irq), []);
    let pulse = Plug::Pulse { connector: 2 };
    dev.platform().pulse(2);
    assert_eq!(heard(&dev, &mut irq), [pulse]);
    dev.platform().pulse(2);
    assert_eq!(heard(&dev, &mut irq), [pulse]);
    assert_eq!(dev.plugged(2), Ok(true));
}

#[test]
fn detectors_no_longer_watched_raise_nothing() {
    let Watching { dev, mut irq, .. } = watching();
    let plugs = dev.plugs();
    let io = PlatformIrqIo(dev.platform());
    plugs.watch(&io, false);
    let late = IrqEvent {
        client_id: SOC15_IH_CLIENTID_DCE,
        src_id: DCN_1_0__SRCID__DC_HPD1_INT,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [2, 0, 0, 0],
    };
    let line = Plug::Line {
        connector: 2,
        up: true,
    };
    assert_eq!(plugs.take(&io, &late), Some(line));
    dev.platform().pulse(2);
    dev.platform().plug(0, 2, None);
    assert_eq!(unread(&dev, &mut irq), []);
}

#[test]
fn an_event_is_taken_only_for_a_connectors_detector() {
    let Watching { dev, .. } = watching();
    let plugs = dev.plugs();
    let io = PlatformIrqIo(dev.platform());
    let event = |client_id, src_id, context| IrqEvent {
        client_id,
        src_id,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [context, 0, 0, 0],
    };
    let line = Some(Plug::Line {
        connector: 2,
        up: true,
    });
    let hpd = DCN_1_0__SRCID__DC_HPD1_INT;
    assert_eq!(plugs.take(&io, &event(SOC15_IH_CLIENTID_DCE, hpd, 2)), line);
    struct IrqCase {
        client: u8,
        src: u8,
        context: u32,
    }
    for c in [
        IrqCase {
            client: SOC15_IH_CLIENTID_DCE,
            src: hpd,
            context: 4,
        },
        IrqCase {
            client: SOC15_IH_CLIENTID_DCE,
            src: hpd,
            context: 10,
        },
        IrqCase {
            client: SOC15_IH_CLIENTID_DCE,
            src: hpd,
            context: 0x102,
        },
        IrqCase {
            client: SOC15_IH_CLIENTID_DCE,
            src: DCN_1_0__SRCID__HUBP0_FLIP_INTERRUPT,
            context: 2,
        },
        IrqCase {
            client: SOC15_IH_CLIENTID_DCE + 1,
            src: hpd,
            context: 2,
        },
    ] {
        assert_eq!(plugs.take(&io, &event(c.client, c.src, c.context)), None);
    }
}

#[test]
fn bring_up_reads_how_the_board_is_wired_from_its_rom() {
    #[derive(Debug, PartialEq, Eq)]
    struct Wiring {
        kind: ConnectorKind,
        phy: u8,
        hpd: u8,
        aux: u8,
        max_mhz: u32,
    }
    let dev = Device::bring_up(MockPlatform::new(false, true)).expect("bring-up");
    let found: Vec<_> = (dev.props().connectors.as_slice().iter())
        .map(|c| Wiring {
            kind: c.kind,
            phy: c.phy,
            hpd: c.hpd,
            aux: c.aux,
            max_mhz: c.max_mhz,
        })
        .collect();
    assert_eq!(
        found,
        [
            Wiring {
                kind: ConnectorKind::DisplayPort,
                phy: 0,
                hpd: 0,
                aux: 2,
                max_mhz: 13500,
            },
            Wiring {
                kind: ConnectorKind::DisplayPort,
                phy: 1,
                hpd: 1,
                aux: 1,
                max_mhz: 13500,
            },
            Wiring {
                kind: ConnectorKind::DisplayPort,
                phy: 2,
                hpd: 2,
                aux: 0,
                max_mhz: 13500,
            },
            Wiring {
                kind: ConnectorKind::HdmiA,
                phy: 3,
                hpd: 3,
                aux: 3,
                max_mhz: 12000,
            },
        ]
    );
}

#[test]
fn psp_bootloader_failure_stops_immediately_and_never_touches_gc() {
    let mock = MockPlatform::new(false, false);
    mock.otherwise(
        Which::Next(What::Firmware("psp bootloader", PSP_BL__LOAD_SYSDRV)),
        1,
    );
    let spy = mock.clone();
    let err = Device::bring_up(mock)
        .err()
        .expect("rejected PSP stage must fail");
    assert_eq!(err.kind, ErrorKind::PspFailed);
    assert_eq!(err.read as u32 & MBOX_STATUS_MASK, 0x0001);
    assert!(
        !spy.gc_touched_before_autoload(),
        "error dump before RLC autoload must NEVER read GC or write GRBM_GFX_CNTL"
    );
}

#[test]
fn mode1_reset_fails_fast_on_wedged_pci_config_without_touching_mmio() {
    let mock = MockPlatform::new(true, false);
    mock.otherwise(Which::Next(What::Reset), 2);
    let spy = mock.clone();
    let err = Device::bring_up(mock)
        .err()
        .expect("wedged PCI config space must fail mode1 reset");
    assert_eq!(err.kind, ErrorKind::ResetFailed);
    spy.assert_never_violated();
}

#[test]
fn mode1_reset_restores_rebar_before_bars_with_memory_decode_off() {
    let mock = MockPlatform::new(true, false);
    mock.set_rebar_drift_writable_on_mode1(true);
    let dev = Device::bring_up(mock).expect("direct-host ReBAR restore should succeed");
    let stats = dev.platform().rebar_restore_stats();
    assert_eq!(stats.writes, 1, "drifted ReBAR BAR0 must be restored once");
    assert!(
        !stats.written_with_mem_on,
        "ReBAR control must only be written with PCI_COMMAND.MEMORY off"
    );
    assert!(
        !stats.written_after_bar0,
        "ReBAR control must be written BEFORE BARs (drivers/pci/pci.c:1873-1881)"
    );
    dev.shutdown().unwrap();
}

#[test]
fn mode1_reset_fails_loudly_if_rebar_bar0_shrinks() {
    let mock = MockPlatform::new(true, false);
    mock.set_shrink_rebar_on_mode1(true);
    let err = Device::bring_up(mock)
        .err()
        .expect("shrunk ReBAR BAR0 across Mode1Reset must fail");
    assert_eq!(err.kind, ErrorKind::ResetFailed);
}

#[test]
fn zero_fb_base_is_refused_before_touching_mmhub() {
    let mock = MockPlatform::new(false, true);
    mock.set_fb_location_base_zero();
    let spy = mock.clone();
    assert_eq!(
        Device::bring_up(mock).err().map(|e| e.kind),
        Some(ErrorKind::UnsupportedHardware)
    );
    assert!(
        !spy.mmhub_ctx0_written(),
        "MMHUB VMID 0 must not be programmed when MMMC_VM_FB_LOCATION_BASE is 0"
    );
}

#[test]
fn kicker_device_is_rejected_with_unsupported_hardware() {
    let &(kicker_did, kicker_rev) = KICKER_DEVICES.last().expect("extracted kicker list");
    let mock = MockPlatform::new(false, false);
    mock.set_pci_id_rev(kicker_did, kicker_rev);
    let err = Device::bring_up(mock)
        .err()
        .expect("kicker SKU must be refused rather than loading wrong firmware");
    assert_eq!(err.kind, ErrorKind::UnsupportedHardware);
}

#[test]
fn old_gc_firmware_fails_userq_version_gate() {
    let mock = MockPlatform::new(false, false);
    mock.set_override_pfp_ver(Some(3189));
    assert_eq!(
        Device::bring_up(mock).err().map(|e| e.kind),
        Some(ErrorKind::UnsupportedHardware)
    );
}

#[test]
fn mode1_reset_fails_if_sos_c2pmsg_81_never_clears() {
    let mock = MockPlatform::new(true, false);
    mock.otherwise(Which::Next(What::Reset), 1);
    let err = Device::bring_up(mock)
        .err()
        .expect("stuck C2PMSG_81 must fail reset");
    assert_eq!(err.kind, ErrorKind::ResetFailed);
}

/// A call that cannot have all it needs is refused before it writes an
/// entry, and leaves nothing behind but a table that holds nothing: the
/// address it would have had is the next one's, and no page or block stays
/// taken.
#[test]
fn a_refused_call_leaves_nothing_behind() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut space = dev.create_address_space().unwrap();
    // No block is left, so the carver cannot grow, and spaces take its
    // pages until fewer than a space's two remain.
    let mut rest = vec![VramBlock(0); (dev.free_vram_bytes() / BLOCK_SIZE) as usize];
    dev.alloc_blocks(&mut rest, false).unwrap();
    let mut spaces = vec![];
    let full = (0..PAGES_PER_BLOCK).find_map(|_| match dev.create_address_space() {
        Ok(another) => {
            spaces.push(another);
            None
        }
        Err(e) => Some(e.kind),
    });
    assert_eq!(full, Some(ErrorKind::OutOfVram));
    let refused =
        |r: Result<(), Error>| assert_eq!(r.map_err(|e| e.kind), Err(ErrorKind::OutOfVram));

    // The space has no table for any address yet, and they cannot all be
    // made. The first try may make one of them; no later try writes.
    refused(dev.map(&mut space, &rest[..1], MemType::Uc).map(drop));
    let written = dev.platform().trace();
    refused(dev.map(&mut space, &rest[..1], MemType::Uc).map(drop));
    refused(dev.create_gfx_queue(&mut space, 0).map(drop));
    dev.free_blocks(&rest[..1]);
    refused(dev.create_gfx_queue(&mut space, 0).map(drop));
    assert_eq!(dev.free_vram_bytes(), BLOCK_SIZE);
    dev.alloc_blocks(&mut rest[..1], false).unwrap();
    refused(
        dev.alloc_and_map(&mut space, 1, false, MemType::Uc)
            .map(drop),
    );
    assert!(dev.platform().trace() == written, "the card was written");
    assert!(!dev.ended());

    // With the blocks back, each is done, at the address the refused one
    // would have had.
    dev.free_blocks(&rest);
    let first = dev.map(&mut space, &rest[..1], MemType::Uc).unwrap();
    assert_eq!(first, USER_VA_BASE);
    dev.unmap(&mut space, first, 1).unwrap();
    assert_eq!(
        dev.alloc_and_map(&mut space, 1, false, MemType::Uc),
        Ok(first)
    );
    dev.unmap_and_free(&mut space, first, 1).unwrap();
    // Every free block can be had at once.
    let all = (dev.free_vram_bytes() / BLOCK_SIZE) as u32;
    let whole = dev.alloc_and_map(&mut space, all, false, MemType::Uc);
    assert_eq!(dev.free_vram_bytes(), 0);
    dev.unmap_and_free(&mut space, whole.unwrap(), all).unwrap();
    let queue = dev.create_gfx_queue(&mut space, 0).unwrap();
    assert_eq!(queue.base_va, first);
    dev.destroy_gfx_queue(queue, &mut space).unwrap();

    for space in spaces {
        dev.destroy_address_space(space).unwrap();
    }
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

#[test]
fn a_fence_page_no_table_can_name_is_refused() {
    use super::platform::{DmaBuf, FenceWord};
    use super::shared;
    use super::sync::Token;

    let p = MockPlatform::new(false, false);
    let card = shared::card(&p);
    let free = &mut Token::root();
    let open = block(&p, card.open_boxed(&p, free)).unwrap();
    let vram = shared::free_vram(&p, &card);
    let page = block(&p, FenceWord::alloc(&p)).unwrap().page();
    for device_addr in [0, page.device_addr + 8, 1 << 48] {
        // SAFETY: the page is live and the test's own.
        let word = unsafe {
            FenceWord::new(DmaBuf {
                device_addr,
                ..page
            })
        };
        let made = card.create_queue(&p, free, &open, Engine::Graphics, word, |_, _| ());
        let refused = block(&p, made).map_err(|e| e.kind);
        assert_eq!(refused, Err(ErrorKind::InvalidArgument));
    }
    assert_eq!(shared::free_vram(&p, &card), vram);
    assert!(!card.lost());
}

/// Once the scheduler has failed the device has ended: nothing is handed
/// out again, and nothing more is asked of the card.
#[test]
fn an_ended_device_hands_nothing_out_and_asks_nothing_of_the_card() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let va = dev
        .alloc_and_map(&mut space, 1, false, MemType::Uc)
        .unwrap();
    let queue = dev.create_gfx_queue(&mut space, 0).unwrap();
    let mut blk = [VramBlock(0)];
    dev.alloc_blocks(&mut blk, false).unwrap();

    assert!(!dev.ended());
    (dev.platform()).otherwise(Which::Next(What::Scheduler(MES_SCH_API_INV_TLBS)), 1);
    let failed = dev.map(&mut space, &blk, MemType::Uc);
    assert_eq!(failed.map_err(|e| e.kind), Err(ErrorKind::MesFailed));
    assert!(dev.ended());

    let (asked, written) = (dev.platform().choices_made(), dev.platform().trace());
    let refused = |r: Result<(), Error>| assert_eq!(r.map_err(|e| e.kind), Err(ErrorKind::Lost));
    refused(dev.map(&mut space, &blk, MemType::Uc).map(drop));
    refused(
        dev.alloc_and_map(&mut space, 1, false, MemType::Uc)
            .map(drop),
    );
    refused(dev.unmap(&mut space, va, 1));
    refused(dev.unmap_and_free(&mut space, va, 1));
    refused(dev.create_gfx_queue(&mut space, 1).map(drop));
    refused(dev.destroy_gfx_queue(queue, &mut space));
    assert_eq!(dev.platform().dma_freed_reachable(), None);
    refused(dev.alloc_blocks(&mut [VramBlock(0)], false));
    refused(dev.create_address_space().map(drop));
    dev.free_blocks(&blk);
    dev.destroy_address_space(space).unwrap();
    assert_eq!(dev.platform().choices_made(), asked);
    assert!(dev.platform().trace() == written, "the card was written");

    dev.shutdown().unwrap();
}

/// A queue has hung once its fence has stood still with work behind it for
/// `HANG_MS`, counted from the first watch that found it there. One at rest,
/// or moving however slowly, never has. The scheduler takes a hung queue off
/// the card, and the device goes on without it.
#[test]
fn a_queue_hangs_only_when_its_fence_stands_still_with_work_behind_it() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    dev.platform().hold_queues();
    let mut space = dev.create_address_space().unwrap();
    let mut ring = Ring::new(dev.create_gfx_queue(&mut space, 0).unwrap());
    let kind = |r: Result<bool, Error>| r.map_err(|e| e.kind);

    assert_eq!(kind(dev.watch(&mut ring, u32::MAX)), Ok(false));
    for _ in 0..3 {
        dev.submit(&mut ring, &[]).unwrap();
        assert_eq!(kind(dev.watch(&mut ring, u32::MAX)), Ok(true));
        assert_eq!(kind(dev.watch(&mut ring, HANG_MS - 1)), Ok(true));
        dev.platform().run_gpu();
    }
    assert_eq!(kind(dev.watch(&mut ring, u32::MAX)), Ok(false));

    dev.submit(&mut ring, &[]).unwrap();
    assert_eq!(kind(dev.watch(&mut ring, u32::MAX)), Ok(true));
    for _ in 0..3 {
        assert_eq!(kind(dev.watch(&mut ring, 500)), Ok(true));
    }
    assert_eq!(kind(dev.watch(&mut ring, HANG_MS - 1501)), Ok(true));
    assert!(!dev.ended());
    assert_eq!(dev.state().cause, None);
    let hung = dev.watch(&mut ring, 1).unwrap_err();
    assert_eq!(hung.kind, ErrorKind::QueueTimeout);
    assert!(dev.platform().mes_opcodes().contains(&(0, 8)));
    assert_eq!((dev.ended(), dev.state().cause), (false, None));
    assert_eq!(kind(dev.watch(&mut ring, 1)), Err(ErrorKind::Lost));
    let refused = dev.submit(&mut ring, &[]).map_err(|e| e.kind);
    assert_eq!(refused, Err(ErrorKind::Lost));
    let work = Work::Graphics(ring);
    let hung = dev.queue_state(&space, &work);
    assert!(hung.done < hung.submitted);
    assert_eq!(hung.stood_ms, Some(HANG_MS));

    // Another queue runs beside it, and on its slot once it is destroyed.
    let mut beside = Ring::new(dev.create_gfx_queue(&mut space, 1).unwrap());
    dev.destroy_work(work, &mut space).unwrap();
    let mut after = Ring::new(dev.create_gfx_queue(&mut space, 0).unwrap());
    for ring in [&mut beside, &mut after] {
        dev.submit(ring, &[]).unwrap();
        dev.platform().run_gpu();
        assert_eq!(kind(dev.watch(ring, u32::MAX)), Ok(false));
    }
    dev.destroy_gfx_queue(beside.into_queue(), &mut space)
        .unwrap();
    dev.destroy_gfx_queue(after.into_queue(), &mut space)
        .unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

/// A wait is for a number a submission was given, as a sync file is: no
/// submission would ever reach a later one.
#[test]
fn a_wait_for_a_number_not_submitted_is_refused() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let queue = card.create_queue(Engine::Graphics).unwrap();
    let refused = |r: Result<bool, Error>| r.map_err(|e| e.kind);
    assert_eq!(refused(card.wait(&queue, 0, 0)), Ok(true));
    assert_eq!(
        refused(card.wait(&queue, 1, 0)),
        Err(ErrorKind::InvalidArgument)
    );
    let seq = card.submit(&queue, &[]).unwrap();
    assert_eq!(refused(card.wait(&queue, seq, 1_000_000)), Ok(true));
    assert_eq!(
        refused(card.wait(&queue, seq + 1, 0)),
        Err(ErrorKind::InvalidArgument)
    );
    card.destroy_queue(queue).unwrap();
    card.close().unwrap();
}

#[test]
fn the_microcontroller_starts_in_place_of_the_roms_and_answers() {
    let mock = MockPlatform::new(false, true);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    assert!(!mock.psp_loaded_fw_types().contains(&GFX_FW_TYPE_DMUB));
    let kind = |r: Result<_, Error>| r.map_err(|e| e.kind);
    assert_eq!(kind(dev.probe_micro()), Err(ErrorKind::InvalidArgument));

    let free = dev.free_vram_bytes();
    dev.start_micro().unwrap();
    assert_eq!(dev.free_vram_bytes(), free - BLOCK_SIZE);
    let probe = dev.probe_micro().unwrap();
    assert_eq!((probe.version, probe.caps), (MICRO_VERSION, MICRO_CAPS));
    assert_eq!(probe.boot_status, 0x83);

    dev.stop_micro().unwrap();
    assert_eq!(dev.free_vram_bytes(), free);
    assert_eq!(kind(dev.probe_micro()), Err(ErrorKind::InvalidArgument));
    dev.start_micro().unwrap();
    assert_eq!(dev.probe_micro().unwrap(), probe);
    assert_eq!(mock.waits().1, 0, "no wait ran out");
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

#[test]
fn the_microcontrollers_inbox_wraps_to_its_start() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    dev.start_micro().unwrap();
    for _ in 0..DMUB_RB_SIZE / DMUB_RB_CMD_SIZE + 2 {
        assert_eq!(dev.probe_micro().unwrap().caps, MICRO_CAPS);
    }
    assert_eq!(dev.platform().take_refused(), None);
}

#[test]
fn a_microcontroller_that_never_comes_up_is_given_up_on() {
    let mock = MockPlatform::new(false, true);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let free = dev.free_vram_bytes();
    let released = (dev.props().ips)
        .reg_offset(DMU_HWID, dcn::DMCUB_CNTL2)
        .unwrap();
    mock.otherwise(
        Which::Next(What::Write("mmio_write32", released.dword().into(), 0)),
        1,
    );
    let start = dev.start_micro();
    assert_eq!(start.map_err(|e| e.kind), Err(ErrorKind::DisplayTimeout));
    assert_eq!(dev.free_vram_bytes(), free);
    dev.start_micro().unwrap();
    dev.probe_micro().unwrap();
}

#[test]
fn a_firmware_that_will_not_halt_is_reset_as_it_runs() {
    let mock = MockPlatform::new(false, true);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    mock.otherwise(
        Which::Next(What::Firmware(
            "microcontroller side channel",
            DMUB_GPINT__STOP_FW,
        )),
        2,
    );
    dev.start_micro().unwrap();
    assert_eq!(mock.waits().1, 1, "the halt was waited out");
    assert_eq!(dev.probe_micro().unwrap().version, MICRO_VERSION);
}

#[test]
fn a_command_the_microcontroller_does_not_answer_is_not_taken_for_answered() {
    let ask = What::Firmware("microcontroller", DMUB_CMD__QUERY_FEATURE_CAPS);
    let kind = |r: Result<_, Error>| r.map_err(|e| e.kind);
    let mock = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    dev.start_micro().unwrap();

    mock.otherwise(Which::Next(ask), 1);
    assert_eq!(kind(dev.probe_micro()), Err(ErrorKind::Unsupported));
    dev.probe_micro().unwrap();

    mock.otherwise(Which::Next(ask), 2);
    let unread = dev.probe_micro().unwrap_err();
    assert_eq!(unread.kind, ErrorKind::DisplayTimeout);
    let behind = dev.probe_micro().unwrap_err();
    assert_eq!((behind.kind, behind.what), (unread.kind, unread.what));
    assert_eq!(behind.want, unread.want, "nothing more was written");

    dev.stop_micro().unwrap();
    dev.start_micro().unwrap();
    dev.probe_micro().unwrap();
}

#[test]
fn the_microcontrollers_image_says_what_memory_it_wants() {
    let mut blob = vec![0; 4096];
    let len = MockPlatform::new(false, false)
        .load_firmware("dcn_4_0_1_dmcub.bin", &mut blob)
        .unwrap();
    blob.truncate(len);
    let image = MicroImage::parse(&blob).unwrap();
    assert_eq!(image.version, MICRO_VERSION);
    assert_eq!(
        (image.state_bytes, image.trace_bytes, image.shared_bytes),
        (0x1a240, 0x10010, 1280)
    );
    assert_eq!(image.code.len(), len - 256);

    let kind = |blob: &[u8]| MicroImage::parse(blob).map(|_| ()).map_err(|e| e.kind);
    let mut with_data = blob.clone();
    with_data[DMCUB_HDR_V1_0_BSS_DATA_BYTES] = 1;
    assert_eq!(kind(&with_data), Err(ErrorKind::FirmwareMalformed));
    let mut silent = blob.clone();
    silent[len - PSP_FOOTER_BYTES_256 - 16..][..12].fill(0);
    assert_eq!(kind(&silent), Ok(()), "the sizes are not the magic");
    silent[..len - PSP_FOOTER_BYTES_256].fill(0x99);
    assert_eq!(kind(&silent), Err(ErrorKind::FirmwareMalformed));
}

#[test]
fn a_link_trains_through_the_microcontroller_and_drops_cleanly() {
    let mock = MockPlatform::new(false, false);
    let mut sink = super::mock::sink::Sink::monitor(vec![]);
    sink.live_needs = Some((2, 1));
    sink.dpcd.insert(0x600, 2);
    mock.plug(0, 2, Some(sink));

    let mut dev = Device::bring_up(mock.clone()).unwrap();
    dev.start_micro().unwrap();
    assert!(!dev.phy_stands(2).unwrap());

    let caps = block(&mock, super::dp::caps::Caps::read(&mut dev.aux(2).unwrap())).unwrap();
    let link = super::dp::caps::Link {
        lane_mbps: 2700,
        lanes: 4,
    };
    let drive = dev.train_link(2, &caps, link).unwrap();
    assert_eq!(
        drive,
        super::dp::train::Drive {
            swing: 2,
            emphasis: 1,
        }
    );
    assert!(dev.phy_stands(2).unwrap());
    assert!(dev.link_holds(2, link).unwrap());
    assert_eq!(mock.sink(0).unwrap().dpcd.get(&0x600), Some(&1));

    dev.drop_link(2).unwrap();
    assert!(!dev.phy_stands(2).unwrap());
    assert!(!dev.link_holds(2, link).unwrap());
    assert_eq!(mock.sink(0).unwrap().dpcd.get(&0x600), Some(&2));
    dev.drop_link(2).unwrap();

    assert_eq!(mock.take_refused(), None);
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

#[test]
fn a_link_that_fails_or_unplugs_still_leaves_the_phy_taken_down() {
    let mock = MockPlatform::new(false, false);
    let mut sink = super::mock::sink::Sink::monitor(vec![]);
    sink.live_needs = Some((3, 1));
    mock.plug(0, 2, Some(sink));

    let mut dev = Device::bring_up(mock.clone()).unwrap();
    dev.start_micro().unwrap();
    let caps = block(&mock, super::dp::caps::Caps::read(&mut dev.aux(2).unwrap())).unwrap();
    let link = super::dp::caps::Link {
        lane_mbps: 2700,
        lanes: 4,
    };
    let err = dev.train_link(2, &caps, link).unwrap_err();
    assert_eq!(err.kind, ErrorKind::LinkFailed);
    assert!(!dev.link_holds(2, link).unwrap());

    mock.plug(0, 2, None);
    dev.drop_link(2).unwrap();
    assert!(!dev.phy_stands(2).unwrap());
    assert_eq!(mock.take_refused(), None);
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

#[test]
fn the_display_wire_handles_retime_dpms_pulse_replug_and_link_upgrade() {
    let mock = MockPlatform::new(false, true);
    let mut sink = super::mock::sink::Sink::monitor(super::mock::sink::Sink::edid_of(2));
    sink.live_needs = Some((1, 1));
    mock.plug(0, 2, Some(sink));
    mock.display_reg(dcn::HUBPREQ0_REF_FREQ_TO_PIX_FREQ, |_| 176_527);
    mock.display_reg(dcn::HUBPREQ0_BLANK_OFFSET_1, |_| 4488);

    let mut dev = Device::bring_up(mock.clone()).unwrap();
    assert_eq!(dev.display_connector().unwrap(), 2);

    assert!(dev.settle_display(Some((&SVGA_72, SVGA_SURFACE))).unwrap());
    assert_eq!(dev.display().lit.timing, SVGA_72.timing);
    assert!(!mock.psp_loaded_fw_types().contains(&GFX_FW_TYPE_DMUB));

    let before = dev.platform().dal_messages().len();
    assert!(dev.settle_display(Some((&SVGA_72, SVGA_SURFACE))).unwrap());
    assert_eq!(dev.platform().dal_messages().len(), before);
    assert!(!mock.psp_loaded_fw_types().contains(&GFX_FW_TYPE_DMUB));

    assert!(!dev.settle_display(None).unwrap());
    assert!(!dev.display().lit.lit);
    assert!(dev.scan().is_none());
    assert!(!dev.phy_stands(2).unwrap());
    assert_eq!(mock.sink(0).unwrap().dpcd.get(&0x600), Some(&2));
    dev.takes(&SVGA_72).unwrap();

    assert!(dev.settle_display(Some((&SVGA_72, SVGA_SURFACE))).unwrap());
    assert!(dev.display().lit.lit);
    assert!(dev.scan().is_some());
    assert!(dev.phy_stands(2).unwrap());
    let slow = super::dp::caps::Link {
        lane_mbps: 1620,
        lanes: 1,
    };
    assert!(dev.link_holds(2, slow).unwrap());
    let mut fast = SVGA_72;
    fast.timing.pixel_clock_hz = 240_000_000;
    assert!(dev.settle_display(Some((&fast, SVGA_SURFACE))).unwrap());
    let hbr4 = super::dp::caps::Link {
        lane_mbps: 2700,
        lanes: 4,
    };
    assert!(dev.link_holds(2, hbr4).unwrap());
    assert_eq!(dev.display().lit.timing, fast.timing);

    let mut dropped = mock.sink(0).unwrap();
    dropped.dpcd.extend((0x202..).zip([0u8; 6]));
    mock.plug(0, 2, Some(dropped));
    assert!(!dev.link_holds(2, hbr4).unwrap());
    assert!(dev.settle_display(Some((&fast, SVGA_SURFACE))).unwrap());
    assert!(dev.link_holds(2, hbr4).unwrap());
    assert!(dev.display().lit.lit);

    mock.plug(0, 2, None);
    assert!(!dev.settle_display(Some((&fast, SVGA_SURFACE))).unwrap());
    assert!(!dev.display().lit.lit);
    assert!(!dev.phy_stands(2).unwrap());
    let mut replugged = super::mock::sink::Sink::monitor(super::mock::sink::Sink::edid_of(2));
    replugged.live_needs = Some((2, 1));
    replugged.dpcd.insert(0x600, 2);
    mock.plug(0, 2, Some(replugged));
    // 80 ms DisplayPort HPD connect debounce.
    dev.platform().delay_us(80_000);
    assert!(dev.settle_display(Some((&fast, SVGA_SURFACE))).unwrap());
    assert!(dev.display().lit.lit);
    assert!(dev.link_holds(2, hbr4).unwrap());

    assert_eq!(mock.take_refused(), None);
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

#[test]
fn a_mode_is_checked_against_the_sink_as_last_probed() {
    use super::mock::sink::Sink;
    let mock = MockPlatform::new(false, true);
    mock.plug(0, 2, Some(Sink::monitor(Sink::edid_of(2))));
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut fast = SVGA_72;
    fast.timing.pixel_clock_hz = 240_000_000;
    dev.takes(&fast).unwrap();

    // A sink of one lane, which carries SVGA_72 but not `fast`, unprobed.
    let mut narrow = Sink::monitor(Sink::edid_of(2));
    narrow.dpcd.insert(0x002, 0x81);
    mock.plug(0, 2, Some(narrow));
    dev.platform().delay_us(80_000);
    dev.takes(&fast).unwrap();

    dev.edid(&mut [0; 256]).unwrap();
    let err = dev.takes(&fast).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    dev.takes(&SVGA_72).unwrap();

    assert_eq!(mock.take_refused(), None);
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

#[test]
fn a_display_whose_links_all_refuse_to_train_settles_back_dark() {
    let mock = MockPlatform::new(false, true);
    let mut sink = super::mock::sink::Sink::monitor(super::mock::sink::Sink::edid_of(2));
    sink.live_needs = Some((3, 1));
    mock.plug(0, 2, Some(sink));
    mock.display_reg(dcn::HUBPREQ0_REF_FREQ_TO_PIX_FREQ, |_| 176_527);
    mock.display_reg(dcn::HUBPREQ0_BLANK_OFFSET_1, |_| 4488);

    let mut dev = Device::bring_up(mock.clone()).unwrap();
    assert!(!dev.settle_display(None).unwrap());
    let err = dev
        .settle_display(Some((&SVGA_72, SVGA_SURFACE)))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::LinkFailed);
    assert!(!dev.display().lit.lit);
    assert!(!dev.phy_stands(2).unwrap());
    assert_eq!(mock.sink(0).unwrap().dpcd.get(&0x600), Some(&2));
    assert_eq!(mock.take_refused(), None);
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

fn psp_loads(mock: &MockPlatform) -> usize {
    mock.choices()
        .iter()
        .filter(|c| c.what == What::Firmware("psp", GFX_CMD_ID_LOAD_IP_FW))
        .count()
}

#[test]
fn two_video_creators_share_both_commands() {
    let mock = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut a = dev.create_address_space().unwrap();
    let mut b = dev.create_address_space().unwrap();
    let free = dev.free_vram_bytes();
    let before = psp_loads(&mock);
    mock.delay_psp_fences(5000);
    let began = mock.now_us();
    let qa = dev.create_video_queue(&mut a).unwrap();
    assert!(mock.now_us() >= began + 2 * 5000);
    assert_eq!(psp_loads(&mock), before + 2);
    assert!(a.has_video_queues() && !b.has_video_queues());
    let qb = dev.create_video_queue(&mut b).unwrap();
    assert!(a.has_video_queues() && b.has_video_queues());
    assert_eq!(dev.free_vram_bytes(), free - BLOCK_SIZE);
    assert_eq!(psp_loads(&mock), before + 2);
    dev.destroy_video_queue(qa, &mut a).unwrap();
    assert!(!a.has_video_queues() && b.has_video_queues());
    dev.destroy_video_queue(qb, &mut b).unwrap();
    assert!(!b.has_video_queues());
    assert!(dev.watch_video(0).unwrap());
    assert!(!dev.watch_video(VIDEO_IDLE_MS).unwrap());
    assert_eq!(dev.free_vram_bytes(), free);
}

/// A device whose video block is off: cold, or with its firmware loaded
/// when `ram`, so that the next command its start gives the psp is the
/// ram's.
fn video_off(ram: bool) -> Device<MockPlatform> {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    if ram {
        dev.ensure_video().unwrap();
        assert!(dev.watch_video(0).unwrap());
        assert!(!dev.watch_video(VIDEO_IDLE_MS).unwrap());
    }
    dev
}

#[test]
fn a_video_command_in_flight_belongs_to_the_retiring_generation() {
    for ram in [false, true] {
        for handoff in [false, true] {
            let mut dev = video_off(ram);
            let mock = dev.platform().clone();
            // Answered long after the core has given up and the next
            // generation is up, were it still the psp's to answer.
            mock.delay_psp_fences(60_000_000);
            assert_eq!(dev.ensure_video().unwrap_err().kind, ErrorKind::PspTimeout);
            let resets = mock.smu_mode1_resets();
            if handoff {
                assert!(dev.handoff().is_err());
            } else {
                dev.shutdown().unwrap();
            }
            assert_eq!(mock.smu_mode1_resets(), resets + 1);
            mock.delay_psp_fences(0);
            let mut next = Device::bring_up(mock).unwrap();
            let mut space = next.create_address_space().unwrap();
            let q = next.create_video_queue(&mut space).unwrap();
            next.destroy_video_queue(q, &mut space).unwrap();
        }
    }
}

#[test]
fn a_late_video_fence_is_never_reused_after_the_timeout() {
    for ram in [false, true] {
        let mut dev = video_off(ram);
        let mock = dev.platform().clone();
        let free = dev.free_vram_bytes();
        let loads = psp_loads(&mock);
        mock.delay_psp_fences(2_000_100);
        let began = mock.now_us();
        assert_eq!(dev.ensure_video().unwrap_err().kind, ErrorKind::PspTimeout);
        // The psp's 2 s, after the smu's answer to the power-up.
        assert!((2_000_000..2_000_100).contains(&(mock.now_us() - began)));
        assert!(dev.ended());
        mock.delay_us(100);
        assert!(matches!(dev.ensure_video(), Err(e) if e.kind == ErrorKind::Lost));
        assert_eq!(dev.free_vram_bytes(), free - u64::from(ram) * BLOCK_SIZE);
        assert_eq!(psp_loads(&mock), loads + 1);
    }
}

#[test]
fn video_command_rejection_releases_the_block_and_only_retries_the_failed_load() {
    // The psp's two loads as a sound start numbers them: the firmware's,
    // then the ram's.
    let load = What::Firmware("psp", GFX_CMD_ID_LOAD_IP_FW);
    let sound = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(sound.clone()).unwrap();
    let _space = dev.create_address_space().unwrap();
    let up = sound.choices_made();
    dev.ensure_video().unwrap();
    let numbered = (0..).zip(sound.choices()).skip(up as usize);
    let loads: Vec<u64> = numbered
        .filter(|(_, choice)| choice.what == load)
        .map(|(n, _)| n)
        .collect();
    assert_eq!(loads.len(), 2);

    for refused in loads {
        let mock = MockPlatform::new(false, false);
        let mut dev = Device::bring_up(mock.clone()).unwrap();
        let mut space = dev.create_address_space().unwrap();
        let free = dev.free_vram_bytes();
        let loads = psp_loads(&mock);
        mock.otherwise(Which::Number(refused), 1);
        assert!(matches!(dev.ensure_video(), Err(e) if e.kind == ErrorKind::PspFailed));
        assert_eq!(mock.went_otherwise().map(|choice| choice.what), Some(load));
        assert_eq!(dev.free_vram_bytes(), free);
        assert!(!dev.ended());
        let q = dev.create_video_queue(&mut space).unwrap();
        assert_eq!(psp_loads(&mock), loads + 3);
        dev.destroy_video_queue(q, &mut space).unwrap();
    }
}

/// A video block the smu would not power up is powered down again, since
/// the smu may have powered it all the same; one it cannot power down ends
/// the device.
#[test]
fn a_video_block_that_fails_to_power_up_is_powered_down() {
    let up = What::Firmware("smu", PPSMC_MSG_POWERUPVCN);
    let down = What::Firmware("smu", PPSMC_MSG_POWERDOWNVCN);
    let downs = |mock: &MockPlatform| mock.choices().iter().filter(|c| c.what == down).count();

    let mock = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let free = dev.free_vram_bytes();
    mock.otherwise(Which::Next(up), 1);
    let refused = dev.create_video_queue(&mut space).err().map(|e| e.kind);
    assert_eq!(refused, Some(ErrorKind::SmuFailed));
    assert_eq!(downs(&mock), 1);
    assert!(!dev.ended());
    assert_eq!(dev.free_vram_bytes(), free);
    let queue = dev.create_video_queue(&mut space).unwrap();
    dev.destroy_video_queue(queue, &mut space).unwrap();

    let mock = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut space = dev.create_address_space().unwrap();
    mock.otherwise(Which::Next(up), 2);
    let silent = dev.create_video_queue(&mut space).err().map(|e| e.kind);
    assert_eq!(silent, Some(ErrorKind::SmuTimeout));
    assert!(dev.ended());
}

#[test]
fn video_jobs_run_one_at_a_time_in_order() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let queues = [Engine::Video, Engine::Video].map(|e| card.create_queue(e).unwrap());
    for job in 1..=20 {
        for queue in &queues {
            assert_eq!(card.submit(queue, &[]).unwrap(), job);
        }
    }
    for queue in &queues {
        assert!(card.wait(queue, 20, 1_000_000_000).unwrap());
        assert_eq!(queue.completed(), 20);
    }
    mock.assert_never_violated();

    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let seq = card
        .submit(&queues[0], &[video_write(&mem, 0x5eed)])
        .unwrap();
    assert!(card.wait(&queues[0], seq, 1_000_000_000).unwrap());
    assert_eq!(video_written(&mem), 0x5eed);
    let decode: [u32; 8] = framed(
        msg::RADEON_VCN_ENGINE_TYPE_DECODE,
        msg::RDECODE_IB_PARAM_DECODE_BUFFER,
    );
    card.submit(&queues[0], &[video_job(&mem, &decode)])
        .unwrap();
    mock.run_gpu();
    assert_eq!(
        mock.take_refused().as_deref(),
        Some("video decode is not modelled")
    );
}

#[test]
fn refused_alloc_past_a_gigabyte_flushes_the_tables_it_added() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let queue = card.create_queue(Engine::Graphics).unwrap();

    let mut buf = [0u32; 8];
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.write_data(USER_VA_BASE + (1 << 30), &[1], true)
        .unwrap();
    for (i, &dw) in pm4.dwords().iter().enumerate() {
        // SAFETY: `mem` is live and its cpu view spans its blocks.
        unsafe { core::ptr::write_volatile(mem.cpu.cast::<u32>().add(i), dw) };
    }
    let ib = IndirectBuffer {
        va: mem.va,
        dwords: pm4.dwords().len() as u32,
    };
    card.submit(&queue, &[ib]).unwrap();

    let err = card
        .alloc(1024 * BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::OutOfVram);

    mock.run_gpu();
    assert_eq!(mock.read_early(), None);

    card.destroy_queue(queue).unwrap();
    card.free(mem).unwrap();
    card.close().unwrap();
}

#[test]
fn a_hung_video_job_ends_its_queue_and_no_other() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let [hangs, runs] = [Engine::Video, Engine::Video].map(|e| card.create_queue(e).unwrap());
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();

    let nowhere = IndirectBuffer {
        va: 1 << 40,
        dwords: 9,
    };
    let stuck = card.submit(&hangs, &[nowhere]).unwrap();
    let behind = card.submit(&runs, &[video_write(&mem, 1)]).unwrap();
    let hung = card.wait(&hangs, stuck, 3_000_000_000);
    assert_eq!(hung.map_err(|e| e.kind), Err(ErrorKind::QueueTimeout));
    assert_eq!(hangs.completed(), 0);

    assert!(card.wait(&runs, behind, 1_000_000_000).unwrap());
    assert_eq!(video_written(&mem), 1);
    let after = card.submit(&runs, &[video_write(&mem, 2)]).unwrap();
    assert!(card.wait(&runs, after, 1_000_000_000).unwrap());
    assert_eq!(video_written(&mem), 2);

    let refused = card.submit(&hangs, &[]);
    assert_eq!(refused.map_err(|e| e.kind), Err(ErrorKind::QueueTimeout));
    card.destroy_queue(hangs).unwrap();
    card.destroy_queue(runs).unwrap();
    card.free(mem).unwrap();
    assert_eq!(mock.ended_told(), 0);
    mock.assert_never_violated();
    card.close()
        .expect("a card that shuts down as a sound one does");
}

#[test]
fn a_queue_destroyed_with_its_job_hung_leaves_no_mark_behind() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let [hangs, keeps] = [Engine::Video, Engine::Video].map(|e| card.create_queue(e).unwrap());
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let nowhere = IndirectBuffer {
        va: 1 << 40,
        dwords: 9,
    };
    card.submit(&hangs, &[nowhere]).unwrap();
    card.destroy_queue(hangs).unwrap();

    let fresh = card.create_queue(Engine::Video).unwrap();
    let job = card.submit(&fresh, &[video_write(&mem, 1)]).unwrap();
    assert!(card.wait(&fresh, job, 3_000_000_000).unwrap());
    assert_eq!(video_written(&mem), 1);

    card.destroy_queue(fresh).unwrap();
    card.destroy_queue(keeps).unwrap();
    card.free(mem).unwrap();
    assert_eq!(mock.ended_told(), 0);
    mock.assert_never_violated();
    card.close()
        .expect("a card that shuts down as a sound one does");
}

#[test]
fn a_block_not_powered_up_after_a_hang_is_tried_again() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let [hangs, runs] = [Engine::Video, Engine::Video].map(|e| card.create_queue(e).unwrap());
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let nowhere = IndirectBuffer {
        va: 1 << 40,
        dwords: 9,
    };
    let stuck = card.submit(&hangs, &[nowhere]).unwrap();
    let behind = card.submit(&runs, &[video_write(&mem, 1)]).unwrap();
    mock.otherwise(Which::Next(What::Firmware("smu", PPSMC_MSG_POWERUPVCN)), 1);
    let refused = card.wait(&hangs, stuck, 3_000_000_000);
    assert_eq!(refused.map_err(|e| e.kind), Err(ErrorKind::SmuFailed));

    assert!(card.wait(&runs, behind, 1_000_000_000).unwrap());
    assert_eq!(video_written(&mem), 1);
    card.destroy_queue(hangs).unwrap();
    card.destroy_queue(runs).unwrap();
    card.free(mem).unwrap();
    assert_eq!(mock.ended_told(), 0);
    mock.assert_never_violated();
    card.close()
        .expect("a card that shuts down as a sound one does");
}

#[test]
fn a_refused_power_up_after_a_hang_keeps_the_block_owed_to_waiting_jobs() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let [hangs, runs] = [Engine::Video, Engine::Video].map(|e| card.create_queue(e).unwrap());
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let nowhere = IndirectBuffer {
        va: 1 << 40,
        dwords: 9,
    };
    let stuck = card.submit(&hangs, &[nowhere]).unwrap();
    let behind = card.submit(&runs, &[video_write(&mem, 1)]).unwrap();
    mock.otherwise(Which::Next(What::Firmware("smu", PPSMC_MSG_POWERUPVCN)), 1);
    let refused = card.wait(&hangs, stuck, 3_000_000_000);
    assert_eq!(refused.map_err(|e| e.kind), Err(ErrorKind::SmuFailed));

    let mut filled = Vec::new();
    while let Ok(b) = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc) {
        filled.push(b);
    }

    assert!(card.wait(&runs, behind, 1_000_000_000).unwrap());
    assert_eq!(video_written(&mem), 1);
    for b in filled {
        card.free(b).unwrap();
    }
    card.destroy_queue(hangs).unwrap();
    card.destroy_queue(runs).unwrap();
    card.free(mem).unwrap();
    assert_eq!(mock.ended_told(), 0);
    mock.assert_never_violated();
    card.close()
        .expect("a card that shuts down as a sound one does");
}

#[test]
fn a_video_drain_waiter_overtaken_by_another_submit_does_not_hang_the_ring() {
    use std::boxed::Box;

    use super::card::{Card, Open};
    use super::platform::{Driver, FenceWord};
    use super::step;
    use super::sync::{Solo, Token};

    let p = MockPlatform::new(false, false);
    p.hold_queues();
    let card = Card::<Solo>::boxed();
    block(&p, card.bring_up(&p, &mut Token::root(), |_, _| {})).unwrap();
    let mut open_slot = Box::new(core::mem::MaybeUninit::<Open<Solo>>::uninit());
    block(&p, async {
        let mut free = Token::root();
        // SAFETY: `open_slot` lives for the test and is never moved.
        unsafe { card.open(&p, &mut free, open_slot.as_mut_ptr()) }.await
    })
    .unwrap();
    // SAFETY: initialized by `card.open`.
    let open = unsafe { open_slot.assume_init_ref() };

    let [w1, w2] = [(); 2].map(|()| block(&p, FenceWord::alloc(&p)).unwrap());
    let [q1, q2] = [w1, w2].map(|word| {
        let free = &mut Token::root();
        let made = card.create_queue(&p, free, open, Engine::Video, word, |_, _| {});
        block(&p, made).unwrap()
    });

    let s1 = card.submit(&p, &mut Token::root(), open, q1, &[]).unwrap();
    p.video_done_early();

    let mut free = Token::root();
    let mut overtaken = false;
    let mut s2 = 0;
    let ran = step::drive(card.pump(&p, &mut free), || {
        if !overtaken {
            overtaken = true;
            p.run_gpu();
            s2 = card.submit(&p, &mut Token::root(), open, q2, &[]).unwrap();
            p.run_gpu();
        }
        p.wait(p.resume().take(), 0);
    })
    .unwrap();
    assert!(overtaken);
    assert_eq!((w1.read(), w2.read()), (s1, s2));
    assert!(!ran);

    let mut hung = Vec::new();
    let _ = block(
        &p,
        card.watch(&p, &mut Token::root(), open, 0, |id, _, _| hung.push(id)),
    )
    .unwrap();
    assert!(hung.is_empty(), "innocent queue {hung:?} was marked hung");

    block(&p, card.close(&p, &mut Token::root(), open, |_, _, _| {}));
    assert!(block(&p, card.shut_down(&p, &mut Token::root())));
    p.assert_never_violated();
}

#[test]
fn a_stale_video_hang_report_does_not_kill_a_later_job() {
    use super::vcn::v5_0_0::Hung;

    let mock = MockPlatform::new(false, false);
    mock.hold_queues();
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let mut q1 = dev.create_video_queue(&mut space).unwrap();
    let mut q2 = dev.create_video_queue(&mut space).unwrap();

    let stale = Hung {
        start: 1,
        handed: 1,
        why: ErrorKind::QueueTimeout.at("stale hang", 0u8, 0u8),
    };
    dev.submit_video(&mut q1, &[]).unwrap();
    dev.platform().run_gpu();
    assert!(!dev.video_hung_report(stale).unwrap());
    assert!(!dev.video_hung(&q1), "a job done was judged hung");
    assert_eq!(q1.completed(), 1);
    assert!(!dev.pump_video().unwrap());
    dev.submit_video(&mut q2, &[]).unwrap();

    assert!(!dev.video_hung_report(stale).unwrap());
    assert!(!dev.video_hung(&q2), "stale hang report killed innocent q2");

    dev.platform().run_gpu();
    assert!(!dev.pump_video().unwrap());
    dev.destroy_video_queue(q1, &mut space).unwrap();
    dev.destroy_video_queue(q2, &mut space).unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

#[test]
fn a_video_job_ending_at_a_reused_wptr_starts_a_fresh_hang_clock() {
    let mock = MockPlatform::new(false, false);
    mock.hold_queues();
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let mut queue = dev.create_video_queue(&mut space).unwrap();

    dev.submit_video(&mut queue, &[]).unwrap();
    assert!(dev.watch_video(0).unwrap());
    assert!(dev.watch_video(HANG_MS - 1).unwrap());
    dev.platform().run_gpu();
    assert!(!dev.pump_video().unwrap());

    for _ in 0..63 {
        dev.submit_video(&mut queue, &[]).unwrap();
        dev.platform().run_gpu();
        assert!(!dev.pump_video().unwrap());
    }
    dev.submit_video(&mut queue, &[]).unwrap();
    assert!(dev.watch_video(1).unwrap());
    assert!(!dev.video_hung(&queue));

    dev.platform().run_gpu();
    assert!(!dev.pump_video().unwrap());
    dev.destroy_video_queue(queue, &mut space).unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

fn video_job(mem: &Memory, words: &[u32]) -> IndirectBuffer {
    for (i, &w) in words.iter().enumerate() {
        // SAFETY: `mem` is live and its cpu view spans its blocks.
        unsafe { core::ptr::write_volatile(mem.cpu.cast::<u32>().add(i), w) };
    }
    IndirectBuffer {
        va: mem.va,
        dwords: words.len() as u32,
    }
}

pub(crate) fn video_write(mem: &Memory, value: u32) -> IndirectBuffer {
    video_job(mem, &write_memory(mem.va + VIDEO_WRITTEN, value))
}

const VIDEO_WRITTEN: u64 = 0x1000;

pub(crate) fn video_written(mem: &Memory) -> u32 {
    // SAFETY: `mem` is live and its cpu view spans its blocks.
    unsafe { core::ptr::read_volatile(mem.cpu.add(VIDEO_WRITTEN as usize).cast::<u32>()) }
}

#[test]
fn video_jobs_wait_their_turn() {
    let mock = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(mock.clone()).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let mut queues = [0; 2].map(|_| dev.create_video_queue(&mut space).unwrap());
    for (which, seq) in [(0, 1), (1, 1), (0, 2), (0, 3), (1, 2)] {
        let submitted = dev.submit_video(&mut queues[which], &[]);
        assert_eq!(submitted.unwrap(), seq);
    }
    let [mut a, mut b] = queues;
    let full = dev.submit_video(&mut a, &[]);
    assert_eq!(full.map_err(|e| e.kind), Err(ErrorKind::QueueFull));
    assert_eq!(a.submitted(), 3);

    let p = dev.platform().clone();
    let mut irq = dev.irq_handler();
    #[derive(Debug, PartialEq, Eq)]
    struct VideoStep {
        a: u64,
        b: u64,
        traps: usize,
    }
    let (mut done, mut runs) = (Vec::new(), true);
    while runs {
        p.run_gpu();
        let traps = unread(&dev, &mut irq)
            .iter()
            .filter(|e| e.is_video_trap())
            .count();
        runs = dev.pump_video().unwrap();
        done.push(VideoStep {
            a: a.completed(),
            b: b.completed(),
            traps,
        });
    }
    let step = |a, b, traps| VideoStep { a, b, traps };
    assert_eq!(
        done,
        [
            step(1, 0, 1),
            step(1, 1, 1),
            step(2, 1, 1),
            step(3, 1, 1),
            step(3, 2, 1),
        ]
    );

    assert_eq!(dev.submit_video(&mut a, &[]).unwrap(), 4);
    assert_eq!(dev.submit_video(&mut b, &[]).unwrap(), 3);
    dev.destroy_video_queue(b, &mut space).unwrap();
    while dev.pump_video().unwrap() {
        p.run_gpu();
    }
    assert_eq!(a.completed(), 4);
    dev.destroy_video_queue(a, &mut space).unwrap();
    dev.destroy_address_space(space).unwrap();
    mock.assert_never_violated();
    dev.shutdown().unwrap();
}

/// Stopping the video block right after a job finishes must hold off DPG,
/// wait for tiles-off, and flush its register write before powering down;
/// otherwise back-to-back queue lifecycles wedge the block on the next job.
#[test]
fn video_power_cycles_cleanly_back_to_back() {
    let mock = MockPlatform::new(false, false);
    let mut card = Local::open(mock.clone()).unwrap();
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    for cycle in 1..=5u32 {
        let queue = card.create_queue(Engine::Video).unwrap();
        let value = 0x5eed_0000 | cycle;
        let seq = card.submit(&queue, &[video_write(&mem, value)]).unwrap();
        assert!(card.wait(&queue, seq, 1_000_000_000).unwrap());
        assert_eq!(video_written(&mem), value);
        card.destroy_queue(queue).unwrap();
        let dev = card.device();
        assert!(
            dev.watch_video(10 * VIDEO_IDLE_MS).unwrap(),
            "held powered: the time before the first watch was not idle"
        );
        assert!(dev.watch_video(VIDEO_IDLE_MS - 1).unwrap(), "held powered");
        assert!(!dev.watch_video(1).unwrap(), "powered down once idle");
    }
    let loads = |fw| {
        mock.psp_loaded_fw_types()
            .iter()
            .filter(|&&t| t == fw)
            .count()
    };
    assert_eq!(
        loads(GFX_FW_TYPE_VCN),
        1,
        "the firmware once, kept across power"
    );
    assert_eq!(
        loads(GFX_FW_TYPE_VCN0_RAM),
        5,
        "the register list at each start"
    );
    card.free(mem).unwrap();
    mock.assert_never_violated();
    assert_eq!(mock.take_refused(), None);
    card.close().unwrap();
}

#[test]
fn state_shows_vcn_only_while_powered() {
    let mock = MockPlatform::new(false, false);
    let mut dev = Device::bring_up(mock).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let has_vcn = |d: &mut Device<MockPlatform>| {
        d.state()
            .lines()
            .any(|line| std::format!("{line}").starts_with("vcn "))
    };
    assert!(!has_vcn(&mut dev));
    let queue = dev.create_video_queue(&mut space).unwrap();
    assert!(has_vcn(&mut dev));
    dev.destroy_video_queue(queue, &mut space).unwrap();
    assert!(
        has_vcn(&mut dev),
        "held powered a while after its last queue"
    );
    for ms in [0, VIDEO_IDLE_MS] {
        dev.watch_video(ms).unwrap();
    }
    assert!(!has_vcn(&mut dev));
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

/// A wait in the process itself watches the queue it waits on, so a queue
/// hung with no fault ends the wait rather than holding it, and the queue
/// is destroyed as any is.
#[test]
fn a_wait_on_a_hung_queue_ends_with_the_queue() {
    let dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    dev.platform().hold_queues();
    let mut card = Local::from_device(dev).unwrap();
    let queue = card.create_queue(Engine::Graphics).unwrap();
    let seq = card.submit(&queue, &[]).unwrap();
    let waited = card.wait(&queue, seq, 3_000_000_000);
    assert_eq!(waited.map_err(|e| e.kind), Err(ErrorKind::QueueTimeout));
    assert!(!card.device().ended());
    card.close().unwrap();
}

#[test]
fn indirect_buffer_runs_dma_fill_then_copy() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let mem = card.alloc(1, Blocks::Any, MemType::Nc).unwrap();
    let queue = card.create_queue(Engine::Graphics).unwrap();

    let mut ib = [0u32; 32];
    let mut pm4 = Pm4Builder::new(&mut ib);
    pm4.dma_data(mem.va + 0x2000, 0x5a5a_5a5a, 256, true, true)
        .unwrap();
    pm4.dma_data(mem.va + 0x3000, mem.va + 0x2000, 256, false, true)
        .unwrap();
    let ib_dwords = pm4.dwords().len();
    for (i, &dw) in pm4.dwords().iter().enumerate() {
        // SAFETY: `mem` is live and its cpu view spans its blocks.
        unsafe { core::ptr::write_volatile(mem.cpu.add(0x1000).cast::<u32>().add(i), dw) };
    }

    let seq = card
        .submit(
            &queue,
            &[IndirectBuffer {
                va: mem.va + 0x1000,
                dwords: ib_dwords as u32,
            }],
        )
        .unwrap();
    assert!(card.wait(&queue, seq, 1_000_000).unwrap());

    for i in 0..64 {
        // SAFETY: as above.
        let got = unsafe { core::ptr::read_volatile(mem.cpu.add(0x3000).cast::<u32>().add(i)) };
        assert_eq!(got, 0x5a5a_5a5a, "dword {i} of the copy");
    }
    card.destroy_queue(queue).unwrap();
    card.free(mem).unwrap();
    card.close().unwrap();
}

#[test]
fn gfx12_surface_layouts_match_addrlib() {
    use super::gc::v12_0_cb_defs::{
        ADDR_RSRC_TEX_1D, ADDR_RSRC_TEX_2D, ADDR_RSRC_TEX_3D, ADDR3_64KB_2D, ADDR3_LINEAR,
    };
    use super::gc::v12_0_surface::{Dim, Surface, Tiling, layout};
    use super::gc::v12_0_surface_cases::CASES;
    for c in CASES {
        // Depth and stencil surfaces lay out as colour ones of their bytes
        // per element; the cases say so by holding all three.
        let dim = match c.resource {
            ADDR_RSRC_TEX_1D => Dim::D1,
            ADDR_RSRC_TEX_2D => Dim::D2,
            ADDR_RSRC_TEX_3D => Dim::D3,
            r => panic!("resource type {r}"),
        };
        let tiling = match c.swizzle {
            ADDR3_LINEAR => Tiling::Linear,
            ADDR3_64KB_2D => Tiling::Swizzle64K2d,
            m => panic!("swizzle mode {m}"),
        };
        let l = layout(Surface {
            tiling,
            dim,
            bpe: c.bpe,
            samples: c.samples,
            width: c.width,
            height: c.height,
            layers: c.layers,
            levels: c.levels,
        })
        .unwrap();
        let what = std::format!(
            "swizzle={} resource={} samples={} bpe={} {}x{}x{} levels={}",
            c.swizzle,
            c.resource,
            c.samples,
            c.bpe,
            c.width,
            c.height,
            c.layers,
            c.levels,
        );
        assert_eq!(l.bytes, c.bytes, "{what}");
        assert_eq!(l.layer_bytes, c.slice, "{what}");
        assert_eq!(l.align, c.align, "{what}");
        assert_eq!(l.first_in_tail, c.first_in_tail, "{what}");
        for (i, mip) in c.mips.iter().enumerate() {
            let got = l.levels[i];
            assert_eq!(got.offset, mip.offset, "{what} level {i}");
            assert_eq!(got.pitch, mip.pitch, "{what} level {i}");
            assert_eq!(got.height, mip.height, "{what} level {i}");
        }
        for t in c.texels {
            assert_eq!(
                l.texel(t.level, t.slice, t.x, t.y, t.sample),
                Some(t.byte),
                "{what} level {} slice {} ({}, {}) sample {}",
                t.level,
                t.slice,
                t.x,
                t.y,
                t.sample
            );
        }
        for level in 0..c.levels {
            let half = |n: u32| n.div_ceil(1 << level);
            let (w, h) = (half(c.width), half(c.height));
            let slices = match dim {
                Dim::D3 => half(c.layers),
                Dim::D1 | Dim::D2 => c.layers,
            };
            let past = [
                l.texel(level, 0, w, 0, 0),
                l.texel(level, 0, 0, h, 0),
                l.texel(level, slices, 0, 0, 0),
                l.texel(level, 0, 0, 0, c.samples),
            ];
            assert_eq!(past, [None; 4], "{what:?} level {level}");
            assert!(
                l.texel(level, slices - 1, w - 1, h - 1, c.samples - 1)
                    .is_some()
            );
        }
        assert_eq!(l.texel(c.levels, 0, 0, 0, 0), None, "{what:?}");
    }
    let widest = CASES.iter().map(|c| c.width.max(c.height)).max();
    assert_eq!(widest, Some(super::gc::v12_0_surface::MAX_SIDE));
}

#[test]
fn adjacent_allocations_pass_over_holes_too_small() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let a = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let hole = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let c = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let hole_block = card.block_at(hole.va).unwrap().unwrap();
    card.free(hole).unwrap();

    let d = card
        .alloc(2 * BLOCK_SIZE, Blocks::Adjacent, MemType::Nc)
        .unwrap();
    let first = card.block_at(d.va).unwrap().unwrap();
    let second = card.block_at(d.va + BLOCK_SIZE).unwrap().unwrap();
    assert_ne!(first, hole_block, "the hole is too small");
    assert_eq!(second.0, first.0 + 1, "the blocks are adjacent");
    for m in [a, c, d] {
        card.free(m).unwrap();
    }
    card.close().unwrap();
}

#[test]
fn allocations_take_scattered_blocks_behind_one_cpu_view() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let a = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let hole = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let c = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let hole_block = card.block_at(hole.va).unwrap().unwrap();
    card.free(hole).unwrap();

    let d = card
        .alloc(2 * BLOCK_SIZE, Blocks::Any, MemType::Nc)
        .unwrap();
    let first = card.block_at(d.va).unwrap().unwrap();
    let second = card.block_at(d.va + BLOCK_SIZE).unwrap().unwrap();
    assert_eq!(first, hole_block, "the hole is reused");
    assert_ne!(
        second.0,
        first.0 + 1,
        "the second block is not the next one"
    );

    let words = d.cpu.cast::<u32>();
    let seam = (BLOCK_SIZE / 4) as usize - 2;
    for i in 0..4 {
        // SAFETY: `d` is live; its view spans both blocks.
        unsafe { words.add(seam + i).write_volatile(0xa0 + i as u32) };
    }
    let queue = card.create_queue(Engine::Graphics).unwrap();
    let mut buf = [0u32; 8];
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.dma_data(d.va, d.va + seam as u64 * 4, 16, false, true)
        .unwrap();
    for (i, &dw) in pm4.dwords().iter().enumerate() {
        // SAFETY: `d` is live; its view spans both blocks.
        unsafe { words.add(1024 + i).write_volatile(dw) };
    }
    let seq = card
        .submit(
            &queue,
            &[IndirectBuffer {
                va: d.va + 4096,
                dwords: pm4.dwords().len() as u32,
            }],
        )
        .unwrap();
    assert!(card.wait(&queue, seq, 1_000_000).unwrap());
    for i in 0..4 {
        // SAFETY: as above.
        assert_eq!(unsafe { words.add(i).read_volatile() }, 0xa0 + i as u32);
    }
    let p = card.device().platform();
    assert_eq!(
        p.vram_read32(second.at(0)),
        0xa2,
        "the view's second block is that block"
    );

    card.destroy_queue(queue).unwrap();
    for m in [a, c, d] {
        card.free(m).unwrap();
    }
    card.close().unwrap();
}

/// A raw buffer descriptor holds the bytes mesa's `ac_build_raw_buffer_descriptor`
/// builds for gfx12, worked from its source: word 0 the address's low bits,
/// word 1 its high bits (stride and swizzle 0), word 2 the byte count, and
/// word 3 the swizzle x,y,z,w (sq_sel 4..7 at bits 0, 3, 6, 9), format
/// 32_FLOAT (22 at bit 12) and the raw bounds check (3 at bit 28): 0x30016fac.
#[test]
fn raw_buffer_descriptor_matches_mesas_gfx12_rule() {
    use super::gc::v12_0_regs::SQ_OOB_COMPLETE;
    use super::gc::v12_0_rsrc::raw_buffer;
    use super::gc::v12_0_rsrc_defs::OOB_SELECT_RAW;
    // The kernel's and mesa's names for the bounds check are one value.
    assert_eq!(SQ_OOB_COMPLETE, OOB_SELECT_RAW);
    assert_eq!(
        raw_buffer(0x0000_8123_4567_8900, 0x1234),
        [0x4567_8900, 0x0000_8123, 0x1234, 0x3001_6fac]
    );
}

/// The attribute ring's descriptor strides 16 bytes per parameter, at least
/// one (radv's `load_ring_attr_amd`): with a stride of 0 no attribute
/// reached the ring on the card. Word 1 holds the stride at bit 16 beside
/// 16-byte swizzling (3 at bit 30); word 3 is what drew equal to radv.
#[test]
fn attribute_ring_strides_by_its_parameters() {
    use super::gc::v12_0_rsrc::attr_ring;
    let desc = |params| attr_ring(0x1_0020_0000, 0xa8_0000, params);
    assert_eq!(desc(1), [0x0020_0000, 0xc010_0001, 0xa8_0000, 0x0043_ffac]);
    assert_eq!(desc(0)[1], 0xc010_0001);
    assert_eq!(desc(3)[1], 0xc030_0001);
}

/// A texel buffer descriptor is radv's `radv_make_texel_buffer_descriptor`
/// for gfx12, worked from its source and mesa's database: a bgra8 view of
/// 4 KiB at 0x80_0000_1000 has the stride 4 (bit 16) beside the address's
/// high bits, 0x400 elements, the format's swizzle z,y,x,w (sq_sel 6, 5, 4,
/// 7), format 8_8_8_8_UNORM (42 at bit 12) and structured bounds (1 at bit
/// 28).
#[test]
fn texel_buffer_descriptor_matches_radvs_gfx12_rule() {
    use super::gc::v12_0_rsrc::texel_buffer;
    assert_eq!(
        texel_buffer(0x80_0000_1000, 0x1000, 4, 42, [2, 1, 0, 3]),
        [0x0000_1000, 0x0004_0080, 0x400, 0x1002_af2e]
    );
}

/// Image descriptors are mesa's gfx12 texture descriptors, worked from
/// `ac_build_gfx12_texture_descriptor` with mesa's own database. A view of
/// levels 2..4 and layers 1..2 of a 1000x700, 10-level, 3-layer rgba8
/// (format 42) 64 KiB 2d image at 0x12_3456_0000: word 1 has MAX_MIP 9 (bit
/// 12), the format (bit 17), BASE_LEVEL 2 (bit 25) and width-1's low bits 3
/// (bit 30); word 2 the rest of 999 and height-1 699 (bit 14); word 3 the
/// selectors 4..7, LAST_LEVEL 4 (bit 15), swizzle mode 3 (bit 20) and type
/// 2D_ARRAY (13 at bit 28); word 4 the last layer 2 and BASE_ARRAY 1 (bit
/// 16); PERF_MOD 4 (bit 20) and the 256-byte uncompressed block (bit 15).
/// A linear bgra8 100x60 image of one level and layer gives its 128-texel
/// pitch in DEPTH, reads z,y,x,w, and takes border swizzle ZYXW (4 at bit
/// 25) as 2D (9).
#[test]
fn image_descriptors_match_mesas_gfx12_rule() {
    use super::gc::v12_0_regs::{SQ_RSRC_IMG_2D, SQ_RSRC_IMG_2D_ARRAY};
    use super::gc::v12_0_rsrc::{ImageView, border_swizzle, image};
    use super::gc::v12_0_surface::Tiling;
    let tiled = ImageView {
        va: 0x12_3456_0000,
        tiling: Tiling::Swizzle64K2d,
        format: 42,
        swizzle: [0, 1, 2, 3],
        border_swizzle: border_swizzle([0, 1, 2, 3]),
        dim: SQ_RSRC_IMG_2D_ARRAY,
        width: 1000,
        height: 700,
        samples: 1,
        levels: 10,
        base_level: 2,
        last_level: 4,
        base_layer: 1,
        last_layer: 2,
        uav3d: false,
        no_edge_clamp: false,
        pitch: None,
    };
    assert_eq!(
        image(&tiled),
        [
            0x1234_5600,
            0xc454_9000,
            0x00ae_c0f9,
            0xd032_0fac,
            0x0001_0002,
            0x0040_0000,
            0x8000,
            0
        ]
    );
    let linear = ImageView {
        va: 0x1000_0000,
        tiling: Tiling::Linear,
        swizzle: [2, 1, 0, 3],
        border_swizzle: border_swizzle([2, 1, 0, 3]),
        dim: SQ_RSRC_IMG_2D,
        width: 100,
        height: 60,
        levels: 1,
        base_level: 0,
        last_level: 0,
        base_layer: 0,
        last_layer: 0,
        uav3d: false,
        pitch: Some(128),
        ..tiled
    };
    let d = image(&linear);
    assert_eq!((d[3], d[4]), (0x9800_0f2e, 0x7f));
}

/// Sampler descriptors are mesa's gfx12 ones (`ac_build_sampler_descriptor`),
/// worked from its source and mesa's database: wrap x, mirror y (1 at bit
/// 3), border z (6 at bit 6); 16x anisotropy as ratio 4 (bit 9), threshold
/// 2 (bit 16) and bias 4 (bit 21); compare less (1 at bit 12); lods 0.5 and
/// 17 (clamped from 20) as 8.8 fixed point (bits 0 and 13); bias -1.5 as
/// signed 8.8 in 14 bits; aniso bilinear both ways (3 at bits 20 and 22),
/// linear mips (2 at bit 26), the single-level anisotropy override (bit
/// 29), perf mip 4 + 6 split over bits 30-31 and the next word's 0-1; and
/// opaque white (2 at bit 30). A bias past either end stops there: 31
/// levels are 0x1f00, and -32 are -0x2000, whose low 14 bits are 0x2000. A
/// colour of the sampler's own is type 3 with its table slot from bit 18.
#[test]
fn sampler_descriptors_match_mesas_gfx12_rule() {
    use super::gc::v12_0_regs as r;
    use super::gc::v12_0_rsrc::{Sampler, sampler};
    let s = Sampler {
        clamp: [r::SQ_TEX_WRAP, r::SQ_TEX_MIRROR, r::SQ_TEX_CLAMP_BORDER],
        max_aniso_ratio: 4,
        depth_compare: r::SQ_TEX_DEPTH_COMPARE_LESS,
        unnormalized: false,
        cube_wrap: true,
        trunc_coord: false,
        filter_mode: r::SQ_IMG_FILTER_MODE_BLEND,
        mag_filter: r::SQ_TEX_XY_FILTER_ANISO_BILINEAR,
        min_filter: r::SQ_TEX_XY_FILTER_ANISO_BILINEAR,
        mip_filter: r::SQ_TEX_MIP_FILTER_LINEAR,
        min_lod: 128,
        max_lod: 20 << 8,
        lod_bias: -384,
        border_color_type: r::SQ_TEX_BORDER_COLOR_OPAQUE_WHITE,
        border_color_ptr: 0,
    };
    assert_eq!(
        sampler(&s),
        [0x0082_1988, 0x0220_0080, 0xa8f0_3e80, 0x8000_0002]
    );
    let bias = |lod_bias| sampler(&Sampler { lod_bias, ..s })[2] & 0x3fff;
    assert_eq!((bias(40 << 8), bias(-40 << 8)), (0x1f00, 0x2000));
    let own = Sampler {
        border_color_type: r::SQ_TEX_BORDER_COLOR_REGISTER,
        border_color_ptr: 0xabc,
        ..s
    };
    assert_eq!(sampler(&own)[3], 0xeaf0_0002);
}

/// Colour target registers hold what mesa's gfx12 rules give, worked from
/// `ac_init_cb_surface` and its gfx12 half with mesa's own register database
/// (not the kernel headers the code reads). A 100x60 linear bgra8 target at
/// 0x8123_4567_8900 rows its 128-texel pitch (MIP0_WIDTH 127, height 59),
/// swaps alt (1 at bit 11), clamps blends as unorm (bit 15), and sits at
/// base va >> 8 with 0x81 above it. A 64 KiB 2d r32 uint target reads its
/// true width 100, bypasses blending (bit 16), rounds (bit 18), forces
/// destination alpha to one, and has swizzle mode 3 at bit 15. Level 3 and
/// layers 2 to 4 of a 9-level, 6-layer 64 KiB 2d rgba32 float target keep
/// the surface's base and true width: slice start 2 and max 4 (bit 14),
/// mip level 3, last layer index 5 and last level 8 (bit 19).
#[test]
fn color_target_registers_match_mesas_gfx12_rules() {
    use super::gc::v12_0_cb::{ColorEncoding, ColorTarget, color_target};
    use super::gc::v12_0_cb_defs as e;
    use super::gc::v12_0_surface::Tiling;
    let enc = |format, number, swap, no_alpha| ColorEncoding {
        format,
        number,
        swap,
        no_alpha,
    };
    let bgra8 = enc(e::COLOR_8_8_8_8, e::NUMBER_UNORM, e::SWAP_ALT, false);
    let r32ui = enc(e::COLOR_32, e::NUMBER_UINT, e::SWAP_STD, true);
    let rgba32f = enc(e::COLOR_32_32_32_32, e::NUMBER_FLOAT, e::SWAP_STD, false);
    let target = |format: ColorEncoding, tiling, va| ColorTarget {
        format,
        dim: super::gc::v12_0_surface::Dim::D2,
        tiling,
        pitch: (tiling == Tiling::Linear).then_some(128),
        width: 100,
        height: 60,
        samples: 1,
        levels: 1,
        layers: 1,
        level: 0,
        first_layer: 0,
        last_layer: 0,
        va,
    };
    let values = |t| color_target(&t, 0).map(|(_, v)| v);
    // BASE, VIEW, VIEW2, ATTRIB, FDCC_CONTROL, ATTRIB2, ATTRIB3, BASE_EXT, INFO.
    assert_eq!(
        values(target(bgra8, Tiling::Linear, 0x8123_4567_8900)),
        [
            0x2345_6789,
            0,
            0,
            0,
            0x1000_0004,
            0x007f_003b,
            0x0100_0000,
            0x81,
            0x0002_880a
        ]
    );
    assert_eq!(
        values(target(r32ui, Tiling::Swizzle64K2d, 0x12_3456_0000)),
        [
            0x1234_5600,
            0,
            0,
            4,
            0x1000_0004,
            0x0063_003b,
            0x0101_8000,
            0,
            0x0007_0404
        ]
    );
    let deep = ColorTarget {
        levels: 9,
        layers: 6,
        level: 3,
        first_layer: 2,
        last_layer: 4,
        ..target(rgba32f, Tiling::Swizzle64K2d, 0x12_3456_0000)
    };
    let v = values(deep);
    assert_eq!(
        [v[0], v[1], v[2], v[5], v[6]],
        [0x1234_5600, 0x0001_0002, 3, 0x0063_003b, 0x0141_8005]
    );
    let five = color_target(&deep, 5);
    assert_eq!(five.map(|(_, v)| v), color_target(&deep, 0).map(|(_, v)| v));
    // Target 5's registers, as gc_12_0_0_offset.h places them.
    let regs = five.map(|(r, _)| r.offset());
    assert_eq!(
        [regs[0], regs[1], regs[7], regs[8]],
        [0x0345, 0x0346, 0x0395, 0x03b5]
    );
}

/// Depth target registers hold what mesa's gfx12 rules give, worked from
/// `ac_init_gfx12_ds_surface` and radv's gfx12 emission with mesa's own
/// register database. Level 2 and layers 1 to 3 of a 5-level 100x60 d32s8
/// surface at 0x8123_4560_0000, stencil 4 MiB on, stencil read-only: slice
/// start 1 and max 3 (bit 16); mip 2 at bit 26 with stencil read-only (bit
/// 25); centroids the gfx10.3 way (1 at bit 27); x and y max 99 and 59;
/// z format 32 float (3) in swizzle mode 3 (bit 4) with last level 4 (bit
/// 15); stencil 8 (1) in mode 3 with tile stencil off (bit 29); every base
/// va >> 8 with 0x81 in its high register; hiz off.
#[test]
fn depth_target_registers_match_mesas_gfx12_rules() {
    use super::gc::v12_0_cb_defs::Z_32_FLOAT;
    use super::gc::v12_0_db::{DepthTarget, depth_target};
    let t = DepthTarget {
        format: Z_32_FLOAT,
        stencil: true,
        width: 100,
        height: 60,
        samples: 1,
        levels: 5,
        level: 2,
        first_layer: 1,
        last_layer: 3,
        va: 0x8123_4560_0000,
        stencil_va: 0x8123_4600_0000,
        depth_read_only: false,
        stencil_read_only: true,
    };
    // VIEW, VIEW1, OVERRIDE2, SIZE_XY, Z_INFO, STENCIL_INFO, then z read and
    // write bases, stencil read and write bases (each low then high), hiz.
    assert_eq!(
        depth_target(&t).map(|(_, v)| v),
        [
            0x0003_0001,
            0x0a00_0000,
            0x0800_0000,
            0x003b_0063,
            0x0002_0033,
            0x2000_0031,
            0x2345_6000,
            0x81,
            0x2345_6000,
            0x81,
            0x2346_0000,
            0x81,
            0x2346_0000,
            0x81,
            0
        ]
    );
    let override2 = |samples| depth_target(&DepthTarget { samples, ..t })[2].1;
    assert_eq!(override2(2), 0x0800_0000);
    assert_eq!(override2(4), 0x0800_0100);
    assert_eq!(override2(8), 0x0800_0100);
}

/// Three draws whose arguments lie 20 bytes apart, as radv's
/// `radv_cs_emit_indirect_draw_packet` writes its multi form
/// (`PKT3(.., 8)`): no data offset, the registers the first vertex and
/// first instance go to, no draw index and no count in memory, the count,
/// no count address, the stride, and where indices come from: generated
/// (2), or the index buffer (0).
#[test]
fn an_indirect_draw_is_radvs_multi_packet() {
    let mut buf = [0u32; 10];
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.draw_indirect_multi(false, (0x93, 0x94), 3, 20, None)
        .unwrap();
    assert_eq!(
        pm4.dwords(),
        [0xc008_2c00, 0, 0x93, 0x94, 0, 3, 0, 0, 20, 2]
    );
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.draw_indirect_multi(true, (0x93, 0), 1, 20, Some(0x1_2345_6780))
        .unwrap();
    assert_eq!(
        pm4.dwords(),
        [
            0xc008_3800,
            0,
            0x93,
            0,
            0x4000_0000,
            1,
            0x2345_6780,
            1,
            20,
            0
        ]
    );
    let mut pm4 = Pm4Builder::new(&mut buf);
    pm4.load_context_reg_index(0x2cb, 1, 0x2_0000_0100).unwrap();
    pm4.draw_index_auto_opaque().unwrap();
    assert_eq!(
        pm4.dwords(),
        [0xc003_9f00, 0x0000_0100, 2, 0x2cb, 1, 0xc001_2d00, 0, 0x42]
    );
}

#[test]
fn compute_barrier_matches_gfx12_pws_cs_done_sequence() {
    let mut words = [0u32; 24];
    let mut pm4 = super::pm4::Pm4Builder::new(&mut words);
    pm4.compute_barrier().unwrap();
    // RELEASE_MEM(CS_DONE=0x2f, EVENT_INDEX=shader_done(6), PWS_ENABLE=1),
    // then ACQUIRE_MEM(PWS_STAGE_SEL=CP_ME(5), PWS_COUNTER_SEL=CS_SELECT(2),
    // PWS_ENA2=1, PWS_ENA=1, GCR_CNTL=GLK_INV|GLV_INV).
    assert_eq!(
        pm4.dwords(),
        &[
            0xc006_4900,
            0x8000_062f,
            0x0000_0000,
            0x0000_0000,
            0x0000_0000,
            0x0000_0000,
            0x0000_0000,
            0x0000_0000,
            0xc006_5800,
            0x0002_a800,
            0xffff_ffff,
            0x01ff_ffff,
            0x0000_0000,
            0x0000_0000,
            0x8000_0000,
            0x0000_0180,
        ]
    );
    let mut exec_only = [0u32; 8];
    let mut pm4 = super::pm4::Pm4Builder::new(&mut exec_only);
    pm4.compute_acquire(false).unwrap();
    assert_eq!(pm4.dwords()[7], 0);
}

/// A submission takes as many buffers as the ring holds with its preamble
/// and one unit kept free, two to a unit, and one more is refused.
#[test]
fn a_submission_takes_the_ring_less_its_preamble_and_no_more() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    dev.platform().hold_queues();
    let mut space = dev.create_address_space().unwrap();
    let mut ring = Ring::new(dev.create_gfx_queue(&mut space, 0).unwrap());
    let most = (GFX_RING_BYTES as usize / 4 / 16 - 2) * 2;
    let ib = IndirectBuffer {
        va: USER_VA_BASE,
        dwords: 1,
    };
    let refused = dev.submit(&mut ring, &vec![ib; most + 1]);
    assert_eq!(refused.map_err(|e| e.kind), Err(ErrorKind::InvalidArgument));
    // Its number is where it ends: a unit for the preamble, and its buffers'.
    assert_eq!(
        dev.submit(&mut ring, &vec![ib; most]),
        Ok(1 + most as u64 / 2)
    );

    // A space is not taken apart under its queue.
    let pasid = space.pasid;
    let refused = dev.destroy_address_space_in_place(&mut space);
    assert_eq!(refused.map_err(|e| e.kind), Err(ErrorKind::InvalidArgument));
    assert_eq!(space.pasid, pasid);
    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

/// A RELEASE_MEM whose data select is none writes nothing, as the barrier
/// packets' end-of-pipe event is: its address 0 is no write that faults.
#[test]
fn a_release_that_sends_no_data_writes_nothing() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let mem = card.alloc(1, Blocks::Any, MemType::Nc).unwrap();
    let queue = card.create_queue(Engine::Graphics).unwrap();
    let mut words = [0u32; 32];
    let mut ib = Pm4Builder::new(&mut words);
    ib.graphics_barrier().unwrap();
    for (i, &dw) in ib.dwords().iter().enumerate() {
        // SAFETY: `mem` is live and its cpu view spans its blocks.
        unsafe { core::ptr::write_volatile(mem.cpu.cast::<u32>().add(i), dw) };
    }
    let before = card.device().platform().interrupts_raised();
    let ibs = [IndirectBuffer {
        va: mem.va,
        dwords: ib.dwords().len() as u32,
    }];
    let seq = card.submit(&queue, &ibs).unwrap();
    assert!(card.wait(&queue, seq, 1_000_000).unwrap());
    let raised = card.device().platform().interrupts_raised() - before;
    assert_eq!(raised, 1, "the fence's end of pipe, and no fault");
    card.destroy_queue(queue).unwrap();
    card.free(mem).unwrap();
    card.close().unwrap();
}

/// A space destroyed twice gives back nothing the second time: a space
/// made between keeps its pages.
#[test]
fn a_space_destroyed_twice_gives_back_nothing_more() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut a = dev.create_address_space().unwrap();
    dev.destroy_address_space_in_place(&mut a).unwrap();
    let b = dev.create_address_space().unwrap();
    dev.destroy_address_space_in_place(&mut a).unwrap();
    let c = dev.create_address_space().unwrap();
    let held = [b.root, b.proc_ctx];
    assert!(!held.contains(&c.root) && !held.contains(&c.proc_ctx));
    dev.destroy_address_space(c).unwrap();
    dev.destroy_address_space(b).unwrap();
    dev.shutdown().unwrap();
}

/// Every buffer of a submission runs, in the order given: three, so two
/// share a unit and one starts the next. Each marks its own word, and all
/// write one word in turn, which the last leaves.
#[test]
fn every_buffer_of_a_submission_runs_in_order() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let mem = card.alloc(1, Blocks::Any, MemType::Nc).unwrap();
    let queue = card.create_queue(Engine::Graphics).unwrap();
    let word = |i: usize| mem.va + 0x1000 + 4 * i as u64;
    let shared = mem.va + 0x1100;
    let mut ibs = [IndirectBuffer { va: 0, dwords: 0 }; 3];
    for (i, ib) in ibs.iter_mut().enumerate() {
        let mut words = [0u32; 16];
        let mut b = Pm4Builder::new(&mut words);
        b.write_data(word(i), &[i as u32 + 1], false).unwrap();
        b.write_data(shared, &[i as u32 + 1], false).unwrap();
        let at = 0x100 * i;
        for (k, &dw) in b.dwords().iter().enumerate() {
            // SAFETY: `mem` is live and its cpu view spans its blocks.
            unsafe { core::ptr::write_volatile(mem.cpu.cast::<u32>().add(at / 4 + k), dw) };
        }
        *ib = IndirectBuffer {
            va: mem.va + at as u64,
            dwords: b.dwords().len() as u32,
        };
    }
    let seq = card.submit(&queue, &ibs).unwrap();
    assert!(card.wait(&queue, seq, 1_000_000).unwrap());
    // SAFETY: as above.
    let read = |va: u64| unsafe {
        core::ptr::read_volatile(mem.cpu.cast::<u32>().add(((va - mem.va) / 4) as usize))
    };
    assert_eq!([read(word(0)), read(word(1)), read(word(2))], [1, 2, 3]);
    assert_eq!(read(shared), 3);
    card.destroy_queue(queue).unwrap();
    card.free(mem).unwrap();
    card.close().unwrap();
}

#[test]
fn gpu_write_to_ring_or_wptr_is_refused() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let client_va = dev
        .alloc_and_map(&mut space, 1, false, MemType::Uc)
        .unwrap();
    let client_blk = space
        .mapped_block(dev.platform(), client_va)
        .unwrap()
        .unwrap();
    let queue = dev.create_gfx_queue(&mut space, 0).unwrap();

    let pde0 = space
        .read_pdb0_entry(dev.platform(), queue.base_va)
        .unwrap()
        .unwrap();
    assert_eq!(pde0 & AMDGPU_PTE_VALID, AMDGPU_PTE_VALID);
    assert_eq!(pde0 & AMDGPU_PDE_PTE_GFX12, 0);
    let ptb = space
        .mapped_ptb(dev.platform(), queue.base_va)
        .unwrap()
        .unwrap();
    let read_pte = |page: u64| dev.platform().vram_read64(ptb.at(page * 8));
    let ring_pte = read_pte(0);
    assert_eq!(ring_pte & AMDGPU_PTE_WRITEABLE, 0);
    assert_eq!(
        ring_pte & (AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE | AMDGPU_PTE_EXECUTABLE),
        AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE | AMDGPU_PTE_EXECUTABLE
    );
    let wptr_pte = read_pte(0x11);
    assert_eq!(wptr_pte & AMDGPU_PTE_WRITEABLE, 0);
    assert_eq!(
        wptr_pte & (AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE),
        AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE
    );
    let fence_pte = read_pte(0x12);
    assert_eq!(
        fence_pte & (AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE),
        AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE
    );
    assert_eq!(read_pte(0x40), 0, "unused queue block pages stay unmapped");

    let mut ring = Ring::new(queue);

    let mut ib_words = [0u32; 32];
    let mut ib = Pm4Builder::new(&mut ib_words);
    ib.write_data(ring.queue().ring_va() + 0x1000, &[0xdead_beef], false)
        .unwrap();
    ib.dma_data(ring.queue().ring_va() + 0x2000, 0xface_b00c, 4, true, true)
        .unwrap();
    ib.write_data(ring.queue().wptr_va(), &[0xbad0_c0de], false)
        .unwrap();
    ib.write_data(client_va + 64, &[0x1234_5678], false)
        .unwrap();
    for (i, &dw) in ib.dwords().iter().enumerate() {
        dev.platform()
            .vram_write32(client_blk.at(0x1000 + (i as u64) * 4), dw);
    }

    let seq = dev
        .submit(
            &mut ring,
            &[IndirectBuffer {
                va: client_va + 0x1000,
                dwords: ib.dwords().len() as u32,
            }],
        )
        .unwrap();
    dev.platform().run_gpu();
    assert!(ring.completed() >= seq);

    assert_eq!(
        dev.platform().vram_read32(client_blk.at(64)),
        0x1234_5678,
        "control write to writable client memory must land"
    );
    assert_eq!(
        dev.platform().vram_read32(ring.queue().ring_dword(0x400)),
        0,
        "WRITE_DATA to read-only ring page must be refused"
    );
    assert_eq!(
        dev.platform().vram_read32(ring.queue().ring_dword(0x800)),
        0,
        "DMA_DATA to read-only ring page must be refused"
    );
    assert_ne!(
        dev.platform().vram_read32(ring.queue().wptr_vram()),
        0xbad0_c0de,
        "WRITE_DATA to read-only wptr page must be refused"
    );

    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    dev.unmap_and_free(&mut space, client_va, 1).unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

#[test]
fn compute_eop_requires_execute_permission() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut irq = dev.irq_handler();
    let mut space = dev.create_address_space().unwrap();
    let queue = dev.create_compute_queue(&mut space, 0).unwrap();
    let base_va = queue.base_va;
    let ptb = space.mapped_ptb(dev.platform(), base_va).unwrap().unwrap();
    let read_pte = |page: u64| dev.platform().vram_read64(ptb.at(page * 8));

    let rwx = AMDGPU_PTE_VALID | AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE | AMDGPU_PTE_EXECUTABLE;
    assert_eq!(read_pte(0x13) & rwx, rwx, "compute EOP page must be rwx");
    assert_eq!(read_pte(0x20), 0, "compute shadow pages stay unmapped");

    let mut ring = Ring::new(queue);
    let seq1 = dev.submit(&mut ring, &[]).unwrap();
    dev.platform().run_gpu();
    assert!(ring.completed() >= seq1);
    assert_ne!(
        dev.platform()
            .vram_read32(ring.queue().mem_block.at(0x1_0000)),
        0,
        "MEC must report updated rptr"
    );

    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; 16];
    let _ = irq.poll(&PlatformIrqIo(dev.platform()), &mut events);

    let eop_pte = read_pte(0x13);
    dev.platform()
        .vram_write64(ptb.at(0x13 * 8), eop_pte & !AMDGPU_PTE_EXECUTABLE);

    let _seq2 = dev.submit(&mut ring, &[]).unwrap();
    dev.platform().run_gpu();
    assert_eq!(
        ring.completed(),
        seq1,
        "compute queue must stall on EOP permission fault"
    );
    let drained = irq.poll(&PlatformIrqIo(dev.platform()), &mut events);
    assert!(
        events[..drained.events]
            .iter()
            .any(|e| e.is_gfx_vm_fault() && e.fault_va() == base_va + 0x1_3000),
        "non-executable compute EOP page must raise UTCL2 fault at base_va + 0x13000"
    );

    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

#[test]
fn empty_submit_bad_ib_and_forged_fence_stay_harmless() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let client_va = dev
        .alloc_and_map(&mut space, 1, false, MemType::Uc)
        .unwrap();
    let client_blk = space
        .mapped_block(dev.platform(), client_va)
        .unwrap()
        .unwrap();
    let queue = dev.create_gfx_queue(&mut space, 0).unwrap();
    let mut ring = Ring::new(queue);

    let s1 = dev.submit(&mut ring, &[]).unwrap();
    assert_eq!(s1, 2);
    dev.platform().run_gpu();
    assert_eq!(ring.completed(), 2);

    for bad in [
        IndirectBuffer {
            va: client_va + 2,
            dwords: 4,
        },
        IndirectBuffer {
            va: client_va,
            dwords: 0,
        },
        IndirectBuffer {
            va: client_va,
            dwords: 1 << 20,
        },
    ] {
        assert_eq!(
            dev.submit(&mut ring, &[bad]).map_err(|e| e.kind),
            Err(ErrorKind::InvalidArgument)
        );
    }
    let too_many = vec![
        IndirectBuffer {
            va: client_va,
            dwords: 1,
        };
        5000
    ];
    assert_eq!(
        dev.submit(&mut ring, &too_many).map_err(|e| e.kind),
        Err(ErrorKind::InvalidArgument)
    );

    let mut ib_words = [0u32; 16];
    let mut ib = Pm4Builder::new(&mut ib_words);
    ib.write_data(ring.queue().fence_va(), &[u32::MAX, u32::MAX], false)
        .unwrap();
    for (i, &dw) in ib.dwords().iter().enumerate() {
        dev.platform()
            .vram_write32(client_blk.at((i as u64) * 4), dw);
    }
    let s2 = dev
        .submit(
            &mut ring,
            &[IndirectBuffer {
                va: client_va,
                dwords: ib.dwords().len() as u32,
            }],
        )
        .unwrap();
    assert_eq!(s2, 4);
    ring.queue().fence.write(u64::MAX);
    let s3 = dev.submit(&mut ring, &[]).unwrap();
    assert_eq!(s3, 6);
    dev.platform().run_gpu();
    assert_eq!(ring.completed(), 6);

    // A fence forged back with more than a ring written since leaves no
    // room, and no count below none.
    while ring.submitted() <= GFX_RING_BYTES / 4 / 16 {
        dev.submit(&mut ring, &[]).unwrap();
        dev.platform().run_gpu();
    }
    ring.queue().fence.write(0);
    assert_eq!(
        dev.submit(&mut ring, &[]).map_err(|e| e.kind),
        Err(ErrorKind::QueueFull)
    );

    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    dev.unmap_and_free(&mut space, client_va, 1).unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

/// Forging the fence word lets a process wrap the ring over packets the CP has
/// not finished yet. With fixed 16-dword `[4, 4, 8]` units dividing the ring,
/// every packet boundary of any old lap stays a core-chosen header on every
/// new lap, so the CP never fetches a caller-chosen word or non-header word.
#[test]
fn forged_fence_ring_wrap_only_resumes_at_core_headers() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let client_va = dev
        .alloc_and_map(&mut space, 1, false, MemType::Uc)
        .unwrap();
    let client_blk = space
        .mapped_block(dev.platform(), client_va)
        .unwrap()
        .unwrap();
    let queue = dev.create_gfx_queue(&mut space, 0).unwrap();
    let mut ring = Ring::new(queue);

    let flag_va = client_va + 64;
    let flag_vram = client_blk.offset() + 64;
    let mut wait_words = [0u32; 24];
    let mut wait_pm4 = Pm4Builder::new(&mut wait_words);
    wait_pm4
        .write_data(ring.queue().fence_va(), &[u32::MAX, u32::MAX], false)
        .unwrap();
    wait_pm4.wait_mem_geq(flag_va, 1, u32::MAX).unwrap();
    for (i, &dw) in wait_pm4.dwords().iter().enumerate() {
        dev.platform()
            .vram_write32(client_blk.at(0x1000 + (i as u64) * 4), dw);
    }
    let ib_wait = IndirectBuffer {
        va: client_va + 0x1000,
        dwords: wait_pm4.dwords().len() as u32,
    };

    let mut noop_words = [0u32; 8];
    let mut noop_pm4 = Pm4Builder::new(&mut noop_words);
    noop_pm4
        .write_data(client_va + 128, &[0x1111_2222], false)
        .unwrap();
    for (i, &dw) in noop_pm4.dwords().iter().enumerate() {
        dev.platform()
            .vram_write32(client_blk.at(0x2000 + (i as u64) * 4), dw);
    }
    let ib_noop = IndirectBuffer {
        va: client_va + 0x2000,
        dwords: noop_pm4.dwords().len() as u32,
    };
    let ib_hostile = IndirectBuffer {
        va: 0xc002_3f00_c002_3f00,
        dwords: 4,
    };

    // Round 1: park CP inside `ib_wait` at ring offset 0, wrap the ring past
    // 16384 dwords with a mix of 0/1/2/3-IB submits, then unblock `ib_wait`
    // so the CP resumes at the old packet boundary.
    dev.submit(&mut ring, &[ib_wait]).unwrap();
    dev.platform().run_gpu();
    for i in 0..1600 {
        match i % 4 {
            0 => dev.submit(&mut ring, &[]),
            1 => dev.submit(&mut ring, &[ib_noop]),
            2 => dev.submit(&mut ring, &[ib_noop, ib_noop]),
            _ => dev.submit(&mut ring, &[ib_noop, ib_noop, ib_noop]),
        }
        .unwrap();
    }
    dev.platform().vram_write32(vram_at(flag_vram), 1);
    dev.flush_hdp();
    dev.platform().run_gpu();
    assert_eq!(
        dev.platform().bad_ring_headers(),
        [],
        "CP resumed at a non-core ring header after forged-fence wrap"
    );

    // Round 2: park CP again and wrap a full lap (1024 units = 16384 dwords)
    // plus 6 units with hostile IBs whose VA encodes `PACKET3_INDIRECT_BUFFER`
    // headers; CP must never fetch them as headers.
    dev.platform().vram_write32(vram_at(flag_vram), 0);
    dev.submit(&mut ring, &[ib_wait]).unwrap();
    dev.platform().run_gpu();
    for _ in 0..1030 {
        dev.submit(&mut ring, &[ib_hostile, ib_noop]).unwrap();
    }
    dev.platform().vram_write32(vram_at(flag_vram), 1);
    dev.flush_hdp();
    dev.platform().run_gpu();
    assert_eq!(
        dev.platform().bad_ring_headers(),
        [],
        "CP fetched a caller-chosen word as header after 2-IB wrap"
    );

    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    dev.unmap_and_free(&mut space, client_va, 1).unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

/// The scheduler never answers one of an unmap's commands, having carried
/// it out or not: the card is reset, and the scheduler that comes up after
/// runs a queue, whichever command the old one stopped at.
#[test]
fn a_new_scheduler_runs_after_reset_at_each_unmap_fence() {
    for hung in [
        MES_SCH_API_SUSPEND,
        MES_SCH_API_INV_TLBS,
        MES_SCH_API_RESUME,
    ] {
        for way in [3, 4] {
            let mock = MockPlatform::new(false, false);
            let mut dev = Device::bring_up(mock.clone()).unwrap();
            let mut space = dev.create_address_space().unwrap();
            let _queue = dev.create_gfx_queue(&mut space, 0).unwrap();
            let va = dev
                .alloc_and_map(&mut space, 1, false, MemType::Uc)
                .unwrap();
            mock.otherwise(Which::Next(What::Scheduler(hung)), way);
            let died = dev.unmap(&mut space, va, 1).unwrap_err();
            assert_eq!(died.kind, ErrorKind::MesTimeout);
            assert!(dev.ended());
            let resets = mock.smu_mode1_resets();
            assert!(dev.handoff().is_err());
            assert_eq!(mock.smu_mode1_resets(), resets + 1);
            let mut next = Device::bring_up(mock.clone()).unwrap();
            let mut fresh = next.create_address_space().unwrap();
            let mut ring = Ring::new(next.create_gfx_queue(&mut fresh, 0).unwrap());
            let seq = next.submit(&mut ring, &[]).unwrap();
            mock.run_gpu();
            assert_eq!(ring.completed(), seq, "reset at {hung:#x}, way {way}");
            mock.assert_never_violated();
        }
    }
}

#[test]
fn unmapping_a_shared_block_leaves_it_allocated() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let block = card.block_at(mem.va).unwrap().unwrap();
    let dev = card.device();
    let mut other = dev.create_address_space().unwrap();
    let va = dev.map(&mut other, &[block], MemType::Uc).unwrap();
    assert_eq!(other.mapped_block(dev.platform(), va).unwrap(), Some(block));
    dev.unmap(&mut other, va, 1).unwrap();
    assert_eq!(other.mapped_block(dev.platform(), va).unwrap(), None);
    dev.destroy_address_space(other).unwrap();

    let fresh = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    assert_ne!(card.block_at(fresh.va).unwrap(), Some(block), "still held");
    assert_eq!(card.block_at(mem.va).unwrap(), Some(block));
    card.free(fresh).unwrap();
    card.free(mem).unwrap();
    card.close().unwrap();
}

/// A bar reads back what is written inside it, and past its end reads all
/// ones and writes nothing. Zeroing an unaligned span clears it from its
/// first byte to its last and no further.
#[test]
fn a_bar_touches_only_what_it_maps() {
    let mut mem = [0xa5u8; 40];
    // SAFETY: `mem` outlives the bar and nothing else touches it meanwhile.
    let bar = unsafe { Bar::new(mem.as_mut_ptr(), 32) };
    bar.write32(4, 0x1122_3344);
    bar.write64(8, 0x5566_7788_99aa_bbcc);
    bar.write_dwords(16, &[1, 2]);
    bar.write_bytes(24, &[7, 8, 9]);
    assert_eq!(bar.read32(4), 0x1122_3344);
    assert_eq!(bar.read64(8), 0x5566_7788_99aa_bbcc);
    let mut back = [0u8; 3];
    bar.read_bytes(24, &mut back);
    assert_eq!(back, [7, 8, 9]);
    // Past the end, and across it.
    bar.write32(32, 1);
    bar.write64(28, 1);
    bar.write_dwords(28, &[1, 2]);
    bar.write_bytes(31, &[1, 2]);
    bar.zero(31, 2);
    assert_eq!(bar.read32(29), u32::MAX);
    assert_eq!(bar.read64(25), u64::MAX);
    bar.read_bytes(30, &mut back);
    assert_eq!(back, [u8::MAX; 3]);
    assert_eq!(bar.read32(u64::MAX), u32::MAX);
    bar.zero(3, 26);
    assert_eq!(bar.len(), 32);
    assert_eq!(&mem[..3], [0xa5; 3]);
    assert_eq!(mem[3..29], [0; 26]);
    assert_eq!(mem[29..], [0xa5; 11]);
}

/// The firmware's surface, which an 800x600 mode shows whole.
pub(super) const SVGA_SURFACE: Scanout = xr24(0, 832 * 4);

const fn xr24(vram_offset: u64, pitch_bytes: u32) -> Scanout {
    Scanout {
        vram_offset,
        pitch_bytes,
        pixels: FORMATS[0].1,
    }
}

pub(super) const SVGA_72: Mode = Mode {
    timing: Timing {
        pixel_clock_hz: 50_000_000,
        h: Axis {
            total: 1040,
            active: 800,
            front_porch: 56,
            sync: 120,
        },
        v: Axis {
            total: 666,
            active: 600,
            front_porch: 37,
            sync: 6,
        },
    },
    hsync_low: false,
    vsync_low: false,
};

#[test]
fn a_halted_card_is_dark_and_off_the_bus_and_was_not_reset() {
    let card = MockPlatform::new(false, true);
    card.plug(0, 2, Some(Sink::monitor(Sink::edid_of(2))));
    let mut dev = Device::bring_up(card).expect("bring-up");
    assert!(dev.display().lit.lit);
    let resets = dev.platform().smu_mode1_resets();

    dev.halt().expect("halted");
    assert!(!dev.display().lit.lit && dev.scan().is_none());
    let sink = dev.platform().sink(0).expect("a sink");
    assert_eq!(sink.dpcd.get(&0x600), Some(&0x02));
    let command = dev
        .platform()
        .pci_read_u16(0x04)
        .expect("the command register");
    assert_eq!(command & 0x0004, 0, "bus mastering on");
    assert_eq!(dev.platform().smu_mode1_resets(), resets);
    assert_eq!(dev.platform().take_refused(), None);
    assert!(dev.ended());
}

#[test]
fn a_reset_cards_display_is_lit_from_nothing() {
    let card = MockPlatform::new(false, false);
    card.plug(0, 2, Some(Sink::monitor(Sink::edid_of(2))));
    let mut dev = Device::bring_up(card.clone()).expect("bring-up");
    assert!(!dev.display().lit.lit);
    assert_eq!(dev.display_connector(), Ok(2));

    let vram_offset = dev.props().vram_size_bytes / 2;
    let shown = Scanout {
        vram_offset,
        ..SVGA_SURFACE
    };
    assert_eq!(dev.settle_display(Some((&SVGA_72, shown))), Ok(true));
    let lit = dev.display().lit;
    assert_eq!(lit.timing, SVGA_72.timing);
    assert_eq!(lit.surface.vram_offset, vram_offset);
    assert_eq!(lit.surface.width, 800);
    assert_eq!(lit.surface.height, 600);
    assert!(dev.scan().is_some());
    assert_eq!(card.take_refused(), None);
    card.assert_never_violated();
    dev.shutdown().unwrap();
}

#[test]
fn the_lit_display_is_retimed_to_a_mode_its_link_carries() {
    let card = MockPlatform::new(false, true);
    card.plug(0, 2, Some(Sink::monitor(Sink::edid_of(2))));
    card.display_reg(dcn::HUBPREQ0_REF_FREQ_TO_PIX_FREQ, |_| 176_527);
    card.display_reg(dcn::HUBPREQ0_BLANK_OFFSET_1, |_| 4488);
    let mut dev = Device::bring_up(card).expect("bring-up");
    let lit = dev.display().lit;

    let mut wide = SVGA_72;
    wide.timing.h.active += 64;
    wide.timing.h.total += 64;
    let mut fast = SVGA_72;
    fast.timing.pixel_clock_hz = 360_000_001;
    for refused in [wide, fast] {
        let err = dev
            .settle_display(Some((&refused, SVGA_SURFACE)))
            .map_err(|e| e.kind);
        assert_eq!(err, Err(ErrorKind::InvalidArgument));
        assert_eq!(dev.display().lit, lit);
    }
    assert!(dev.platform().dal_messages().is_empty());

    assert_eq!(dev.settle_display(Some((&SVGA_72, SVGA_SURFACE))), Ok(true));
    let now = dev.display().lit;
    assert_eq!((now.timing, now.surface), (SVGA_72.timing, lit.surface));
    let floor = |clk: u32, mhz: u32| [DALSMC_MSG_SET_HARD_MIN_BY_FREQ, clk << 16 | mhz];
    let sent = dev.platform().dal_messages();
    assert_eq!(sent[..2], floor(PPCLK_DISPCLK, 51));
    assert_eq!(sent[4..6], floor(PPCLK_DPPCLK, 51));
    assert!(dev.scan().is_some());
}

#[test]
fn host_pages_map_scatter_and_huge_and_fault_past_end_or_on_ro() {
    let mut dev = Device::bring_up(MockPlatform::new(false, false)).unwrap();
    let mut space = dev.create_address_space().unwrap();
    let mut ring = Ring::new(dev.create_gfx_queue(&mut space, 0).unwrap());
    let ib_va = dev
        .alloc_and_map(&mut space, 1, false, MemType::Uc)
        .unwrap();
    let ib_vram = u64::from(
        space
            .mapped_block(dev.platform(), ib_va)
            .unwrap()
            .unwrap()
            .0,
    ) * BLOCK_SIZE;

    let run_ib = |dev: &mut Device<MockPlatform>, ring: &mut Ring, ib: &[u32]| {
        for (i, &w) in ib.iter().enumerate() {
            dev.platform()
                .vram_write32(vram_at(ib_vram + i as u64 * 4), w);
        }
        dev.flush_hdp();
        let job = IndirectBuffer {
            va: ib_va,
            dwords: ib.len() as u32,
        };
        dev.submit(ring, &[job]).unwrap();
        dev.platform().run_gpu();
    };

    let p0 = dev.platform_mut().dma_alloc(4096, 4096).unwrap();
    let p1 = dev.platform_mut().dma_alloc(4096, 4096).unwrap();
    let p2 = dev.platform_mut().dma_alloc(4096, 4096).unwrap();
    let runs = [
        BusRun::new(p0.device_addr, 1),
        BusRun::new(p1.device_addr, 1),
        BusRun::new(p2.device_addr, 1),
    ];
    let host_va = dev
        .map_bus(&mut space, &runs, PagePerms::Rwx, MemType::Nc)
        .unwrap();
    assert!(space.mapped_ptb(dev.platform(), host_va).unwrap().is_some());
    assert_eq!(space.mapped_block(dev.platform(), host_va).unwrap(), None);

    // SAFETY: p0, p1, p2 are live 4 KiB DMA buffers owned by this test.
    unsafe {
        p0.cpu_ptr.cast::<u32>().write(0x1122_3344);
        p0.cpu_ptr.cast::<u32>().add(1).write(0x5566_7788);
    }
    let mut ib_buf = [0u32; 64];
    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.dma_data(ib_va + 0x1000, host_va, 8, false, true)
        .unwrap();
    ib.dma_data(host_va + 2 * 4096, ib_va + 0x1000, 8, false, true)
        .unwrap();
    ib.write_data(host_va + 4096, &[0xcafe_babe], false)
        .unwrap();
    run_ib(&mut dev, &mut ring, ib.dwords());
    // SAFETY: p1 and p2 are live 4 KiB DMA buffers.
    unsafe {
        assert_eq!(p1.cpu_ptr.cast::<u32>().read(), 0xcafe_babe);
        assert_eq!(p2.cpu_ptr.cast::<u32>().read(), 0x1122_3344);
        assert_eq!(p2.cpu_ptr.cast::<u32>().add(1).read(), 0x5566_7788);
    }

    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.write_data(host_va + 3 * 4096, &[0xdead_beef], false)
        .unwrap();
    run_ib(&mut dev, &mut ring, ib.dwords());
    let mut irq = dev.irq_handler();
    let mut events = [IrqEvent {
        client_id: 0,
        src_id: 0,
        ring_id: 0,
        vmid: 0,
        pasid: 0,
        src_data: [0; 4],
    }; 16];
    let drained = irq.poll(&PlatformIrqIo(dev.platform()), &mut events);
    assert!(
        events[..drained.events]
            .iter()
            .any(|e| e.is_gfx_vm_fault() && e.fault_va() == host_va + 3 * 4096),
        "partial slot tail must fault"
    );

    dev.unmap(&mut space, host_va, 1).unwrap();
    assert_eq!(space.mapped_ptb(dev.platform(), host_va).unwrap(), None);
    for buf in [p0, p1, p2] {
        dev.platform_mut().dma_free(buf);
    }

    let huge = dev
        .platform_mut()
        .dma_alloc(BLOCK_SIZE as usize, BLOCK_SIZE as usize)
        .unwrap();
    let free_before = dev.free_vram_bytes();
    let huge_va = dev
        .map_bus(
            &mut space,
            &[BusRun::new(huge.device_addr, PAGES_PER_BLOCK as u32)],
            PagePerms::Ro,
            MemType::Nc,
        )
        .unwrap();
    assert_eq!(space.mapped_ptb(dev.platform(), huge_va).unwrap(), None);
    assert_eq!(space.mapped_block(dev.platform(), huge_va).unwrap(), None);
    assert_eq!(dev.free_vram_bytes(), free_before);
    // SAFETY: huge is a live 2 MiB DMA buffer.
    unsafe { huge.cpu_ptr.cast::<u32>().write(0x7788_99aa) };
    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.dma_data(ib_va + 0x2000, huge_va, 4, false, true)
        .unwrap();
    run_ib(&mut dev, &mut ring, ib.dwords());
    assert_eq!(
        dev.platform().vram_read32(vram_at(ib_vram + 0x2000)),
        0x7788_99aa
    );
    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.write_data(huge_va, &[0x0bad_f00d], false).unwrap();
    run_ib(&mut dev, &mut ring, ib.dwords());
    // SAFETY: huge is live.
    unsafe { assert_eq!(huge.cpu_ptr.cast::<u32>().read(), 0x7788_99aa) };
    let drained = irq.poll(&PlatformIrqIo(dev.platform()), &mut events);
    assert!(
        events[..drained.events]
            .iter()
            .any(|e| e.is_gfx_vm_fault() && e.fault_va() == huge_va),
        "RO huge host page must refuse GPU write"
    );

    dev.unmap(&mut space, huge_va, 1).unwrap();
    dev.platform_mut().dma_free(huge);

    let before = dev.free_vram_bytes();
    assert_eq!(
        dev.map_bus(&mut space, &[], PagePerms::Rwx, MemType::Nc)
            .unwrap_err()
            .kind,
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        dev.map_bus(
            &mut space,
            &[BusRun::new(0x1001, 1)],
            PagePerms::Rwx,
            MemType::Nc
        )
        .unwrap_err()
        .kind,
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        dev.map_bus(
            &mut space,
            &[BusRun::new(0x1000, 0)],
            PagePerms::Rwx,
            MemType::Nc
        )
        .unwrap_err()
        .kind,
        ErrorKind::InvalidArgument
    );
    assert_eq!(dev.free_vram_bytes(), before);

    dev.destroy_gfx_queue(ring.into_queue(), &mut space)
        .unwrap();
    dev.unmap_and_free(&mut space, ib_va, 1).unwrap();
    dev.destroy_address_space(space).unwrap();
    dev.shutdown().unwrap();
}

#[test]
fn local_host_alloc_maps_through_gpu_and_releases_cleanly() {
    let mut card = Local::open(MockPlatform::new(false, false)).unwrap();
    let free_vram = card.free_vram();
    let host = card.alloc(4096, Blocks::Host, MemType::Nc).unwrap();
    assert_eq!(
        card.free_vram(),
        free_vram,
        "huge host alloc spends no vram"
    );
    assert_eq!(card.block_at(host.va).unwrap(), None);
    assert!(host.write(0, &0x1122_3344u32.to_le_bytes()));

    let ib_mem = card.alloc(BLOCK_SIZE, Blocks::Any, MemType::Nc).unwrap();
    let mut ib_buf = [0u32; 32];
    let mut ib = Pm4Builder::new(&mut ib_buf);
    ib.dma_data(host.va + 0x100, host.va, 4, false, true)
        .unwrap();
    ib.write_data(host.va + 0x200, &[0x5566_7788], false)
        .unwrap();
    let words = ib.dwords();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert!(ib_mem.write(0, &bytes));
    card.flush_hdp().unwrap();

    let q = card.create_queue(Engine::Graphics).unwrap();
    let job = IndirectBuffer {
        va: ib_mem.va,
        dwords: words.len() as u32,
    };
    let seq = card.submit(&q, &[job]).unwrap();
    assert!(card.wait(&q, seq, 1_000_000_000).unwrap());

    let mut back = [0u8; 4];
    assert!(host.read(0x100, &mut back));
    assert_eq!(u32::from_le_bytes(back), 0x1122_3344);
    assert!(host.read(0x200, &mut back));
    assert_eq!(u32::from_le_bytes(back), 0x5566_7788);

    card.destroy_queue(q).unwrap();
    card.free(ib_mem).unwrap();
    card.free(host).unwrap();
    let p = card.close().unwrap();
    p.assert_never_violated();
}
