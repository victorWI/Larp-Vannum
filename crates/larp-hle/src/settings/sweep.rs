//! Larp-Vannum's light test, F12 in a measuring run: while the player stands still in a street
//! with many lamps, the programs of bounced light run in each translation there is
//! (`larp_gpu::vannum::light_sorts`), one after the other, each between two reports of the
//! card's times with the usual ones. The log then says which is the fastest in that very place
//! (`scripts/ab_report.py`). The picture stays the same but for what a translation gets wrong.
//!
//! It stands here because the title asks its settings manager once a frame, also while the
//! game is paused. (Until 0.5.4 the test tried the title's quality settings. None of them was
//! worth anything here.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use larp_gpu::{abtest, overlay, vannum};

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
/// After this the test begins with what is made (0.5.7: three translations ran for minutes).
const BUILD_AT_MOST: std::time::Duration = std::time::Duration::from_secs(75);

struct Test {
    /// Empty while the sorts are being made.
    turns: Vec<usize>,
    at: usize,
    /// Reports there were when this turn began.
    from: u32,
    /// The part made, as last shown.
    built: f32,
    began: std::time::Instant,
}

static ASKED: AtomicBool = AtomicBool::new(false);
static TEST: Mutex<Option<Test>> = Mutex::new(None);

/// Asks for the test; again while it runs: ends it.
pub fn start_test() {
    ASKED.store(true, Relaxed);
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
    if !abtest::on() || !(ASKED.load(Relaxed) || running()) {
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
            "light test (F12): the title's settings update is not running, the input poll steps the test"
        );
    }
    step();
}

/// Once a frame of the title's in a measuring run.
pub(super) fn step() {
    let mut guard = TEST.lock().unwrap_or_else(|e| e.into_inner());
    let reports = abtest::reports();
    if ASKED.swap(false, Relaxed) {
        if guard.is_some() {
            end(&mut guard, "stopped");
            return;
        }
        vannum::want_light_sorts();
        tracing::info!("light test (F12): starts");
        abtest::tries(Some("making".to_owned()));
        overlay::show_test("Building the programs to test.", BUILDING, 0.0);
        pictures::clear();
        *guard = Some(Test { turns: Vec::new(), at: 0, from: reports, built: 0.0, began: std::time::Instant::now() });
        return;
    }
    let Some(test) = guard.as_mut() else { return };
    if test.turns.is_empty() {
        let waited = test.began.elapsed() > BUILD_AT_MOST;
        let made: Option<Vec<usize>> =
            (0..vannum::light_sorts().len()).map(|at| vannum::light_sort_made(at, waited)).collect();
        let Some(made) = made else {
            let done = vannum::light_sorts_progress();
            if done != test.built {
                test.built = done;
                overlay::show_test("Building the programs to test.", BUILDING, done);
            }
            return;
        };
        test.turns = turns(&made);
        test.from = reports;
        tracing::info!(?made, waited, turns = test.turns.len(), "light test (F12): made, the turns begin");
        if waited {
            tracing::info!(still = ?vannum::light_sorts_still_making(), "light test (F12): not made in time, the usual ones run in their place");
        }
        hold(&test.turns, 0);
        return;
    }
    // A turn begins right behind a report, so the next one is all its own.
    if reports == test.from {
        return;
    }
    test.at += 1;
    test.from = reports;
    if test.at == test.turns.len() {
        end(&mut guard, "done");
    } else {
        hold(&test.turns, test.at);
    }
}

fn end(guard: &mut Option<Test>, how: &str) {
    *guard = None;
    tracing::info!(how, "light test (F12): ended");
    vannum::hold_light_sort(None);
    abtest::tries(None);
    overlay::hide_test();
}

fn hold(turns: &[usize], at: usize) {
    vannum::hold_light_sort(Some(turns[at]));
    let name = vannum::light_sorts().nth(turns[at]).unwrap_or("?");
    let label = if turns[at] == 0 { "as it was".to_owned() } else { format!("light={name}") };
    pictures::take(at, &label);
    abtest::tries(Some(label));
    let left = (turns.len() - at) * 5;
    overlay::show_test(
        "Testing the light programs. Stand still, hands off.",
        &format!("About {}:{:02} left. F12 or F10 > Vannum stops it.", left / 60, left % 60),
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
                tracing::warn!(error = %e, name, "light test (F12): no picture of this turn");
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
