//! The bars' motion: each bar follows its target with a damped spring at the display's
//! rate, so a level never jumps (no flicker) and settles without bouncing, as Apple's
//! controls move. The clock runs only while the bars are on screen.

use crate::app::Store;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use tiro_engine::wire::BANDS;

/// Stiffness and damping of the spring (per second): about a quarter second to settle,
/// slightly under critical damping for a soft landing.
const STIFFNESS: f32 = 140.0;
const DAMPING: f32 = 20.0;
const FRAME: Duration = Duration::from_millis(16);

/// The bars' shown heights (0 to 1), animated toward `store.bands` while the caller's owner
/// lives.
pub fn animated(store: Store) -> Signal<[f32; BANDS]> {
    let shown = signal([0.0_f32; BANDS]);
    let velocity = Rc::new(RefCell::new([0.0_f32; BANDS]));
    set_interval(FRAME, move || {
        let target = store.bands.get_untracked();
        let mut v = velocity.borrow_mut();
        let mut next = shown.get_untracked();
        let dt = FRAME.as_secs_f32();
        let mut moving = false;
        for i in 0..BANDS {
            let a = STIFFNESS * (target[i] - next[i]) - DAMPING * v[i];
            v[i] += a * dt;
            next[i] = (next[i] + v[i] * dt).clamp(0.0, 1.0);
            if (target[i] - next[i]).abs() > 0.001 || v[i].abs() > 0.001 {
                moving = true;
            }
        }
        // At rest nothing is written, so nothing is laid out again.
        if moving {
            shown.set(next);
        }
    });
    shown
}
