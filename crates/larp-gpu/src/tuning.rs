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
//! "Tested programs" on the Vannum page (`LARP_TUNED_PROGRAMS`) turns that off. The light
//! programs are left to "Light programs" and the light test. Every sort is the same program
//! with its values made in other places (`larp_shader::emit::recipe`), not the light one's
//! profile (`pipeline::sorts::PROGRAM_SORTS`), and none that builds the program's usual code:
//! the picture stays as it is, and the test takes a picture of each turn as the light test
//! does, to show it. Before anything is kept, the winners run together against "as it was"
//! for [`CONFIRM_ROUNDS`] more rounds, and are kept only if that is still clearly faster.
//!
//! Not yet: draws (the heaviest after 39f0e9aeb156a61c is a pixel program's, in many title
//! pipelines, each with its own state), and sorts beyond the profiles (waves of 32 lanes).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::pipeline::sorts;

/// The test's picks, `program = sort` a line.
pub const FILE: &str = "vannum-programs.ini";
/// "Tested programs": `0` leaves the picks of [`FILE`] out.
pub const SWITCH: &str = "LARP_TUNED_PROGRAMS";

/// So many of the heaviest are tried.
const CANDIDATES: usize = 8;
/// Lighter ones cannot win enough to matter.
const LEAST_MS: f64 = 0.1;
/// Rounds of the winners together against "as it was", at the end.
const CONFIRM_ROUNDS: usize = 3;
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

/// The compute programs' card time, ms a frame by hash, of the last report (the test waits
/// for one with the menu closed), and the names their time goes under.
struct Last {
    report: Option<HashMap<String, f64>>,
    names: BTreeMap<String, String>,
}

static LAST: Mutex<Last> = Mutex::new(Last { report: None, names: BTreeMap::new() });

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

/// What one turn's reports said.
struct Seen {
    trial: usize,
    /// Each program's ms a frame: sum, reports it ran in.
    times: Vec<(f64, u32)>,
    /// The graphics queue's whole time a frame: sum, reports.
    graphics: (f64, u32),
    /// Something was being built in it: its times are not like the others' and stay out.
    building: bool,
}

impl Seen {
    fn graphics(&self) -> Option<f64> {
        (self.graphics.1 > 0).then(|| self.graphics.0 / f64::from(self.graphics.1))
    }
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
    seen: BTreeMap<usize, Seen>,
    /// Once the sorts' turns are over: by program, the sort that won and how, and the turn
    /// where the winners' turns together begin.
    winners: Option<(Vec<Option<(usize, Found)>>, usize)>,
    /// Why nothing was picked, in plain words, where it was not the sorts' times.
    verdict: Option<String>,
    /// The builds not begun by the cap were dropped.
    capped: bool,
}

/// Something was built since the last report: a sort of ours ([`building`]), or the title's
/// pipelines (sampled each frame while a test runs, [`frame`]).
static BUSY: AtomicBool = AtomicBool::new(false);
/// Whether builds ran in the last report, for the a/b test's line (`crate::abtest`).
static LAST_BUILDING: AtomicBool = AtomicBool::new(false);
/// The title's pipelines made so far, at the last report: a compile between two frames is
/// seen by the count going up, though no frame saw it running.
static LAST_MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A sort of a program begins to be made (`pipeline::sorts`).
pub(crate) fn building() {
    BUSY.store(true, Relaxed);
}

/// At each frame presented, in a measuring run: while a test runs, whether anything is built.
#[inline]
pub(crate) fn frame() {
    if crate::abtest::trying() && !BUSY.load(Relaxed) && building_now() {
        BUSY.store(true, Relaxed);
    }
}

/// Whether the processor builds programs now: a sort of ours, being made or asked for, or the
/// title's pipelines, being made or queued.
fn building_now() -> bool {
    let [_, _, making, queued] = crate::pipeline::host_counts();
    sorts::in_flight() > 0 || making > 0 || queued > 0
}

/// Whether builds ran in the last report.
pub(crate) fn last_report_building() -> bool {
    LAST_BUILDING.load(Relaxed)
}

static TEST: Mutex<Option<Test>> = Mutex::new(None);

fn test() -> std::sync::MutexGuard<'static, Option<Test>> {
    TEST.lock().unwrap_or_else(|e| e.into_inner())
}

/// The graphics queue's compute programs' ms a frame by hash, of the work of a report by
/// queue, name and ms a frame. The compute queue's are left out (`LARP_ASYNC_COMPUTE`): their
/// time is beside the graphics queue's, so another sort of them shows in neither.
fn graphics_programs<'a>(work: impl Iterator<Item = (usize, &'a str, f64)>) -> Vec<(&'a str, &'a str, f64)> {
    work.filter(|&(queue, _, _)| queue == crate::queues::GRAPHICS)
        .filter_map(|(_, name, ms)| Some((compute_hash(name)?, name, ms)))
        .collect()
}

/// With each report of the card's times (`crate::cardzones::report`), before the a/b test's
/// line: the compute programs' work by queue, name and ms a frame, and the graphics queue's
/// whole time a frame. Keeps the programs', and in a program test gives the turn running its
/// programs' times.
pub(crate) fn report<'a>(work: impl Iterator<Item = (usize, &'a str, f64)>, graphics_ms: f64) {
    let mut by_hash: HashMap<String, f64> = HashMap::new();
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        for (hash, name, ms) in graphics_programs(work) {
            *by_hash.entry(hash.to_owned()).or_default() += ms;
            if !last.names.contains_key(hash) {
                last.names.insert(hash.to_owned(), name.to_owned());
            }
        }
        last.report = Some(by_hash.clone());
    }
    let made = crate::pipeline::host_counts()[0];
    let compiled = LAST_MADE.swap(made, Relaxed) != made;
    let building = BUSY.swap(false, Relaxed) | building_now() | compiled;
    LAST_BUILDING.store(building, Relaxed);
    let mut guard = test();
    let Some(test) = guard.as_mut() else { return };
    let Some((turn, trial)) = test.now else { return };
    let entry = test.seen.entry(turn).or_insert_with(|| Seen {
        trial,
        times: vec![(0.0, 0); test.programs.len()],
        graphics: (0.0, 0),
        building: false,
    });
    entry.building |= building;
    let mut text = Vec::new();
    for (p, program) in test.programs.iter().enumerate() {
        let ms = by_hash.get(&program.hash).copied().unwrap_or(0.0);
        // A report it did not run in says nothing of it.
        if ms > 0.0 {
            entry.times[p].0 += ms;
            entry.times[p].1 += 1;
        }
        text.push(format!("{}={ms:.3}", program.hash));
    }
    if graphics_ms > 0.0 {
        entry.graphics.0 += graphics_ms;
        entry.graphics.1 += 1;
    }
    tracing::info!(
        turn,
        setting = label(&test.trials, trial),
        programs = text.join(" "),
        graphics_queue_ms = %format!("{graphics_ms:.3}"),
        building,
        "program test (F10): this report's programs, ms a frame"
    );
}

fn label(trials: &[Option<usize>], trial: usize) -> String {
    match trials.get(trial) {
        None => "programs=picks".to_owned(),
        Some(None) => "as it was".to_owned(),
        Some(Some(at)) => format!("programs={}", sorts::SORTS[*at].0),
    }
}

/// Begins the test: the heaviest compute programs of the last report get a place and every
/// sort made. How many trials there are (the first "as it was"); `Err`: why there is no test.
pub fn begin() -> Result<usize, String> {
    if !crate::abtest::on() {
        return Err("Not a measuring run.".into());
    }
    let (heaviest, names) = {
        let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let Some(report) = &last.report else {
            return Err("No card times yet. Wait a few seconds in the world.".into());
        };
        let mut all: Vec<(String, f64)> = report.iter().map(|(h, ms)| (h.clone(), *ms)).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        (all, last.names.clone())
    };
    let (mut heavy, mut light, mut full) = (0, 0, 0);
    let mut programs = Vec::new();
    for (hash, ms) in heaviest {
        if programs.len() == CANDIDATES || ms < LEAST_MS {
            break;
        }
        heavy += 1;
        if sorts::light_program(&hash) {
            light += 1;
            continue;
        }
        let Some(place) = sorts::register(&hash) else {
            tracing::warn!(hash, "program test (F10): every place for programs is taken, left out");
            full += 1;
            continue;
        };
        let name = names.get(&hash).cloned().unwrap_or_else(|| format!("compute {hash}"));
        programs.push(Program { hash, name, place, before: ms, own: sorts::own(place) });
    }
    if programs.is_empty() {
        return Err(match () {
            _ if heavy == 0 => format!("No compute program here takes {LEAST_MS} ms a frame."),
            _ if full > 0 => "Every place for programs is taken. Restart the game first.".into(),
            _ => format!("The {light} heaviest here are the light programs: Light programs covers them."),
        });
    }
    // A sort every program runs already is no trial.
    let trials: Vec<Option<usize>> = std::iter::once(None)
        .chain(
            sorts::PROGRAM_SORTS
                .iter()
                .filter_map(|name| sorts::sort_of(name))
                .filter(|&at| programs.iter().any(|p| p.own != at))
                .map(Some),
        )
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
    *test() = Some(Test {
        programs,
        trials,
        ready: Vec::new(),
        now: None,
        seen: BTreeMap::new(),
        winners: None,
        verdict: None,
        capped: false,
    });
    Ok(n)
}

/// A program that has not run for so long after it got its place is left out: it is not in
/// this place any more, and nothing of it would be made.
const UNUSED_AT_MOST: std::time::Duration = std::time::Duration::from_secs(15);

/// By trial, how many programs have it, once everything is made: `None` while something is
/// still being made, of this test or another (the turns run with the processor as it plays).
/// `since`: how long the test has been building. `capped`: it has waited long enough, what
/// has not begun to be made is not made, and what is being made is waited for.
pub fn made(since: std::time::Duration, capped: bool) -> Option<Vec<usize>> {
    let mut guard = test();
    let test = guard.as_mut()?;
    if since > UNUSED_AT_MOST && test.programs.iter().any(|p| !sorts::used(p.place)) {
        test.programs.retain(|p| {
            let used = sorts::used(p.place);
            if !used {
                tracing::info!(hash = p.hash, name = p.name, "program test (F10): not run since the test began, left out");
                sorts::unwant(p.place);
            }
            used
        });
    }
    if capped && !test.capped {
        test.capped = true;
        for p in &test.programs {
            let dropped = sorts::unwant_unbegun(p.place);
            if !dropped.is_empty() {
                let sorts = dropped.iter().map(|&at| sorts::SORTS[at].0).collect::<Vec<_>>().join(" ");
                tracing::info!(hash = p.hash, name = p.name, sorts, "program test (F10): not begun in time, not tried");
            }
        }
    }
    if sorts::in_flight() > 0 {
        return None;
    }
    test.trials
        .iter()
        .map(|trial| match trial {
            None => Some(test.programs.len()),
            Some(at) => test
                .programs
                .iter()
                .filter(|p| p.own != *at)
                .map(|p| sorts::made_at(p.place, *at, test.capped))
                .try_fold(0, |n, made| Some(n + usize::from(made?))),
        })
        .collect()
}

/// Turns with builds running left out of a test's judging: above this share, nothing is
/// decided.
const MOST_LEFT_OUT: f64 = 1.0 / 3.0;

/// How far the making is, 0 to 1.
pub fn progress() -> f32 {
    let guard = test();
    guard.as_ref().map_or(0.0, |t| sorts::progress(t.programs.iter().map(|p| p.place)))
}

/// What is still being made, for the log of a test that waited too long.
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
        let held = match test.trials.get(trial) {
            // The winners' turn ([`confirm`]).
            None => test.winners.as_ref().and_then(|(w, _)| w[p].as_ref()).map(|(at, _)| *at),
            Some(sort) => sort.filter(|_| test.ready.get(trial).is_some_and(|r| r[p])),
        };
        sorts::hold_place(program.place, held);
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
        self.clear_of(self.before_ms)
    }

    /// Not measured enough, or longer by more than the noise rule allows: what a whole queue's
    /// time must not be with the picks.
    pub(crate) fn costlier(&self) -> bool {
        self.rounds < MIN_ROUNDS || -self.gain_ms > MIN_GAIN_MS.max(NOISE_TIMES * self.drift_ms)
    }

    /// Clearly faster, the share taken of `of` ms.
    pub(crate) fn clear_of(&self, of: f64) -> bool {
        self.rounds >= MIN_ROUNDS
            && self.every_round
            && self.gain_ms >= MIN_GAIN_MS.max(MIN_SHARE * of).max(NOISE_TIMES * self.drift_ms)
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

/// The sorts' turns are over, from turn `next` on: each program's winner, if one is clearly
/// faster, and the turns that run the winners together against "as it was" (the winners'
/// trial is one past the last). None: nothing won, the test can end.
pub fn confirm(next: usize) -> Vec<usize> {
    let mut guard = test();
    let Some(test) = guard.as_mut() else { return Vec::new() };
    let last = test.seen.keys().next_back().copied().unwrap_or(0);
    // Turn 0 is in no round (turn 1 is "as it was" too), and its report also holds the frames
    // before the turns, while the last build ended: it counts neither way.
    let judged = test.seen.iter().filter(|(turn, _)| **turn > 0);
    let (left_out, of) = judged.fold((0, 0), |(n, of), (_, s)| (n + usize::from(s.building), of + 1));
    if left_out > 0 {
        tracing::info!(left_out, of, "program test (F10): turns with programs being built left out");
    }
    if left_out as f64 > MOST_LEFT_OUT * of as f64 {
        tracing::info!("program test (F10): programs were being built in too many turns, nothing decided");
        test.verdict = Some("Programs were being built during too many turns. Nothing changed.".into());
        test.winners = Some((test.programs.iter().map(|_| None).collect(), next));
        return Vec::new();
    }
    let mut winners = Vec::new();
    for (p, program) in test.programs.iter().enumerate() {
        let turns: Vec<Option<(usize, f64)>> = (0..=last)
            .map(|turn| {
                let seen = test.seen.get(&turn)?;
                let (sum, n) = seen.times[p];
                // A sort this program did not have ran as it was: no round of that sort.
                let ready = seen.trial == 0 || test.ready.get(seen.trial).is_some_and(|r| r[p]);
                (n > 0 && ready && !seen.building).then(|| (seen.trial, sum / f64::from(n)))
            })
            .collect();
        let found = judge(&turns, test.trials.len());
        for f in found.iter().filter(|f| f.rounds > 0) {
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
        let won = best.and_then(|f| Some((test.trials[f.trial]?, f)));
        tracing::info!(
            hash = program.hash,
            name = program.name,
            was = sorts::SORTS[program.own].0,
            picked = won.as_ref().map_or("none, it stays as it was", |(at, _)| sorts::SORTS[*at].0),
            before_ms = %format!("{:.3}", won.as_ref().map_or(program.before, |(_, f)| f.before_ms)),
            gain_ms = %format!("{:.3}", won.as_ref().map_or(0.0, |(_, f)| f.gain_ms)),
            "program test (F10): result"
        );
        winners.push(won);
    }
    if winners.iter().all(Option::is_none) {
        tracing::info!("program test (F10): no sort was clearly faster, nothing changed");
        test.verdict = Some("Nothing was clearly faster here. Nothing changed.".into());
        test.winners = Some((winners, next));
        return Vec::new();
    }
    test.winners = Some((winners, next));
    let picks = test.trials.len();
    (0..CONFIRM_ROUNDS).flat_map(|_| [picks, 0]).collect()
}

/// The test ends; `done`: it ran all its turns, and the winners are kept if together they
/// were still clearly faster than as it was. What came of it in plain words, for the screen.
pub fn end(done: bool) -> Option<String> {
    let Some(test) = test().take() else { return None };
    for p in &test.programs {
        sorts::hold_place(p.place, None);
        // What is not made yet does not go on into later play or a later test.
        sorts::unwant(p.place);
    }
    if !done {
        tracing::info!("program test (F10): stopped before its end, nothing picked");
        return None;
    }
    let Some((winners, from)) = &test.winners else { return None };
    if winners.iter().all(Option::is_none) {
        return test.verdict.clone();
    }
    // The winners together: all the programs' time, those that ran in every turn of it.
    let last = test.seen.keys().next_back().copied().unwrap_or(0);
    let range = from.saturating_sub(1)..=last;
    let ran = |p: usize| range.clone().all(|turn| test.seen.get(&turn).is_some_and(|seen| seen.times[p].1 > 0));
    let counted: Vec<usize> = (0..test.programs.len()).filter(|&p| ran(p)).collect();
    let picks = test.trials.len();
    // By turn of it, "as it was" as trial 0 and the winners as 1, with `ms` of what was seen.
    let series = |ms: &dyn Fn(&Seen) -> Option<f64>| -> Vec<Option<(usize, f64)>> {
        (0..=last)
            .map(|turn| {
                let seen = test.seen.get(&turn).filter(|s| range.contains(&turn) && !s.building)?;
                match seen.trial {
                    0 => Some((0, ms(seen)?)),
                    t if t == picks => Some((1, ms(seen)?)),
                    _ => None,
                }
            })
            .collect()
    };
    let together = series(&|seen| Some(counted.iter().map(|&p| seen.times[p].0 / f64::from(seen.times[p].1)).sum()));
    let all_counted = winners.iter().enumerate().all(|(p, w)| w.is_none() || counted.contains(&p));
    let of: f64 = winners.iter().flatten().map(|(_, f)| f.before_ms).sum();
    let found = judge(&together, 2).remove(0);
    // The graphics queue's whole time: what the picks save must not have gone onto other work.
    let queue = judge(&series(&Seen::graphics), 2).remove(0);
    let queue_ok = !queue.costlier();
    let clear = all_counted && found.clear_of(of) && queue_ok;
    let left_out = range.clone().filter(|turn| test.seen.get(turn).is_some_and(|s| s.building)).count();
    tracing::info!(
        left_out,
        programs = counted.len(),
        all_winners_counted = all_counted,
        rounds = found.rounds,
        before_ms = %format!("{:.3}", found.before_ms),
        gain_ms = %format!("{:.3}", found.gain_ms),
        drift_ms = %format!("{:.3}", found.drift_ms),
        winners_ms = %format!("{of:.3}"),
        every_round = found.every_round,
        graphics_queue_rounds = queue.rounds,
        graphics_queue_gain_ms = %format!("{:.3}", queue.gain_ms),
        graphics_queue_drift_ms = %format!("{:.3}", queue.drift_ms),
        clear,
        "program test (F10): the picks together against as it was"
    );
    if found.rounds < MIN_ROUNDS || queue.rounds < MIN_ROUNDS {
        tracing::info!(left_out, "program test (F10): too few turns of the picks together to judge, nothing saved");
        return Some(match left_out {
            0 => "The programs did not run in enough turns to check. Nothing saved.".into(),
            _ => "Programs were being built while the picks were checked. Nothing saved.".into(),
        });
    }
    if !queue_ok {
        tracing::info!("program test (F10): the graphics queue took longer with the picks, nothing saved");
        return Some("The faster programs made other work slower. Nothing saved.".into());
    }
    if !clear {
        tracing::info!("program test (F10): the picks together were not clearly faster, nothing saved");
        return Some("Together they were not clearly faster. Nothing saved.".into());
    }
    let Some(path) = path() else { return None };
    let ours = card();
    let mut kept = std::fs::read_to_string(&path).map(|t| parse(&t)).unwrap_or_default();
    if kept.card.is_none() || kept.card != ours {
        kept.picks.clear();
    }
    for (program, won) in test.programs.iter().zip(winners) {
        let Some((at, f)) = won else { continue };
        sorts::set_saved(program.place, *at);
        if *at == 0 {
            kept.picks.remove(&program.hash);
        } else {
            let note = format!("{:.3} to {:.3} ms a frame, {}", f.before_ms, f.before_ms - f.gain_ms, program.name);
            kept.picks.insert(program.hash.clone(), (sorts::SORTS[*at].0.to_owned(), note));
        }
    }
    kept.card = ours;
    let picks = kept.picks.iter().map(|(h, (s, _))| format!("{h}={s}")).collect::<Vec<_>>();
    let faster = winners.iter().flatten().count();
    match write(&path, &text_of(&kept)) {
        Ok(()) if sorts::saved_on() => {
            tracing::info!(file = %path.display(), ?picks, "program test (F10): picks saved, they run from now on and at every start");
            Some(format!("Saved what is faster on this card for {faster} of the heaviest programs."))
        }
        Ok(()) => {
            tracing::info!(file = %path.display(), ?picks, "program test (F10): picks saved; Tested programs is off, so they run once it is on");
            Some(format!("Saved what is faster for {faster} programs. Turn Tested programs on to use it."))
        }
        Err(e) => {
            tracing::warn!(file = %path.display(), error = %e, "program test (F10): picks not saved");
            Some(format!("The picks could not be saved ({e})."))
        }
    }
}

/// Written whole or not at all: beside it first, then in its place.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("ini.new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path)
}

/// [`FILE`] gone ("Back to what Vannum recommends"): from the next start the programs are
/// built as usual.
pub(crate) fn forget() -> std::io::Result<()> {
    let Some(path) = path() else { return Ok(()) };
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// What [`FILE`] holds: the card it was made on, and by program its sort and a note.
#[derive(Debug, Default, PartialEq)]
struct Picks {
    card: Option<String>,
    picks: BTreeMap<String, (String, String)>,
}

/// The lines of [`FILE`] that name a program and a sort the program test tries, but not one
/// of the light programs.
fn parse(text: &str) -> Picks {
    let mut picks = Picks::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let (body, note) = line.split_once(';').map_or((line, ""), |(b, n)| (b, n.trim()));
        let Some((key, value)) = body.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { continue };
        if key == "card" {
            picks.card = Some(value.to_owned());
        } else if key.len() == 16
            && key.bytes().all(|b| b.is_ascii_hexdigit())
            && !sorts::light_program(key)
            && value != sorts::PROGRAM_SORTS[0]
            && sorts::PROGRAM_SORTS.iter().any(|s| s.eq_ignore_ascii_case(value))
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
/// first compute pipeline. None with "All Vannum changes" off, nor of another card or of a
/// card not known.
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
    if picks.card.is_none() || picks.card.as_deref() != card {
        tracing::info!(
            file = %path.display(),
            theirs = picks.card.as_deref(),
            ours = card,
            "program test picks are for another card, or the card is not known yet, left out"
        );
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
        // What reaches the report: the compute queue's are left out.
        let work = [
            (0, "compute 39f0e9aeb156a61c", 2.3),
            (1, "Gather [compute 6697dff15287e544]", 0.6),
            (0, "draws: vertex e732a8b4bea4c0dd + pixel 456f02b52910aabc", 1.9),
        ];
        let kept = graphics_programs(work.into_iter());
        assert_eq!(kept, [("39f0e9aeb156a61c", "compute 39f0e9aeb156a61c", 2.3)]);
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
        // A whole queue: as long or shorter is fine, longer by more than the drift is not.
        let queue = |picks: f64| judge(&[t(0, 20.0), t(0, 20.0), t(1, picks), t(0, 20.1), t(1, picks), t(0, 20.0)], 2).remove(0);
        assert!(!queue(19.5).costlier() && !queue(20.1).costlier());
        assert!(queue(20.6).costlier());
        assert!(judge(&[t(0, 20.0)], 2)[0].costlier(), "not measured");
    }

    #[test]
    fn picks_come_back_as_written_and_the_light_ones_are_left_out() {
        let text = "\u{feff}; note\ncard = Amd 0x73ef\n6d7fe7745ab9c6d8 = remat ; 2.34 to 1.80\n5cf00dc39042edaf=nofixed\n\
                    a53a7977fe762268 = remat\n39f0e9aeb156a61c = remat\n6697dff15287e544 = vodka\n\
                    f8425d3c03df62a0 = fast\n5a51983c7d66607c = light\nxyz = remat\n";
        let picks = parse(text);
        assert_eq!(picks.card.as_deref(), Some("Amd 0x73ef"));
        assert_eq!(picks.picks.keys().collect::<Vec<_>>(), ["5cf00dc39042edaf", "6d7fe7745ab9c6d8"]);
        assert_eq!(picks.picks["6d7fe7745ab9c6d8"], ("remat".to_owned(), "2.34 to 1.80".to_owned()));
        assert_eq!(parse(&text_of(&picks)), picks);
        let dir = std::env::temp_dir().join(format!("vannum-programs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        assert!(saved_in(&file, None).is_empty());
        std::fs::write(&file, text_of(&picks)).unwrap();
        let remat = sorts::sort_of("remat").unwrap();
        let nofixed = sorts::sort_of("nofixed").unwrap();
        assert_eq!(saved_in(&file, Some("Amd 0x73ef")), [("5cf00dc39042edaf".to_owned(), nofixed), ("6d7fe7745ab9c6d8".to_owned(), remat)]);
        assert!(saved_in(&file, None).is_empty());
        assert!(saved_in(&file, Some("Nvidia 0x2684")).is_empty());
        std::fs::write(&file, "5cf00dc39042edaf = remat\n").unwrap();
        assert!(saved_in(&file, Some("Amd 0x73ef")).is_empty(), "no card line");
        write(&file, &text_of(&picks)).unwrap();
        assert_eq!(saved_in(&file, Some("Amd 0x73ef")).len(), 2);
        assert!(!file.with_extension("ini.new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
