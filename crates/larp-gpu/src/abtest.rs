//! Larp-Vannum, `LARP_AB_TEST=1`, on in a measuring run: two choices that can be changed
//! while the game runs are switched on and off by turns, one state for each report of the
//! card's times, about five seconds. One drive then says what each is worth on this card, in
//! the same places and the same light, where two drives never are the same.
//!
//! 0.5.9 switches one thing: 12 threads translating the title's lists against the usual 8
//! (`crate::list::thin::try_more`), where the processor has 16.
//!
//! Before, in 0.5.8, nothing was switched. In 0.5.7 the finer direct writes (`LARP_HEAP_DIRECT=2`)
//! took 0.36 ms of waits for the copy queue off a frame, too little to see in the frame time,
//! and the title's buffer objects written in place (`LARP_OBJECT_DIRECT`) nothing; while both
//! were switched a player saw cars vanish and glitches. So a measuring run plays as the player
//! has it, and the reports go on saying what that is. (Before: direct writes at all, worth
//! 1.6 ms a frame on an RX 6650 XT, and the moving shapes of ray tracing every second frame,
//! worth 0.05.)
//!
//! The light test (`larp_hle::settings`, F12 in a measuring run) uses the same reports:
//! while it runs both choices stay as they are set and each report says what was tried.
//! `scripts/ab_report.py` reads both.

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Whether the frames of this report had more translators (`crate::list::thin::try_more`).
static MORE_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Reports so far.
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


/// The direct writes as the player has them: 0 off, 1 on, 2 finer; [`UNASKED`]: as
/// `LARP_HEAP_DIRECT` says.
static HEAP_DIRECT: AtomicU8 = AtomicU8::new(UNASKED);
const UNASKED: u8 = u8::MAX;

/// F10 (`crate::vannum`): "0", "1" or "2".
pub(crate) fn set_heap_direct(value: &str) {
    HEAP_DIRECT.store(level(Some(value)), Relaxed);
}

fn level(value: Option<&str>) -> u8 {
    match value.map(str::trim) {
        Some("0") => 0,
        Some("2") => 2,
        _ => 1,
    }
}

fn heap_level() -> u8 {
    match HEAP_DIRECT.load(Relaxed) {
        UNASKED => {
            let asked = level(std::env::var("LARP_HEAP_DIRECT").ok().as_deref());
            HEAP_DIRECT.store(asked, Relaxed);
            asked
        }
        level => level,
    }
}

/// Whether the fed heap is written in place, where it can be (`crate::heapfeed`).
pub(crate) fn heap_direct() -> bool {
    heap_level() != 0
}

/// Whether a write in place is asked for its own bytes only.
pub(crate) fn finer_direct() -> bool {
    heap_level() == 2
}

/// With each report of the card's times: what the frames of it ran with, then the next turn.
pub(crate) fn report() {
    if !on() {
        return;
    }
    let tried = TRIED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let turn = TURN.fetch_add(1, Relaxed);
    let testing = tried.is_some();
    let more = MORE_NOW.load(Relaxed);
    match tried {
        Some(setting) => tracing::info!(setting, "light test (F12): the frames of this report ran with"),
        None => tracing::info!(
            finer_direct = finer_direct() && crate::heapfeed::direct_in_use(),
            more_translators = more,
            "a/b test (LARP_AB_TEST): the frames of this report ran with"
        ),
    }
    // The next report's: by turns, and the usual while the light test runs.
    let next = !testing && turn % 2 == 0;
    if crate::host::host().is_some() && crate::list::try_more_translators(next) {
        MORE_NOW.store(next, Relaxed);
    }
}

#[cfg(test)]
mod ab_test_tests {
    use super::{asked, level};

    #[test]
    fn the_direct_writes_have_three_levels() {
        assert_eq!([Some("0"), Some("1"), Some(" 2 "), Some("on"), None].map(level), [0, 1, 2, 1, 1]);
    }

    #[test]
    fn only_a_measuring_run_switches() {
        assert!(asked(Some("1"), Some(" 1 ")));
        assert!(!asked(Some("1"), None) && !asked(None, Some("1")) && !asked(Some("0"), Some("1")));
    }
}
