//! Larp-Vannum, `LARP_AB_TEST=1`, on in a measuring run: two choices that can be changed
//! while the game runs are switched on and off by turns, one state for each report of the
//! card's times, about five seconds. One drive then says what each is worth on this card, in
//! the same places and the same light, where two drives never are the same.
//!
//! The choices: the fed heap's writes by one program on the graphics queue
//! (`LARP_HEAP_SCATTER`) against many copies on the copy queue, and the moving shapes of ray
//! tracing every second frame (`LARP_RT_SPREAD_UPDATES`) against every frame.
//! `scripts/ab_report.py` reads the result.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Which of the four states: bit 0 the heap's program, bit 1 the shapes.
static TURN: AtomicU32 = AtomicU32::new(0);

fn asked(test: Option<&str>, times: Option<&str>) -> bool {
    let one = |v: Option<&str>| v.is_some_and(|v| v.trim() == "1");
    one(test) && one(times)
}

/// Whether this run switches (only with `LARP_CARD_TIMES`, whose reports carry the result).
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let var = |name: &str| std::env::var(name).ok();
        asked(var("LARP_AB_TEST").as_deref(), var("LARP_CARD_TIMES").as_deref())
    })
}

fn state(turn: u32) -> (bool, bool) {
    (turn & 1 != 0, turn & 2 != 0)
}

/// `LARP_HEAP_SCATTER` as `set`, or as this turn has it.
pub(crate) fn heap_scatter(set: bool) -> bool {
    if on() { state(TURN.load(Relaxed)).0 } else { set }
}

/// `LARP_RT_SPREAD_UPDATES` as `set`, or as this turn has it.
pub(crate) fn spread_updates(set: bool) -> bool {
    if on() { state(TURN.load(Relaxed)).1 } else { set }
}

/// With each report of the card's times: what the frames of it ran with, then the next turn.
pub(crate) fn report() {
    if !on() {
        return;
    }
    let (heap_scatter, spread_updates) = state(TURN.fetch_add(1, Relaxed));
    tracing::info!(heap_scatter, spread_updates, "a/b test (LARP_AB_TEST): the frames of this report ran with");
}

#[cfg(test)]
mod ab_test_tests {
    use super::{asked, state};

    #[test]
    fn four_turns_hold_every_pair_once() {
        let turns: Vec<_> = (0..4).map(state).collect();
        assert_eq!(turns, [(false, false), (true, false), (false, true), (true, true)]);
        assert_eq!(state(4), state(0));
    }

    #[test]
    fn only_a_measuring_run_switches() {
        assert!(asked(Some("1"), Some(" 1 ")));
        assert!(!asked(Some("1"), None) && !asked(None, Some("1")) && !asked(Some("0"), Some("1")));
    }
}
