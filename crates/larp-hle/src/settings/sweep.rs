//! Larp-Vannum's settings test, F12 in a measuring run: while the player stands still, the
//! title's own quality settings go to their lowest one after the other, each for one report
//! of the card's times with a report as it was before and after it. The log then says which
//! of them is worth anything in that very place (`scripts/ab_report.py`).
//!
//! Nothing is saved: the settings file and the menu keep what they have, and every setting
//! goes back by itself. What makes the title stop for a moment comes last.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use larp_gpu::{abtest, overlay};

/// The settings tried and the value each gets.
const NOW: &[(&str, f64)] = &[
    ("timecycle_quality", 0.0),
    ("lighting_quality", 0.0),
    ("volumetrics_quality", 0.0),
    ("particle_quality", 0.0),
    ("alpha_transmission", 0.0),
    ("rt_directional_shadows", 0.0),
    ("rt_local_shadows", 0.0),
    ("rt_lod_light_shadows", 0.0),
    ("rt_dynamic_shadows", 0.0),
    ("shadow_alpha_shadow_quality", 0.0),
    ("shadow_grass_shadows", 0.0),
    ("shadow_long_shadows", 0.0),
    ("shadow_particle_shadows", 0.0),
    ("directional_screen_space_shadow_quality", 0.0),
    ("ssro_sample_count", 1.0),
    ("bvh_quality", 0.0),
    ("decal_quality", 0.0),
    ("tree_quality", 0.0),
    ("pom_quality", 0.0),
    ("water_quality", 0.0),
    ("imposter_quality", 0.0),
    ("world_height_shadow_quality", 0.0),
];
/// With the title's frame reset: two reports each, the first has the stop in it.
const RESET: &[(&str, f64)] = &[
    ("global_illumination_quality", 0.0),
    ("local_shadow_quality", 0.0),
    ("directional_shadow_quality", 0.0),
    ("volumetrics_lighting_quality", 0.0),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Try {
    pub key: &'static str,
    pub value: f64,
    resets: bool,
}

/// One state of the title for so many reports.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Phase {
    what: Option<Try>,
    reports: u32,
}

/// The phases for the settings that are not already at the value tried (`now` says each
/// one's, `None` if the title has not shown it yet).
fn phases(now: impl Fn(&str) -> Option<f64>) -> Vec<Phase> {
    let one = |resets| move |&(key, value): &(&'static str, f64)| Try { key, value, resets };
    // The report that runs when the key is pressed has other frames in it too.
    let mut all = vec![Phase { what: None, reports: 2 }];
    for what in NOW.iter().map(one(false)).chain(RESET.iter().map(one(true))) {
        if now(what.key).is_some_and(|v| v != what.value) {
            let reports = if what.resets { 2 } else { 1 };
            all.push(Phase { what: Some(what), reports });
            all.push(Phase { what: None, reports });
        }
    }
    all
}

struct Test {
    phases: Vec<Phase>,
    at: usize,
    /// Reports there were when this phase began.
    from: u32,
}

static ASKED: AtomicBool = AtomicBool::new(false);
static TEST: Mutex<Option<Test>> = Mutex::new(None);
/// The setting tried last: its value in the title's blocks is ours or on its way back.
static HELD: Mutex<Option<&'static str>> = Mutex::new(None);

/// Asks for the test; again while it runs: ends it.
pub fn start_test() {
    ASKED.store(true, Relaxed);
}

/// What changes in the title's block now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Change {
    pub back: Option<&'static str>,
    pub to: Option<Try>,
}

/// Once a frame, with nothing of the title's pending: the next change, if it is time.
pub(super) fn step(now: impl Fn(&str) -> Option<f64>) -> Option<Change> {
    let mut guard = TEST.lock().unwrap_or_else(|e| e.into_inner());
    let reports = abtest::reports();
    if ASKED.swap(false, Relaxed) {
        if guard.is_none() {
            let known = |key: &str| now(key).map_or("?".to_owned(), |v| v.to_string());
            let before: Vec<_> = NOW.iter().chain(RESET).map(|(key, _)| format!("{key}={}", known(key))).collect();
            let phases = phases(&now);
            tracing::info!(settings = phases.len() / 2, before = before.join(" "), "settings test: starts");
            say(&phases, 0);
            *guard = Some(Test { phases, at: 0, from: reports });
            return None;
        }
        return Some(end(&mut guard, "stopped"));
    }
    let test = guard.as_mut()?;
    // A phase begins right behind a report, so the next one is all its own.
    if reports.wrapping_sub(test.from) < test.phases[test.at].reports {
        return None;
    }
    let back = test.phases[test.at].what.map(|t| t.key);
    test.at += 1;
    test.from = reports;
    let Some(phase) = test.phases.get(test.at).copied() else {
        return Some(end(&mut guard, "done"));
    };
    say(&test.phases, test.at);
    (back.is_some() || phase.what.is_some()).then(|| {
        if let Some(t) = phase.what {
            *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(t.key);
        }
        Change { back, to: phase.what }
    })
}

fn end(guard: &mut Option<Test>, how: &str) -> Change {
    let back = guard.take().and_then(|t| t.phases.get(t.at).and_then(|p| p.what)).map(|t| t.key);
    tracing::info!(how, "settings test: ended");
    abtest::tries(None);
    overlay::hide_test();
    Change { back, to: None }
}

fn say(phases: &[Phase], at: usize) {
    let left: u32 = phases[at..].iter().map(|p| p.reports).sum::<u32>() * 5;
    let what = phases[at].what;
    abtest::tries(Some(what.map_or("as it was".to_owned(), |t| format!("{}={}", t.key, t.value))));
    overlay::show_test(
        "Testing settings. Stand still, hands off.",
        &format!("About {}:{:02} left. F12 stops it.", left / 60, left % 60),
        at as f32 / phases.len() as f32,
    );
}

/// Whether the title's blocks may hold the test's value of `key`, not the title's own.
pub(super) fn holds(key: &str) -> bool {
    HELD.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|k| k == key)
}

#[cfg(test)]
mod settings_test_tests {
    use super::*;

    #[test]
    fn each_setting_stands_between_two_phases_as_it_was() {
        let all = phases(|_| Some(2.0));
        assert_eq!(all.len(), 1 + 2 * (NOW.len() + RESET.len()));
        assert!(all.iter().step_by(2).all(|p| p.what.is_none()));
        assert!(all.iter().skip(1).step_by(2).all(|p| p.what.is_some()));
        let first_reset = all.iter().position(|p| p.what.is_some_and(|t| t.resets)).unwrap();
        assert!(all[first_reset..].iter().all(|p| p.reports == 2), "the stops come last");
        // What is already there, or not known, is left out.
        assert_eq!(phases(|_| None).len(), 1);
        let low = phases(|key| Some(if key == "lighting_quality" { 0.0 } else { 1.0 }));
        assert!(low.iter().all(|p| p.what.is_none_or(|t| t.key != "lighting_quality")));
        // A count of one is what the test sets it to.
        assert!(low.iter().all(|p| p.what.is_none_or(|t| t.key != "ssro_sample_count")));
    }

    #[test]
    fn every_setting_tried_is_one_of_the_titles_and_takes_effect_in_the_run() {
        use larp_game::settings::{SETTINGS, When};
        for (list, resets) in [(NOW, false), (RESET, true)] {
            for (key, value) in list {
                let def = SETTINGS.iter().find(|d| d.key == *key).unwrap_or_else(|| panic!("{key}"));
                assert!(def.target.in_block() && def.choices.iter().any(|c| c.value == *value), "{key}");
                assert_eq!(matches!(def.when, When::Reset), resets, "{key}");
                assert!(!matches!(def.when, When::Start(_)), "{key}");
            }
        }
    }
}
