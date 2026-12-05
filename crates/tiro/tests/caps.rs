//! Caps Lock as the dictation key ([`tiro::caps::Caps`]), driven by hand.

use tiro::caps::{Caps, DOUBLE_MS, HOLD_MS, Out};

#[test]
fn two_taps_start_and_one_more_stops() {
    let mut c = Caps::default();
    let Out::Wait(seq, HOLD_MS) = c.down(false, false) else { panic!() };
    let Out::Wait(_, DOUBLE_MS) = c.up(false) else { panic!() };
    // The hold's wait is over once the key is up.
    assert_eq!(c.expire(seq), Out::Nothing);
    assert_eq!(c.down(false, false), Out::Start { raw: false, hold: false });
    assert_eq!(c.up(true), Out::Nothing);
    assert_eq!(c.down(false, true), Out::Stop);
    assert_eq!(c.down(false, true), Out::Nothing, "the key repeats while held");
    assert_eq!(c.up(false), Out::Nothing);
}

#[test]
fn a_lone_tap_goes_back_to_the_system() {
    let mut c = Caps::default();
    c.down(false, false);
    let Out::Wait(seq, _) = c.up(false) else { panic!() };
    assert_eq!(c.expire(seq), Out::Tap);
    assert_eq!(c.expire(seq), Out::Nothing);
}

#[test]
fn held_it_dictates_until_let_go() {
    let mut c = Caps::default();
    let Out::Wait(seq, _) = c.down(true, false) else { panic!() };
    assert_eq!(c.down(true, false), Out::Nothing, "the key repeats while held");
    assert_eq!(c.expire(seq), Out::Start { raw: true, hold: true });
    assert_eq!(c.up(true), Out::Stop);
    // Ended some other way meanwhile (the check, the silence): the release is nothing.
    let Out::Wait(seq, _) = c.down(false, false) else { panic!() };
    c.expire(seq);
    assert_eq!(c.up(false), Out::Nothing);
}

#[test]
fn a_late_second_tap_starts_over() {
    let mut c = Caps::default();
    c.down(false, false);
    let Out::Wait(seq, _) = c.up(false) else { panic!() };
    assert_eq!(c.expire(seq), Out::Tap);
    assert!(matches!(c.down(false, false), Out::Wait(..)));
}
