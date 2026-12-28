//! Larp-Vannum's program test (F10 > Vannum in a measuring run): the heaviest compute programs
//! of the place the player stands in, each in every translation `pipeline::sorts` can make, by
//! turns with "as it was" between, as the light test runs its sorts. The light test compares
//! whole frames, which the processor holds at about 31 ms whatever the card does; this compares
//! each program's own card time (`crate::cardzones`), which moves by hundredths of a
//! millisecond. A sort wins only where it was faster in every round, and by clearly more than
//! "as it was" moved between two of its turns.
//!
//! What wins goes to [`FILE`] beside the program, for this card, and runs from then on: at
//! the next start the title's pipelines of those programs get it made as the light pick is.
//! "Tested programs" on the Vannum page (`LARP_TUNED_PROGRAMS`) turns that off. The programs
//! that follow "Light programs" are left to it. Every sort is the same program with its values
//! made in other places (`larp_shader::emit::recipe`): the picture stays as it is, and the
//! test takes a picture of each turn as the light test does, to show it.
//!
//! Not yet: draws (the heaviest after 39f0e9aeb156a61c is a pixel program's, in many title
//! pipelines, each with its own state), and sorts beyond the profiles (waves of 32 lanes).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::pipeline::sorts;

/// The test's picks, `program = sort` a line.
pub const FILE: &str = "vannum-programs.ini";
/// "Tested programs": `0` leaves the picks of [`FILE`] out.
pub const SWITCH: &str = "LARP_TUNED_PROGRAMS";

/// So many of the heaviest are tried.
const CANDIDATES: usize = 8;
/// Lighter ones cannot win enough to matter.
const LEAST_MS: f64 = 0.1;
/// The reports the heaviest are taken from: about the last ten seconds.
const RECENT_REPORTS: usize = 2;
/// A win: in at least so many rounds, faster in each, by at least this much and this share of
/// the program's time, and by twice what "as it was" moved between two of its turns.
const MIN_ROUNDS: usize = 2;
const MIN_GAIN_MS: f64 = 0.03;
const MIN_SHARE: f64 = 0.05;
const NOISE_TIMES: f64 = 2.0;

/// The hash of a compute program in the name its dispatches' card time goes under
/// (`crate::cardzones::pipeline`): `compute <hash>`, or `<name> [compute <hash>]`.
pub(crate) fn compute_hash(name: &str) -> Option<&str> {
    let at = name.rfind("compute ")?;
    let hash = name.get(at + 8..at + 24)?;
    let rest = &name[at + 24..];
    (hash.bytes().all(|b| b.is_ascii_hexdigit()) && (rest.is_empty() || rest.starts_with(']'))).then_some(hash)
}

/// The compute programs' card time, ms a frame by hash, of the last reports, and the names
/// their time goes under.
struct Recent {
    reports: VecDeque<HashMap<String, f64>>,
    names: BTreeMap<String, String>,
}

static RECENT: Mutex<Recent> = Mutex::new(Recent { reports: VecDeque::new(), names: BTreeMap::new() });

/// One program in the test.
struct Program {
    hash: String,
    name: String,
    place: usize,
    /// Its time when the test began, ms a frame.
    before: f64,
    /// The sort it runs with outside the test.
    own: usize,
}

struct Test {
    programs: Vec<Program>,
    /// What each trial runs: the first "as it was", the others a sort.
    trials: Vec<Option<usize>>,
    /// By trial, by program: whether it has that sort, as the turns began. Those that do not
    /// stay as they were in its turns, also if the sort is made later.
    ready: Vec<Vec<bool>>,
    /// The turn running now and its trial.
    now: Option<(usize, usize)>,
    /// By turn: its trial, and each program's ms a frame (sum, reports).
    seen: BTreeMap<usize, (usize, Vec<(f64, u32)>)>,
}

static TEST: Mutex<Option<Test>> = Mutex::new(None);

fn test() -> std::sync::MutexGuard<'static, Option<Test>> {
    TEST.lock().unwrap_or_else(|e| e.into_inner())
}

/// With each report of the card's times (`crate::cardzones::report`), before the a/b test's
/// line: every named piece of work with its ms a frame. Keeps the compute programs', and in a
/// program test gives the turn running its programs' times.
pub(crate) fn report<'a>(work: impl Iterator<Item = (&'a str, f64)>) {
    let mut by_hash: HashMap<String, f64> = HashMap::new();
    {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        for (name, ms) in work {
            if let Some(hash) = compute_hash(name) {
                *by_hash.entry(hash.to_owned()).or_default() += ms;
                if !recent.names.contains_key(hash) {
                    recent.names.insert(hash.to_owned(), name.to_owned());
                }
            }
        }
        recent.reports.push_back(by_hash.clone());
        while recent.reports.len() > RECENT_REPORTS {
            recent.reports.pop_front();
        }
    }
    let mut guard = test();
    let Some(test) = guard.as_mut() else { return };
    let Some((turn, trial)) = test.now else { return };
    let entry = test.seen.entry(turn).or_insert_with(|| (trial, vec![(0.0, 0); test.programs.len()]));
    let mut text = Vec::new();
    for (p, program) in test.programs.iter().enumerate() {
        let ms = by_hash.get(&program.hash).copied().unwrap_or(0.0);
        entry.1[p].0 += ms;
        entry.1[p].1 += 1;
        text.push(format!("{}={ms:.3}", program.hash));
    }
    tracing::info!(
        turn,
        setting = label(&test.trials, trial),
        programs = text.join(" "),
        "program test (F10): this report's programs, ms a frame"
    );
}

fn label(trials: &[Option<usize>], trial: usize) -> String {
    match trials.get(trial).copied().flatten() {
        None => "as it was".to_owned(),
        Some(at) => format!("programs={}", sorts::SORTS[at].0),
    }
}

/// Begins the test: the heaviest compute programs of the last reports get a place and every
/// sort made. How many trials there are (the first "as it was"); `Err`: why there is no test.
pub fn begin() -> Result<usize, String> {
    if !crate::abtest::on() {
        return Err("not a measuring run".into());
    }
    let (heaviest, names) = {
        let recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        let reports = recent.reports.len().max(1) as f64;
        let mut sum: HashMap<&str, f64> = HashMap::new();
        for report in &recent.reports {
            for (hash, ms) in report {
                *sum.entry(hash.as_str()).or_default() += ms / reports;
            }
        }
        let mut all: Vec<(String, f64)> = sum.into_iter().map(|(h, ms)| (h.to_owned(), ms)).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        (all, recent.names.clone())
    };
    let mut programs = Vec::new();
    for (hash, ms) in heaviest {
        if programs.len() == CANDIDATES || ms < LEAST_MS {
            break;
        }
        if sorts::follows_light(&hash) {
            continue;
        }
        let Some(place) = sorts::register(&hash) else {
            tracing::warn!(hash, "program test (F10): no place left for it, left out");
            continue;
        };
        let name = names.get(&hash).cloned().unwrap_or_else(|| format!("compute {hash}"));
        programs.push(Program { hash, name, place, before: ms, own: sorts::own(place) });
    }
    if programs.is_empty() {
        return Err("no compute program here takes 0.1 ms a frame".into());
    }
    // A sort every program runs already is no trial.
    let trials: Vec<Option<usize>> = std::iter::once(None)
        .chain((0..sorts::SORTS.len()).filter(|&at| programs.iter().any(|p| p.own != at)).map(Some))
        .collect();
    for p in &programs {
        sorts::want_every(p.place);
    }
    tracing::info!(
        programs = programs.iter().map(|p| format!("{} {:.3} ({})", p.hash, p.before, p.name)).collect::<Vec<_>>().join("; "),
        sorts = trials.iter().flatten().map(|&at| sorts::SORTS[at].0).collect::<Vec<_>>().join(" "),
        "program test (F10): starts, with the heaviest compute programs here (ms a frame)"
    );
    let n = trials.len();
    *test() = Some(Test { programs, trials, ready: Vec::new(), now: None, seen: BTreeMap::new() });
    Ok(n)
}

/// By trial, how many programs have it: `None` while some are still being made, unless
/// `waited`; then those count as not made.
pub fn made(waited: bool) -> Option<Vec<usize>> {
    let guard = test();
    let test = guard.as_ref()?;
    test.trials
        .iter()
        .map(|trial| match trial {
            None => Some(test.programs.len()),
            Some(at) => test
                .programs
                .iter()
                .filter(|p| p.own != *at)
                .map(|p| sorts::made_at(p.place, *at, waited))
                .try_fold(0, |n, made| Some(n + usize::from(made?))),
        })
        .collect()
}

/// How far the making is, 0 to 1.
pub fn progress() -> f32 {
    let guard = test();
    guard.as_ref().map_or(0.0, |t| sorts::progress(t.programs.iter().map(|p| p.place)))
}

/// What is still being made, for the log of a test that waited.
pub fn still_making() -> Vec<String> {
    sorts::still_making()
}

/// The turns begin: what is made now is what is tried.
pub fn turns_begin() {
    let mut guard = test();
    let Some(test) = guard.as_mut() else { return };
    test.ready = test
        .trials
        .iter()
        .map(|trial| {
            test.programs
                .iter()
                .map(|p| trial.is_some_and(|at| p.own != at && sorts::made_at(p.place, at, true) == Some(true)))
                .collect()
        })
        .collect();
}

/// Turn `turn` runs trial `trial` from now on; its label for the log and the pictures.
pub fn turn(turn: usize, trial: usize) -> String {
    let mut guard = test();
    let Some(test) = guard.as_mut() else { return String::new() };
    test.now = Some((turn, trial));
    for (p, program) in test.programs.iter().enumerate() {
        let ready = test.ready.get(trial).is_some_and(|r| r[p]);
        sorts::hold_place(program.place, test.trials[trial].filter(|_| ready));
    }
    label(&test.trials, trial)
}

/// What one sort did for one program against "as it was".
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub trial: usize,
    /// Its turns with "as it was" on both sides.
    pub rounds: usize,
    /// "As it was" around them, ms a frame.
    pub before_ms: f64,
    /// How much less the sort took, on average.
    pub gain_ms: f64,
    /// How much "as it was" moved between the two turns around one of the sort's, on average.
    pub drift_ms: f64,
    /// Whether it was faster in every round.
    pub every_round: bool,
}

impl Found {
    /// Clearly faster.
    pub(crate) fn clear(&self) -> bool {
        self.rounds >= MIN_ROUNDS
            && self.every_round
            && self.gain_ms >= MIN_GAIN_MS.max(MIN_SHARE * self.before_ms).max(NOISE_TIMES * self.drift_ms)
    }
}

/// One program's turns in order, by turn: the trial and its ms a frame, `None` where there was
/// no report or the program did not run. Trial 0 is "as it was".
pub(crate) fn judge(turns: &[Option<(usize, f64)>], trials: usize) -> Vec<Found> {
    let mut found: Vec<Found> = (1..trials)
        .map(|trial| Found { trial, rounds: 0, before_ms: 0.0, gain_ms: 0.0, drift_ms: 0.0, every_round: true })
        .collect();
    let at = |i: usize| turns.get(i).copied().flatten().filter(|&(_, ms)| ms > 0.0);
    for i in 1..turns.len() {
        let Some((trial, ms)) = at(i) else { continue };
        let (Some((0, b1)), Some((0, b2))) = (at(i - 1), at(i + 1)) else { continue };
        let Some(f) = trial.checked_sub(1).and_then(|t| found.get_mut(t)) else { continue };
        let before = (b1 + b2) / 2.0;
        f.rounds += 1;
        f.before_ms += before;
        f.gain_ms += before - ms;
        f.drift_ms += (b1 - b2).abs();
        f.every_round &= ms < before;
    }
    for f in &mut found {
        let n = f.rounds.max(1) as f64;
        (f.before_ms, f.gain_ms, f.drift_ms) = (f.before_ms / n, f.gain_ms / n, f.drift_ms / n);
        f.every_round &= f.rounds > 0;
    }
    found
}

/// The test ends; `done`: it ran all its turns, and what won is kept and runs from now on.
pub fn end(done: bool) {
    let Some(test) = test().take() else { return };
    for p in &test.programs {
        sorts::hold_place(p.place, None);
    }
    if !done {
        tracing::info!("program test (F10): stopped before its end, nothing picked");
        return;
    }
    let last = test.seen.keys().next_back().copied().unwrap_or(0);
    let mut picks: Vec<(&Program, Option<usize>, Option<Found>)> = Vec::new();
    for (p, program) in test.programs.iter().enumerate() {
        let turns: Vec<Option<(usize, f64)>> = (0..=last)
            .map(|turn| {
                let (trial, times) = test.seen.get(&turn)?;
                let (sum, n) = times[p];
                // A sort this program did not have ran as it was: no round of that sort.
                let ready = *trial == 0 || test.ready.get(*trial).is_some_and(|r| r[p]);
                (n > 0 && ready).then(|| (*trial, sum / f64::from(n)))
            })
            .collect();
        let found = judge(&turns, test.trials.len());
        for f in &found {
            if f.rounds == 0 {
                continue;
            }
            tracing::info!(
                hash = program.hash,
                name = program.name,
                sort = sorts::SORTS[test.trials[f.trial].unwrap_or(0)].0,
                rounds = f.rounds,
                before_ms = %format!("{:.3}", f.before_ms),
                gain_ms = %format!("{:.3}", f.gain_ms),
                drift_ms = %format!("{:.3}", f.drift_ms),
                every_round = f.every_round,
                clear = f.clear(),
                "program test (F10): a sort against as it was"
            );
        }
        let best = found.into_iter().filter(Found::clear).max_by(|a, b| a.gain_ms.total_cmp(&b.gain_ms));
        let sort = best.as_ref().and_then(|f| test.trials[f.trial]);
        tracing::info!(
            hash = program.hash,
            name = program.name,
            was = sorts::SORTS[program.own].0,
            picked = sort.map_or("none, it stays as it was", |at| sorts::SORTS[at].0),
            before_ms = %format!("{:.3}", best.as_ref().map_or(program.before, |f| f.before_ms)),
            gain_ms = %format!("{:.3}", best.as_ref().map_or(0.0, |f| f.gain_ms)),
            "program test (F10): result"
        );
        picks.push((program, sort, best));
    }
    let Some(path) = path() else { return };
    let mut kept = std::fs::read_to_string(&path).map(|t| parse(&t)).unwrap_or_default();
    if kept.card.as_deref().is_some_and(|c| Some(c) != card().as_deref()) {
        kept.picks.clear();
    }
    let mut changed = false;
    for (program, sort, best) in &picks {
        let Some(at) = *sort else { continue };
        changed = true;
        sorts::set_saved(program.place, at);
        if at == 0 {
            kept.picks.remove(&program.hash);
        } else {
            let note = best.as_ref().map_or(String::new(), |f| {
                format!("{:.3} to {:.3} ms a frame, {}", f.before_ms, f.before_ms - f.gain_ms, program.name)
            });
            kept.picks.insert(program.hash.clone(), (sorts::SORTS[at].0.to_owned(), note));
        }
    }
    if !changed {
        tracing::info!("program test (F10): no sort was clearly faster, nothing changed");
        return;
    }
    kept.card = card();
    match std::fs::write(&path, text_of(&kept)) {
        Ok(()) => tracing::info!(
            file = %path.display(),
            picks = ?kept.picks.iter().map(|(h, (s, _))| format!("{h}={s}")).collect::<Vec<_>>(),
            "program test (F10): picks saved, they run from now on and at every start"
        ),
        Err(e) => tracing::warn!(file = %path.display(), error = %e, "program test (F10): picks not saved"),
    }
}

/// What [`FILE`] holds: the card it was made on, and by program its sort and a note.
#[derive(Debug, Default, PartialEq)]
struct Picks {
    card: Option<String>,
    picks: BTreeMap<String, (String, String)>,
}

/// The lines of [`FILE`] that name a program and a sort there is, but not one of those that
/// follow "Light programs".
fn parse(text: &str) -> Picks {
    let mut picks = Picks::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let (body, note) = line.split_once(';').map_or((line, ""), |(b, n)| (b, n.trim()));
        let Some((key, value)) = body.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { continue };
        if key == "card" {
            picks.card = Some(value.to_owned());
        } else if key.len() == 16
            && key.bytes().all(|b| b.is_ascii_hexdigit())
            && !sorts::follows_light(key)
            && sorts::sort_of(value).is_some_and(|at| at != 0)
        {
            picks.picks.insert(key.to_owned(), (value.to_owned(), note.to_owned()));
        }
    }
    picks
}

fn text_of(picks: &Picks) -> String {
    let mut text = String::from(
        "; Made by the program test (F10 > Vannum in a test run): the fastest translation of each\n\
         ; program on this card. Delete this file, or turn \"Tested programs\" off, to go back.\n",
    );
    if let Some(card) = &picks.card {
        text.push_str(&format!("card = {card}\n"));
    }
    for (hash, (sort, note)) in &picks.picks {
        match note.is_empty() {
            true => text.push_str(&format!("{hash} = {sort}\n")),
            false => text.push_str(&format!("{hash} = {sort} ; {note}\n")),
        }
    }
    text
}

fn path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(FILE))
}

/// The card the picks are for: the one this run has, once the device is made.
fn card() -> Option<String> {
    crate::vendor::selected().then(|| {
        let policy = crate::vendor::policy();
        format!("{:?} {:#06x}", policy.vendor, policy.device_id)
    })
}

/// The saved picks as places in `pipeline::sorts::SORTS`, read once as the title makes its
/// first compute pipeline. None with "All Vannum changes" off, nor of another card.
pub(crate) fn saved() -> Vec<(String, usize)> {
    if std::env::var(crate::vannum::MASTER).is_ok_and(|v| v.trim() == "0") {
        return Vec::new();
    }
    let Some(path) = path() else { return Vec::new() };
    saved_in(&path, card().as_deref())
}

fn saved_in(path: &Path, card: Option<&str>) -> Vec<(String, usize)> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let picks = parse(&text);
    if let (Some(theirs), Some(ours)) = (picks.card.as_deref(), card)
        && theirs != ours
    {
        tracing::info!(file = %path.display(), theirs, ours, "program test picks are for another card, left out");
        return Vec::new();
    }
    let all: Vec<(String, usize)> =
        picks.picks.into_iter().filter_map(|(hash, (sort, _))| Some((hash, sorts::sort_of(&sort)?))).collect();
    tracing::info!(
        file = %path.display(),
        picks = ?all.iter().map(|(h, at)| format!("{h}={}", sorts::SORTS[*at].0)).collect::<Vec<_>>(),
        on = std::env::var(SWITCH).map_or(true, |v| v.trim() != "0"),
        "program test picks read"
    );
    all
}

#[cfg(test)]
mod program_test_tests {
    use super::*;

    #[test]
    fn a_compute_programs_hash_is_found_in_its_name_and_a_draws_is_not() {
        assert_eq!(compute_hash("compute 39f0e9aeb156a61c"), Some("39f0e9aeb156a61c"));
        assert_eq!(compute_hash("IrradianceCache_Shade [compute a53a7977fe762268]"), Some("a53a7977fe762268"));
        assert_eq!(compute_hash("Gather [compute 6697dff15287e544] (compute queue)"), None);
        assert_eq!(compute_hash("draws: VS_TileGridDefaultPass [vertex e732a8b4bea4c0dd] + pixel 456f02b52910aabc"), None);
        assert_eq!(compute_hash("compute 39f0e9aeb156a61"), None);
        assert_eq!(compute_hash("compute zzzzzzzzzzzzzzzz"), None);
        assert_eq!(compute_hash("between lists"), None);
    }

    #[test]
    fn a_sort_wins_only_when_faster_every_round_and_above_the_drift() {
        let t = |trial, ms| Some((trial, ms));
        // As it was 2.3 to 2.4, the sort 1.8 every round: a clear win.
        let turns = [t(0, 9.0), t(0, 2.3), t(1, 1.8), t(0, 2.4), t(2, 2.35), t(0, 2.3), t(1, 1.9), t(0, 2.35), t(2, 2.2), t(0, 2.4)];
        let found = judge(&turns, 3);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].rounds, 2);
        assert!(found[0].clear(), "{:?}", found[0]);
        assert!((found[0].gain_ms - 0.4875).abs() < 0.001, "{:?}", found[0]);
        // Sort 2: faster once, slower once.
        assert!(!found[1].every_round && !found[1].clear(), "{:?}", found[1]);
        // The first turn, with the frames from before the key, is no round's.
        assert!(found[0].before_ms < 2.5);
        // Faster each time but by less than the drift of "as it was".
        let drifting = [t(0, 2.0), t(0, 2.0), t(1, 1.9), t(0, 2.2), t(1, 1.9), t(0, 2.0)];
        assert!(!judge(&drifting, 2)[0].clear());
        // One round is not enough, and a missing report makes no round.
        let once = [t(0, 2.0), t(0, 2.0), t(1, 1.0), t(0, 2.0), t(1, 1.0), None];
        assert_eq!(judge(&once, 2)[0].rounds, 1);
        assert!(!judge(&once, 2)[0].clear());
        assert!(!judge(&[], 2)[0].clear());
    }

    #[test]
    fn picks_come_back_as_written_and_the_light_ones_are_left_out() {
        let text = "\u{feff}; note\ncard = Amd 0x73ef\n39f0e9aeb156a61c = remat ; 2.34 to 1.80\n5cf00dc39042edaf=nofixed\n\
                    a53a7977fe762268 = remat\n6697dff15287e544 = vodka\nf8425d3c03df62a0 = fast\nxyz = remat\n";
        let picks = parse(text);
        assert_eq!(picks.card.as_deref(), Some("Amd 0x73ef"));
        assert_eq!(picks.picks.keys().collect::<Vec<_>>(), ["39f0e9aeb156a61c", "5cf00dc39042edaf"]);
        assert_eq!(picks.picks["39f0e9aeb156a61c"], ("remat".to_owned(), "2.34 to 1.80".to_owned()));
        assert_eq!(parse(&text_of(&picks)), picks);
        let dir = std::env::temp_dir().join(format!("vannum-programs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        assert!(saved_in(&file, None).is_empty());
        std::fs::write(&file, text_of(&picks)).unwrap();
        let remat = sorts::sort_of("remat").unwrap();
        assert_eq!(saved_in(&file, Some("Amd 0x73ef"))[0], ("39f0e9aeb156a61c".to_owned(), remat));
        assert_eq!(saved_in(&file, None).len(), 2);
        assert!(saved_in(&file, Some("Nvidia 0x2684")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
