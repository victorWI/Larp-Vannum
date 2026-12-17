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
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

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

const BUILDING: &str = "One or two minutes. Stand still. F12 stops it.";

struct Test {
    /// Empty while the sorts are being made.
    turns: Vec<usize>,
    at: usize,
    /// Reports there were when this turn began.
    from: u32,
    /// The part made, as last shown.
    built: f32,
}

static ASKED: AtomicBool = AtomicBool::new(false);
static TEST: Mutex<Option<Test>> = Mutex::new(None);

/// Asks for the test; again while it runs: ends it.
pub fn start_test() {
    ASKED.store(true, Relaxed);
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
        *guard = Some(Test { turns: Vec::new(), at: 0, from: reports, built: 0.0 });
        return;
    }
    let Some(test) = guard.as_mut() else { return };
    if test.turns.is_empty() {
        let made: Option<Vec<usize>> = (0..vannum::light_sorts().len()).map(vannum::light_sort_made).collect();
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
        tracing::info!(?made, turns = test.turns.len(), "light test (F12): made, the turns begin");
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
    abtest::tries(Some(if turns[at] == 0 { "as it was".to_owned() } else { format!("light={name}") }));
    let left = (turns.len() - at) * 5;
    overlay::show_test(
        "Testing the light programs. Stand still, hands off.",
        &format!("About {}:{:02} left. F12 stops it.", left / 60, left % 60),
        at as f32 / turns.len() as f32,
    );
}

#[cfg(test)]
mod light_test_tests {
    use super::{ROUNDS, turns};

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
