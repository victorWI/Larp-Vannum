//! Larp-Vannum's light test, F12 in a measuring run: while the player stands still in a street
//! with many lamps, the programs of bounced light run in each translation there is
//! (`larp_gpu::vannum::light_sorts`), one after the other, each between two reports of the
//! card's times with the usual ones. The log then says which is the fastest in that very place
//! (`scripts/ab_report.py`). The picture stays the same but for what a translation gets wrong.
//!
//! It stands here because the title asks its settings manager once a frame, also while the
//! game is paused. (Until 0.5.4 the test tried the title's quality settings. None of them was
//! worth anything here.)
//!
//! 0.5.17: the program test (F10 > Vannum) runs the same way, with the heaviest compute
//! programs of the place in every translation there is (`larp_gpu::tuning`): it compares each
//! program's own card time, and keeps what clearly wins for the next starts.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

use larp_gpu::{abtest, overlay, tuning, vannum};

/// How often each sort has its turn.
const ROUNDS: usize = 3;

/// The sorts by turn, for those made (`made`: how many programs have each): the usual one,
/// one of the others, the usual one, the next.
fn turns(made: &[usize]) -> Vec<usize> {
    // The report that runs when the key is pressed has other frames in it too.
    let mut all = vec![0];
    for _ in 0..ROUNDS {
        for at in (1..made.len()).filter(|&at| made[at] > 0) {
            all.extend([0, at]);
        }
    }
    all.push(0);
    all
}

const BUILDING: &str = "One or two minutes. Stand still. F12 or F10 > Vannum stops it.";
const BUILDING_PROGRAMS: &str = "A few minutes. Stand still. F10 > Vannum stops it.";
const WAITING_FOR_OTHERS: &str = "Waiting for other programs to finish building. Stand still.";
const MEASURING: &str = "Close the menu and stand still: about ten seconds.";
/// After this the test begins with what is made (0.5.7: three translations ran for minutes).
const BUILD_AT_MOST: std::time::Duration = std::time::Duration::from_secs(75);
/// The program test has more to make: up to eight programs in four sorts. Its turns never
/// begin while something is being made (the processor would be busier in some turns than in
/// others): after this what has not begun to be made is not tried, and what is being made is
/// waited for, up to [`BUILD_PROGRAMS_GIVE_UP`]; then the test ends with nothing kept.
const BUILD_PROGRAMS_AT_MOST: std::time::Duration = std::time::Duration::from_secs(300);
const BUILD_PROGRAMS_GIVE_UP: std::time::Duration = std::time::Duration::from_secs(600);
/// How long a note of how the program test ended stays on screen.
const NOTE_MS: u64 = 6000;
/// The programs get their place as the test begins, and are seen by the next dispatch of each.
const BUILD_PROGRAMS_AT_LEAST: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Light,
    Programs,
}

impl Kind {
    /// As the log calls it.
    fn name(self) -> &'static str {
        match self {
            Kind::Light => "light test (F12)",
            Kind::Programs => "program test (F10)",
        }
    }
}

struct Test {
    kind: Kind,
    /// Empty while the sorts are being made.
    turns: Vec<usize>,
    at: usize,
    /// Reports there were when this turn began.
    from: u32,
    /// The part made, as last shown.
    built: f32,
    began: std::time::Instant,
    /// The program test's: whether it has its programs yet, and the reports there were when
    /// the menu closed (it takes them from a report all its own after that).
    begun: bool,
    closed_at: Option<u32>,
    /// The program test's: the winners' turns together are added.
    confirming: bool,
}

/// The test asked for: 0 none, 1 the light test, 2 the program test.
static ASKED: AtomicU8 = AtomicU8::new(0);
/// When the note that there is no program test goes, by [`clock`]; 0: none shown.
static NOTE_UNTIL: AtomicU64 = AtomicU64::new(0);
static TEST: Mutex<Option<Test>> = Mutex::new(None);

/// Asks for the light test; again while a test runs: ends it.
pub fn start_test() {
    ASKED.store(1, Relaxed);
}

/// Asks for the program test; again while a test runs: ends it.
pub fn start_program_test() {
    ASKED.store(2, Relaxed);
}

/// The test is running (or being made).
pub fn running() -> bool {
    TEST.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Milliseconds since [`clock`]'s start at the title's last settings update, 0 before the first.
static LAST_ASK: AtomicU64 = AtomicU64::new(0);
static ON_THE_POLL: AtomicBool = AtomicBool::new(false);

fn clock() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// The title's settings update ran: the test steps there.
pub(super) fn title_asked() {
    LAST_ASK.store(clock(), Relaxed);
}

/// From the input poll, many times a second. The test steps in the title's settings update
/// ([`step`]); 0.5.12 showed a run where F12 was pressed and the test never began. When that
/// update has not run for a second, the poll steps the test in its place (the steps only touch
/// shared state), and says so in the log once.
pub fn poll() {
    if !abtest::on() || !(ASKED.load(Relaxed) != 0 || running() || NOTE_UNTIL.load(Relaxed) != 0) {
        return;
    }
    let now = clock();
    let last = LAST_ASK.load(Relaxed);
    if last != 0 && now.saturating_sub(last) < 1000 {
        return;
    }
    static LAST_STEP: AtomicU64 = AtomicU64::new(0);
    if now.saturating_sub(LAST_STEP.load(Relaxed)) < 16 {
        return;
    }
    LAST_STEP.store(now, Relaxed);
    if !ON_THE_POLL.swap(true, Relaxed) {
        tracing::warn!(
            title_asked_ms_ago = (last != 0).then(|| now - last),
            "settings test: the title's settings update is not running, the input poll steps the test"
        );
    }
    step();
}

/// Once a frame of the title's in a measuring run.
pub(super) fn step() {
    let mut guard = TEST.lock().unwrap_or_else(|e| e.into_inner());
    let reports = abtest::reports();
    let asked = ASKED.swap(0, Relaxed);
    if asked != 0 {
        if guard.is_some() {
            end(&mut guard, "stopped");
            return;
        }
        let kind = if asked == 2 { Kind::Programs } else { Kind::Light };
        let light = kind == Kind::Light;
        *guard = Some(Test {
            kind,
            turns: Vec::new(),
            at: 0,
            from: reports,
            built: 0.0,
            began: std::time::Instant::now(),
            begun: light,
            closed_at: None,
            confirming: false,
        });
        if light {
            vannum::want_light_sorts();
            begun(kind);
        } else {
            overlay::show_test("Measuring this place first.", MEASURING, 0.0);
        }
        return;
    }
    let until = NOTE_UNTIL.load(Relaxed);
    if until != 0 && clock() > until {
        NOTE_UNTIL.store(0, Relaxed);
        if guard.is_none() {
            overlay::hide_test();
        }
    }
    let Some(test) = guard.as_mut() else { return };
    let kind = test.kind;
    if !test.begun {
        // The heaviest programs of a report with the menu closed all through it.
        if crate::modules::gameinput::f10_open() {
            test.closed_at = None;
            return;
        }
        let closed = *test.closed_at.get_or_insert(reports);
        if reports < closed + 2 {
            return;
        }
        if let Err(why) = tuning::begin() {
            tracing::info!(why, "program test (F10): not begun");
            *guard = None;
            overlay::show_test("No program test here.", &why, 1.0);
            NOTE_UNTIL.store(clock() + NOTE_MS, Relaxed);
            return;
        }
        test.begun = true;
        test.began = std::time::Instant::now();
        begun(kind);
        return;
    }
    if test.turns.is_empty() {
        let waited = test.began.elapsed() > if kind == Kind::Light { BUILD_AT_MOST } else { BUILD_PROGRAMS_AT_MOST };
        let made: Option<Vec<usize>> = match kind {
            // Not while builds are being made, unless it waited (0.5.7: they ran for minutes).
            Kind::Light if !waited && vannum::builds_in_flight() > 0 => None,
            Kind::Light => (0..vannum::light_sorts().len()).map(|at| vannum::light_sort_made(at, waited)).collect(),
            Kind::Programs if test.began.elapsed() < BUILD_PROGRAMS_AT_LEAST => None,
            Kind::Programs => tuning::made(test.began.elapsed(), waited),
        };
        if made.is_none() && kind == Kind::Programs && test.began.elapsed() > BUILD_PROGRAMS_GIVE_UP {
            tracing::info!(
                still = ?tuning::still_making(),
                "program test (F10): the builds took too long; it ends rather than time the turns while they run"
            );
            end_with(&mut guard, "stopped", Some("Building took too long. Nothing changed."));
            return;
        }
        if made.as_ref().is_some_and(|m| m.iter().skip(1).all(|&n| n == 0)) && kind == Kind::Programs {
            tracing::info!(?made, "program test (F10): no other build of these programs to try");
            end_with(&mut guard, "stopped", Some("These programs have no other build to try. Nothing changed."));
            return;
        }
        let Some(made) = made else {
            let done = if kind == Kind::Light { vannum::light_sorts_progress() } else { tuning::progress() };
            if done != test.built {
                test.built = done;
                // Its own are made: what is left is other programs' (a pick, or the title's).
                let text = if done >= 1.0 { WAITING_FOR_OTHERS } else { building(kind) };
                overlay::show_test("Building the programs to test.", text, done);
            }
            return;
        };
        test.turns = turns(&made);
        test.from = reports;
        if kind == Kind::Programs {
            tuning::turns_begin();
        }
        tracing::info!(?made, waited, turns = test.turns.len(), "{}: made, the turns begin", kind.name());
        if waited {
            let still = if kind == Kind::Light { vannum::light_sorts_still_making() } else { tuning::still_making() };
            tracing::info!(?still, "{}: not made in time, the usual ones run in their place", kind.name());
        }
        hold(kind, &test.turns, 0);
        return;
    }
    // A turn begins right behind a report, so the next one is all its own.
    if reports == test.from {
        return;
    }
    test.at += 1;
    test.from = reports;
    if test.at == test.turns.len() && kind == Kind::Programs && !test.confirming {
        // The winners, if any, together against as it was before they are kept.
        test.confirming = true;
        let more = tuning::confirm(test.at);
        test.turns.extend(more);
    }
    if test.at == test.turns.len() {
        end(&mut guard, "done");
    } else {
        hold(kind, &test.turns, test.at);
    }
}

/// The test has what it tries: the sorts are being made.
fn begun(kind: Kind) {
    tracing::info!("{}: starts", kind.name());
    abtest::tries(kind.name(), Some("making".to_owned()));
    overlay::show_test("Building the programs to test.", building(kind), 0.0);
    pictures::clear();
}

fn building(kind: Kind) -> &'static str {
    if kind == Kind::Light { BUILDING } else { BUILDING_PROGRAMS }
}

fn end(guard: &mut Option<Test>, how: &str) {
    end_with(guard, how, None);
}

/// As [`end`], with `note` on screen for a while: why it ended, where it was not the player.
fn end_with(guard: &mut Option<Test>, how: &str, note: Option<&str>) {
    let Some(test) = guard.take() else { return };
    tracing::info!(how, "{}: ended", test.kind.name());
    let came = match test.kind {
        Kind::Light => {
            vannum::hold_light_sort(None);
            vannum::light_test_over();
            None
        }
        Kind::Programs => tuning::end(how == "done"),
    };
    abtest::tries(test.kind.name(), None);
    overlay::hide_test();
    if let Some(note) = note.map(str::to_owned).or(came) {
        overlay::show_test("Program test", &note, 1.0);
        NOTE_UNTIL.store(clock() + NOTE_MS, Relaxed);
    }
}

fn hold(kind: Kind, turns: &[usize], at: usize) {
    let label = match kind {
        Kind::Light => {
            vannum::hold_light_sort(Some(turns[at]));
            let name = vannum::light_sorts().nth(turns[at]).unwrap_or("?");
            if turns[at] == 0 { "as it was".to_owned() } else { format!("light={name}") }
        }
        Kind::Programs => tuning::turn(at, turns[at]),
    };
    pictures::take(at, &label);
    abtest::tries(kind.name(), Some(label));
    let left = (turns.len() - at) * 5;
    let (what, stop) = match kind {
        Kind::Light => ("Testing the light programs. Stand still, hands off.", "F12 or F10 > Vannum"),
        Kind::Programs => ("Testing the heaviest programs. Stand still, hands off.", "F10 > Vannum"),
    };
    overlay::show_test(
        what,
        &format!("About {}:{:02} left. {stop} stops it.", left / 60, left % 60),
        at as f32 / turns.len() as f32,
    );
}

/// A small picture of each turn, halfway through it, in `logs/test-pictures` beside the log
/// (`collect-logs.ps1` takes them): what each translation draws, for a player who saw glitches
/// and cars vanish during the test and could not say in which turn.
mod pictures {
    use std::path::PathBuf;

    fn folder() -> Option<PathBuf> {
        let log = PathBuf::from(std::env::var_os("LARP_LOG_FILE")?);
        Some(log.parent()?.join("test-pictures"))
    }

    /// The last test's pictures gone.
    pub(super) fn clear() {
        let Some(folder) = folder() else { return };
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.path().extension().is_some_and(|e| e == "png") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    pub(super) fn take(at: usize, label: &str) {
        let Some(folder) = folder() else { return };
        let name = format!("{at:02}-{}.png", file_name(label));
        // Waits for a present: not on the title's thread.
        let _ = std::thread::Builder::new().name("vannum-test-picture".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            let saved = (|| -> Result<(), String> {
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                let (_, png) = larp_gpu::capture::photo::capture_png_scaled(2).map_err(|e| e.to_string())?;
                std::fs::write(folder.join(&name), png).map_err(|e| e.to_string())
            })();
            if let Err(e) = saved {
                tracing::warn!(error = %e, name, "settings test: no picture of this turn");
            }
        });
    }

    pub(super) fn file_name(label: &str) -> String {
        label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
    }
}

#[cfg(test)]
mod light_test_tests {
    use super::{ROUNDS, pictures, turns};

    #[test]
    fn a_turns_picture_has_a_plain_file_name() {
        assert_eq!(pictures::file_name("light=balanced"), "light-balanced");
        assert_eq!(pictures::file_name("as it was"), "as-it-was");
    }

    #[test]
    fn each_sort_stands_between_two_turns_of_the_usual_one() {
        let all = turns(&[5, 5, 4, 5]);
        assert_eq!(all.len(), 2 + 2 * 3 * ROUNDS);
        for (i, &at) in all.iter().enumerate().filter(|(_, at)| **at != 0) {
            assert_eq!((all[i - 1], all[i + 1]), (0, 0), "{at}");
        }
        assert_eq!(all.iter().filter(|at| **at == 2).count(), ROUNDS);
        // One that no program has is left out.
        assert!(!turns(&[5, 0, 5]).contains(&1));
    }
}
