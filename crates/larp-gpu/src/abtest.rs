//! Larp-Vannum, `LARP_AB_TEST=1`, on in a measuring run: two choices that can be changed
//! while the game runs are switched on and off by turns, one state for each report of the
//! card's times, about five seconds. One drive then says what each is worth on this card, in
//! the same places and the same light, where two drives never are the same.
//!
//! 0.5.15 switches four things while the player drives, so no restart is needed: factor `k`
//! flips every `2^k` reports ([`FACTORS`]): the list limit and the raised recording as in
//! 0.5.14, the title's and the frame's threads on one hardware thread of each core
//! (`larp_hle::modules::placement`, as `LARP_CORES=primary`), and the title's buffer objects
//! written straight into their copies in card memory (`LARP_OBJECT_DIRECT`, on for the whole
//! test run; off, every write goes the queued way, as before). 0.5.7 switched the last one
//! with the finer direct writes and a player saw cars vanish; here it is alone.
//!
//! 0.5.14 switched two other things, in four turns: the most host lists in flight before the
//! title's submissions wait (256, VODKA's, against 384: most long frames of 0.5.13 waited
//! there) and the title's recording threads raised to the highest priority while they record
//! (`LARP_RECORD_PRIORITY`, `larp_hle::modules::placement`). Frame pacing stays as the player
//! has it and the translators at 8: 0.5.13's run found pacing clearly smoother and 12
//! translators worth nothing. Each report also gives each render phase's recording time.
//!
//! 0.5.11 switched two things, in four turns so each is seen with and without the other:
//! VODKA 0.9.0's smooth frame pacing (`crate::frame::set_frame_pacing`), and 12 threads
//! translating the title's lists against the usual 8 (`crate::list::thin::try_more`), where
//! the processor has 16. Each report also says how even its frames were ([`Spacing`]): pacing
//! changes that, not the average.
//!
//! 0.5.9 switched the translators alone.
//!
//! Before, in 0.5.8, nothing was switched. In 0.5.7 the finer direct writes (`LARP_HEAP_DIRECT=2`)
//! took 0.36 ms of waits for the copy queue off a frame, too little to see in the frame time,
//! and the title's buffer objects written in place (`LARP_OBJECT_DIRECT`) nothing; while both
//! were switched a player saw cars vanish and glitches. So a measuring run plays as the player
//! has it, and the reports go on saying what that is. (Before: direct writes at all, worth
//! 1.6 ms a frame on an RX 6650 XT, and the moving shapes of ray tracing every second frame,
//! worth 0.05.)
//!
//! The light test (`larp_hle::settings`, F12 in a measuring run) and the program test
//! (`crate::tuning`) use the same reports: while one runs both choices stay as they are set and
//! each report says what was tried. `scripts/ab_report.py` reads all of them.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Whether the frames of this report had more translators (`crate::list::thin::try_more`).
static MORE_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The most host lists in flight (`crate::host`), switched by turns in a measuring run.
static LIST_LIMIT: AtomicUsize = AtomicUsize::new(crate::host::LATE_MOST);
/// The recording threads at the highest priority, switched by turns in a measuring run.
static RECORD_HIGH: AtomicBool = AtomicBool::new(false);
/// The more lists tried against [`crate::host::LATE_MOST`].
const MORE_LISTS: usize = 384;
/// The frame's threads on primary cores now; told to placement through [`on_primary_cores`].
static PRIMARY: AtomicBool = AtomicBool::new(false);
static PRIMARY_CALL: OnceLock<fn(bool)> = OnceLock::new();
/// Buffer objects written in place now (`crate::shadow`'s `objdirect`).
static OBJECT_DIRECT: AtomicBool = AtomicBool::new(false);
/// The switched factors, in the order of the log line; factor `k` flips every `2^k` reports.
const FACTORS: usize = 4;
/// Whether the factors are switched by turns (off since 0.5.16).
const ROTATE: bool = false;

/// Placement's way to move the frame's threads (`larp_hle::modules::placement`).
pub fn on_primary_cores(set: fn(bool)) {
    let _ = PRIMARY_CALL.set(set);
}

/// Whether a buffer object may be written in place now: always, but by turns in a measuring run.
pub(crate) fn object_direct_now() -> bool {
    !on() || OBJECT_DIRECT.load(Relaxed)
}

/// The most host lists in flight before the title's submissions wait.
pub(crate) fn list_limit() -> usize {
    // `LARP_FRAME_OVERLAP` keeps one frame's lists more in the air whatever the turn, the light
    // test's too: its reports and the a/b line say `frame_overlap`.
    crate::overlap::list_limit(LIST_LIMIT.load(Relaxed))
}

/// In a measuring run, whether the title's recording threads are raised now; `None` otherwise
/// (then `LARP_RECORD_PRIORITY` says).
pub fn record_priority() -> Option<bool> {
    on().then(|| RECORD_HIGH.load(Relaxed))
}

/// Each render phase's recording time since the last report, by the phase's number.
static PHASE_US: [AtomicU64; 256] = [const { AtomicU64::new(0) }; 256];
static PHASE_CALLS: [AtomicU32; 256] = [const { AtomicU32::new(0) }; 256];
static PHASE_NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();

/// The phases' names, by number (`apps/larp`'s hook of the title's phase calls).
pub fn phase_names(names: Vec<&'static str>) {
    let _ = PHASE_NAMES.set(names);
}

/// One recording of phase `id`, `us` long, on whatever thread recorded it.
pub fn phase_ran(id: u32, us: u64) {
    if let Some(slot) = PHASE_US.get(id as usize) {
        slot.fetch_add(us, Relaxed);
        PHASE_CALLS[id as usize].fetch_add(1, Relaxed);
    }
}

/// The phases' line: recording ms a frame (threads added up), the heaviest first.
fn phase_line(frames: usize) {
    if frames == 0 {
        return;
    }
    let mut all: Vec<(u64, u32, usize)> = (0..256)
        .map(|i| (PHASE_US[i].swap(0, Relaxed), PHASE_CALLS[i].swap(0, Relaxed), i))
        .filter(|p| p.1 > 0)
        .collect();
    if all.is_empty() {
        return;
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    let per = |us: u64| us as f64 / 1000.0 / frames as f64;
    let total: u64 = all.iter().map(|p| p.0).sum();
    let names = PHASE_NAMES.get();
    let list = all
        .iter()
        .take(14)
        .map(|&(us, calls, id)| {
            let name = names.and_then(|n| n.get(id)).copied().map_or_else(|| format!("phase {id}"), str::to_owned);
            format!("{name} {:.2} ({:.1})", per(us), calls as f64 / frames as f64)
        })
        .collect::<Vec<_>>()
        .join("; ");
    tracing::info!(
        "the title's render phases (LARP_AB_TEST), recording ms a frame, threads added up (calls a frame):          all {:.2}; {list}",
        per(total)
    );
}
/// The frame pacing the player has, read at the first report and given back while the light
/// test runs.
static PLAYER_PACING: OnceLock<bool> = OnceLock::new();
/// The time from one frame's start to the next's, in microseconds, since the last report.
static GAPS: Mutex<(Option<std::time::Instant>, Vec<u32>)> = Mutex::new((None, Vec::new()));

/// Each frame's start (`crate::frame`), in a measuring run.
pub(crate) fn frame_began() {
    if !on() {
        return;
    }
    let now = std::time::Instant::now();
    let mut g = GAPS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(last) = g.0.replace(now) {
        let us = now.duration_since(last).as_micros().min(u128::from(u32::MAX)) as u32;
        if g.1.len() < 4096 {
            g.1.push(us);
        }
    }
}

/// How even a report's frames were.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Spacing {
    pub frames: usize,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    /// The mean change from one frame's time to the next: what is seen as uneven.
    pub jitter_ms: f64,
    /// Of pairs of frames, the share where a short one follows a long one or the other way
    /// round by more than 15 percent of the median: the stutter smooth pacing is for.
    pub zigzag: f64,
    /// Frames over twice the median.
    pub hitches: usize,
}

pub(crate) fn spacing(gaps: &[u32]) -> Spacing {
    if gaps.len() < 3 {
        return Spacing { frames: gaps.len(), ..Spacing::default() };
    }
    let ms: Vec<f64> = gaps.iter().map(|&us| f64::from(us) / 1000.0).collect();
    let mut sorted = ms.clone();
    sorted.sort_by(f64::total_cmp);
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q).round() as usize];
    let median = at(0.5);
    let deltas: Vec<f64> = ms.windows(2).map(|w| w[1] - w[0]).collect();
    let jitter = deltas.iter().map(|d| d.abs()).sum::<f64>() / deltas.len() as f64;
    let big = median * 0.15;
    let flips = deltas.windows(2).filter(|d| d[0].abs() > big && d[1].abs() > big && d[0].signum() != d[1].signum()).count();
    Spacing {
        frames: ms.len(),
        mean_ms: ms.iter().sum::<f64>() / ms.len() as f64,
        p50_ms: median,
        p95_ms: at(0.95),
        p99_ms: at(0.99),
        max_ms: *sorted.last().unwrap_or(&0.0),
        jitter_ms: jitter,
        zigzag: flips as f64 / (deltas.len() - 1).max(1) as f64,
        hitches: ms.iter().filter(|&&m| m > 2.0 * median).count(),
    }
}
/// Reports so far.
static TURN: AtomicU32 = AtomicU32::new(0);
/// Which of the settings' tests runs and what it has in the title now; `None` while none runs.
static TRIED: Mutex<Option<(&'static str, String)>> = Mutex::new(None);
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

/// Whether one of the settings' tests runs (light or program test).
pub(crate) fn trying() -> bool {
    TRYING.load(Relaxed)
}

/// Reports made so far.
pub fn reports() -> u32 {
    TURN.load(Relaxed)
}

/// What the settings' test `test` (as the log calls it) tries from here on (`None`: it has
/// ended).
pub fn tries(test: &'static str, what: Option<String>) {
    TRYING.store(what.is_some(), Relaxed);
    *TRIED.lock().unwrap_or_else(|e| e.into_inner()) = what.map(|what| (test, what));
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

/// With each report of the card's times: what the frames of it ran with and how even they
/// were, then the next turn.
pub(crate) fn report() {
    if !on() {
        return;
    }
    let player = *PLAYER_PACING.get_or_init(crate::frame::frame_pacing);
    let gaps = std::mem::take(&mut GAPS.lock().unwrap_or_else(|e| e.into_inner()).1);
    let s = spacing(&gaps);
    let tried = TRIED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let turn = TURN.fetch_add(1, Relaxed);
    let testing = tried.is_some();
    let more = MORE_NOW.load(Relaxed);
    let pacing = crate::frame::frame_pacing();
    let card = crate::cardmem::figures();
    let (card_used_mb, card_budget_mb) = card.map_or((0, 0), |f| (f.used >> 20, f.budget >> 20));
    match tried {
        Some((test, setting)) => tracing::info!(
            setting,
            frames = s.frames,
            frame_ms = %format!("{:.2}", s.mean_ms),
            p99_ms = %format!("{:.2}", s.p99_ms),
            jitter_ms = %format!("{:.2}", s.jitter_ms),
            frame_overlap = crate::overlap::on(),
            copy_wait_on_cpu = crate::copywait::on(),
            prelude_uploads = crate::host::prelude_uploads_on(),
            // Builds ran in it: its frames are not like the others' (`scripts/ab_report.py`).
            building = crate::tuning::last_report_building(),
            "{test}: the frames of this report ran with"
        ),
        // The two switched first: `scripts/ab_report.py` takes the first as switched every turn
        // and the second every second turn.
        None => tracing::info!(
            // The turn's own limit: `LARP_FRAME_OVERLAP` holds 384 whatever it is (below).
            more_lists = LIST_LIMIT.load(Relaxed) > crate::host::LATE_MOST,
            record_priority = RECORD_HIGH.load(Relaxed),
            primary_cores = PRIMARY.load(Relaxed),
            object_direct = OBJECT_DIRECT.load(Relaxed) && crate::bufobj::direct_wanted(),
            frame_pacing = pacing,
            more_translators = more,
            frames = s.frames,
            frame_ms = %format!("{:.2}", s.mean_ms),
            p50_ms = %format!("{:.2}", s.p50_ms),
            p95_ms = %format!("{:.2}", s.p95_ms),
            p99_ms = %format!("{:.2}", s.p99_ms),
            max_ms = %format!("{:.1}", s.max_ms),
            jitter_ms = %format!("{:.2}", s.jitter_ms),
            zigzag = %format!("{:.3}", s.zigzag),
            hitches = s.hitches,
            card_used_mb,
            card_budget_mb,
            frame_overlap = crate::overlap::on(),
            copy_wait_on_cpu = crate::copywait::on(),
            prelude_uploads = crate::host::prelude_uploads_on(),
            "a/b test (LARP_AB_TEST): the frames of this report ran with"
        ),
    }
    phase_line(s.frames);
    // The next report's: factor k on in turns where bit k of the turn's number is set, and all
    // as VODKA has them while the light test runs.
    let next = turn + 1;
    // 0.5.16: nothing is switched while the player drives. In 0.5.15's turns with the recording
    // raised and the title's threads on primary cores the game froze for two seconds and
    // stuttered; the rounds of a test run (`apps/larp` `preset.rs`) compare starts instead.
    let bit = |k: usize| ROTATE && !testing && (next >> k) & 1 == 1;
    debug_assert!(FACTORS == 4);
    LIST_LIMIT.store(if bit(0) { MORE_LISTS } else { crate::host::LATE_MOST }, Relaxed);
    RECORD_HIGH.store(bit(1), Relaxed);
    if PRIMARY.swap(bit(2), Relaxed) != bit(2)
        && let Some(set) = PRIMARY_CALL.get()
    {
        set(bit(2));
    }
    OBJECT_DIRECT.store(bit(3), Relaxed);
    if pacing != player {
        crate::frame::set_frame_pacing(player);
    }
    if more && crate::host::host().is_some() && crate::list::try_more_translators(false) {
        MORE_NOW.store(false, Relaxed);
    }
}

#[cfg(test)]
mod ab_test_tests {
    use super::{asked, level, spacing};

    #[test]
    fn spacing_sees_short_long_frames_that_the_mean_hides() {
        let even = spacing(&[25_000; 40]);
        let zig: Vec<u32> = (0..40).map(|i| if i % 2 == 0 { 20_000 } else { 30_000 }).collect();
        let zig = spacing(&zig);
        assert!((even.mean_ms - zig.mean_ms).abs() < 0.01);
        assert_eq!((even.zigzag, even.hitches), (0.0, 0));
        assert!(zig.zigzag > 0.9 && zig.jitter_ms > 9.0, "{zig:?}");
        let hitch = spacing(&[10_000, 10_000, 10_000, 50_000, 10_000, 10_000]);
        assert_eq!(hitch.hitches, 1);
        assert_eq!(spacing(&[1, 2]).frames, 2);
    }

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
