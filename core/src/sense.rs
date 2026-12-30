use super::card::Card;
use super::error::{Error, ErrorKind};
use super::mock::{MockPlatform, What, Which};
use super::platform::{Platform, block};
use super::shared;
use super::smu::v14_0_2::SmuMetrics;
use super::smu::v14_0_2_defs::*;
use super::sync::{Solo, Token};

const ASKED: What = What::Firmware("smu", PPSMC_MSG_TRANSFERTABLESMU2DRAM);
const APART_MS: u32 = 1000;
const KILOJOULE: u32 = 1 << 16;

fn sense(p: &MockPlatform, card: &Card<Solo>) -> Result<SmuMetrics, Error> {
    block(p, shared::metrics(p, card))
}

fn spent(p: &MockPlatform, card: &Card<Solo>, counter: u32) -> u64 {
    p.sleep_ms(APART_MS);
    p.measure(SMU_METRICS_ENERGY_ACCUMULATOR, counter);
    sense(p, card).unwrap();
    p.ledger().energy_uj()
}

#[test]
fn readings_close_together_cost_one_transfer() {
    let p = MockPlatform::new(false, false);
    let card = shared::card(&p);
    let transfers = || p.choices().iter().filter(|c| c.what == ASKED).count();

    p.measure(SMU_METRICS_AVERAGE_SOCKET_POWER, 30);
    assert_eq!(sense(&p, &card).unwrap().socket_power_w, 30);
    p.measure(SMU_METRICS_AVERAGE_SOCKET_POWER, 40);
    assert_eq!(sense(&p, &card).unwrap().socket_power_w, 30);
    assert_eq!(transfers(), 1);

    p.sleep_ms(APART_MS);
    assert_eq!(sense(&p, &card).unwrap().socket_power_w, 40);
    assert_eq!(transfers(), 2);
}

#[test]
fn energy_only_grows_across_a_wrap_and_a_reset() {
    let p = MockPlatform::new(false, false);
    let card = shared::card(&p);
    let free = &mut Token::root();

    assert_eq!(spent(&p, &card, 5 * KILOJOULE), 0, "what was spent before");
    assert_eq!(spent(&p, &card, 7 * KILOJOULE), 2_000_000_000);
    assert_eq!(
        spent(&p, &card, KILOJOULE.wrapping_neg()),
        65_530_000_000_000,
        "to a kilojoule short of the wrap"
    );
    assert_eq!(spent(&p, &card, 2 * KILOJOULE), 65_533_000_000_000);

    assert!(card.fault(0));
    block(&p, card.begin_reset(&p, free, async |_, _, _, _| ()));
    assert_eq!(sense(&p, &card).unwrap_err().kind, ErrorKind::Lost);
    let (_, raised) = block(&p, card.finish_reset(&p, free, |_, _| ()));
    raised.unwrap();
    assert_eq!(p.ledger().energy_uj(), 65_533_000_000_000);
    assert_eq!(
        spent(&p, &card, KILOJOULE),
        65_533_000_000_000,
        "a counter anew"
    );
    assert_eq!(spent(&p, &card, 2 * KILOJOULE), 65_534_000_000_000);
}

#[test]
fn a_reading_that_fails_gives_an_error_and_ends_nothing() {
    let fails = |what, way| {
        let p = MockPlatform::new(false, false);
        let card = shared::card(&p);
        p.otherwise(Which::Next(what), way);
        let kind = sense(&p, &card).unwrap_err().kind;
        assert_eq!(p.ledger().energy_uj(), 0);
        assert!(!card.lost());
        p.assert_never_violated();
        kind
    };
    assert_eq!(fails(ASKED, 1), ErrorKind::SmuFailed);
    assert_eq!(fails(ASKED, 2), ErrorKind::SmuTimeout);
    assert_eq!(
        fails(What::There("vram_read_bytes"), 1),
        ErrorKind::SmuFailed
    );
}
