//! Larp-Vannum, `LARP_AB_TEST=1`, on in a measuring run: two choices that can be changed
//! while the game runs are switched on and off by turns, one state for each report of the
//! card's times, about five seconds. One drive then says what each is worth on this card, in
//! the same places and the same light, where two drives never are the same.
//!
//! The choices: the fed heap's bytes written straight into the card's memory
//! (`LARP_HEAP_DIRECT`, where Windows has it) against copies, and the moving shapes of ray
//! tracing every second frame (`LARP_RT_SPREAD_UPDATES`) against every frame.
//!
//! The settings' test (`larp_hle::settings`, F12 in a measuring run) uses the same reports:
//! while it runs both choices stay as they are set and each report says what was tried.
//! `scripts/ab_report.py` reads both.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Which of the four states: bit 0 the direct writes, bit 1 the shapes. One more a report.
static TURN: AtomicU32 = AtomicU32::new(0);
/// What the settings' test has in the title now; `None` while it does not run.
static TRIED: Mutex<Option<String>> = Mutex::new(None);
static TRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

/// Reports made so far.
pub fn reports() -> u32 {
    TURN.load(Relaxed)
}

/// What the settings' test tries from here on (`None`: it has ended).
pub fn tries(what: Option<String>) {
    TRYING.store(what.is_some(), Relaxed);
    *TRIED.lock().unwrap_or_else(|e| e.into_inner()) = what;
}

fn state(turn: u32) -> (bool, bool) {
    (turn & 1 != 0, turn & 2 != 0)
}

fn switches() -> bool {
    on() && !TRYING.load(Relaxed)
}

/// Off while the player has switched the direct writes off in F10 (`crate::vannum`).
static HEAP_DIRECT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn set_heap_direct(on: bool) {
    HEAP_DIRECT.store(on, Relaxed);
}

/// `LARP_HEAP_DIRECT` as it is, or as this turn has it.
pub(crate) fn heap_direct() -> bool {
    if switches() { state(TURN.load(Relaxed)).0 } else { HEAP_DIRECT.load(Relaxed) }
}

/// `LARP_RT_SPREAD_UPDATES` as `set`, or as this turn has it.
pub(crate) fn spread_updates(set: bool) -> bool {
    if switches() { state(TURN.load(Relaxed)).1 } else { set }
}

/// With each report of the card's times: what the frames of it ran with, then the next turn.
pub(crate) fn report() {
    if !on() {
        return;
    }
    let tried = TRIED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (heap_direct, spread_updates) = state(TURN.fetch_add(1, Relaxed));
    match tried {
        Some(setting) => tracing::info!(setting, "settings test (F12): the frames of this report ran with"),
        None => tracing::info!(
            heap_direct = heap_direct && crate::heapfeed::direct_in_use(),
            spread_updates,
            "a/b test (LARP_AB_TEST): the frames of this report ran with"
        ),
    }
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
