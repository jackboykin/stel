//! Every call the platform can fail, failed once each. A failure stands for
//! whatever error could surface at that point: the core must end what it was
//! doing with an error, and leave nothing behind.

use std::format;

use super::device::Device;
use super::mock::MockPlatform;

/// Bring-up ends in an error at each of its fallible calls, with its dma
/// memory given back and the card never touched where it must not be.
#[test]
fn bring_up_ends_at_each_platform_failure() {
    let clean = MockPlatform::new(false, false);
    let dev = Device::bring_up(clean.clone()).expect("cold bring-up");
    let calls = clean.fallible_calls();
    dev.shutdown().expect("shutdown");
    assert_eq!(clean.dma_live(), 0);

    for n in 0..calls {
        let mock = MockPlatform::new(false, false);
        mock.fail_at(n);
        let result = Device::bring_up(mock.clone());
        let call = mock.failed().expect("the failure was reached");
        let what = format!("with {call} failed (fallible call {n} of {calls})");
        assert!(result.is_err(), "bring-up went on {what}");
        assert_eq!(mock.dma_live(), 0, "dma memory was left behind {what}");
        mock.assert_never_violated();
    }
}
