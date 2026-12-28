pub(crate) mod blend;
pub(crate) mod depth;
pub(crate) mod dispatch;
pub(crate) mod draw;
pub(crate) mod export;
pub(crate) mod preamble;
pub(crate) mod regs;
pub(crate) mod view;

use stel_core::error::Error;
use stel_core::gc::v12_0_regs as r;

use self::regs::{Regs, fields};

pub(crate) fn emit_occlusion_counting(w: &mut Regs, active: bool) -> Result<(), Error> {
    let on = active as u32;
    let counting = fields(&[
        (r::DB_COUNT_CONTROL_PERFECT_ZPASS_COUNTS, on),
        (r::DB_COUNT_CONTROL_DISABLE_CONSERVATIVE_ZPASS_COUNTS, on),
        (r::DB_COUNT_CONTROL_ZPASS_ENABLE, on),
        (r::DB_COUNT_CONTROL_SLICE_EVEN_ENABLE, on),
        (r::DB_COUNT_CONTROL_SLICE_ODD_ENABLE, on),
    ]);
    w.set(r::DB_COUNT_CONTROL, &[counting])
}

/// The card changes this itself, so it is written every time.
pub(crate) fn emit_xfb_ordered_id_reset(w: &mut Regs) -> Result<(), Error> {
    w.given_away(r::GE_GS_ORDERED_ID_BASE, 1)?;
    w.set(r::GE_GS_ORDERED_ID_BASE, &[0])
}
