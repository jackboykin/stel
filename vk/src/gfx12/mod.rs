pub(crate) mod blend;
pub(crate) mod depth;
pub(crate) mod dispatch;
pub(crate) mod draw;
pub(crate) mod export;
pub(crate) mod preamble;
pub(crate) mod view;

use stel_core::error::Error;
use stel_core::gc::v12_0_regs as r;
use stel_core::platform::field_set;
use stel_core::pm4::Pm4Builder;
use stel_core::props::IpTable;

pub(crate) fn emit_occlusion_counting(
    p: &mut Pm4Builder,
    ips: &IpTable,
    active: bool,
) -> Result<(), Error> {
    let val = if active {
        let v = field_set(0, r::DB_COUNT_CONTROL_PERFECT_ZPASS_COUNTS, 1);
        let v = field_set(v, r::DB_COUNT_CONTROL_DISABLE_CONSERVATIVE_ZPASS_COUNTS, 1);
        let v = field_set(v, r::DB_COUNT_CONTROL_ZPASS_ENABLE, 1);
        let v = field_set(v, r::DB_COUNT_CONTROL_SLICE_EVEN_ENABLE, 1);
        field_set(v, r::DB_COUNT_CONTROL_SLICE_ODD_ENABLE, 1)
    } else {
        0
    };
    dispatch::set_regs(p, ips, draw::CONTEXT, r::DB_COUNT_CONTROL, &[val])
}

pub(crate) fn emit_xfb_ordered_id_reset(p: &mut Pm4Builder, ips: &IpTable) -> Result<(), Error> {
    dispatch::set_regs(p, ips, draw::UCONFIG, r::GE_GS_ORDERED_ID_BASE, &[0])
}
