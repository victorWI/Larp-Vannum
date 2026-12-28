//! Larp-Vannum: heavy compute programs in more than one translation, switched while the title
//! runs ("Light programs" on the F10 page "Vannum", `LARP_LIGHT_PROGRAMS`).
//!
//! On an RX 6650 XT five programs of bounced light took 3 ms a frame in one street and 18 to
//! 27 ms in others with many lamps. VODKA's clean-up passes make handles, loads and what loops
//! share once and early, and keep them alive over the programs' long light loops. With the
//! profile that makes everything where it is used ("aggressive") the five took 1.1 ms in place
//! of 18 on the same spot, three times out of three, and the frame 29 ms in place of 44.
//! LarpCity's few passes took 21 ms, waves of 32 lanes 19: it is what stays in registers. That
//! the card ran out of them and put them in memory fits the jump, and is not proven.
//!
//! The pipelines of a sort are made on threads of their own as the title makes the usual ones,
//! or when it is first picked, and the usual ones run until then. A dispatch asks once which one it runs with and is bound by that
//! one's own layout, so a switch between two dispatches is like the title binding another
//! pipeline.
//!
//! 0.5.17: the program test (`crate::tuning`) does the same for any compute program it finds
//! heavy, in a place of its own ([`TUNED`]), and what it found is made at the next start as
//! the light pick is. Every compute pipeline of a measuring run, and of programs with a saved
//! pick, asks a [`Cell`] of its program at each dispatch: the test gives a program its place
//! after the title has made its pipelines.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use larp_shader::emit::recipe::{Recipe, translate_as};

use super::host::HostPipeline;
use super::{Shader, Translated, native_half};

const fn profile(name: &'static str) -> Recipe {
    Recipe { passes: None, profile: Some(name), plain: false, unpromoted: false, wave32: false }
}

/// What the variable, the menu and the log call each, and how it is translated. The first is
/// the run's own. "balanced" keeps more of what loops share, but little enough for the
/// registers: for where the light one shows dark spots, if it is the light one that does.
pub(crate) const SORTS: [(&str, Recipe); 6] = [
    ("vodka", Recipe { passes: None, profile: None, plain: false, unpromoted: false, wave32: false }),
    ("light", profile("aggressive")),
    ("balanced", profile("balanced")),
    // 0.5.9, for the test alone: two more ways, since 39f0e9aeb156a61c (1.9 ms a frame in every
    // street) was not made in either of the two above after minutes.
    ("nohoist", profile("nohoist")),
    ("remat", profile("rematonly")),
    // 0.5.17, for the program test: the same clean-ups mixed in one more way. Each profile
    // only moves where values are made and how often (what is shared, hoisted or made again);
    // none of them changes a number. The wide loads and waves of 32 are left out.
    ("nofixed", profile("nofixed")),
];
/// The sorts the light switch and the light test know: the first five.
pub(crate) const LIGHT_SORTS: usize = 5;
/// The sorts the program test tries. Not the light one's profile ("aggressive"): where the
/// light one was tried, "in between" is there for dark spots that may be its own, and the
/// tester takes no change to the picture.
pub(crate) const PROGRAM_SORTS: [&str; 5] = ["vodka", "balanced", "nohoist", "remat", "nofixed"];

/// The first [`PROVEN`] follow the player's pick: `IrradianceCache_Shade`, the four that go up
/// and down with it, and `IrradianceCache_ShadeSecondary`, the same code at other offsets. The
/// last is for the light test alone: 1.9 ms a frame wherever the player is. (0.5.8's test had
/// nine more of the heaviest: none of them was faster in any of the sorts.)
const PROGRAMS: [&str; 7] = [
    "a53a7977fe762268", "2fe078146e7045ff", "5a51983c7d66607b", "b80cd30e37e3fa05", "ba8d7e9186d13c60",
    "be14e72d86362031",
    "39f0e9aeb156a61c",
];
const PROVEN: usize = 6;
/// Places after [`PROGRAMS`] for the programs the program test tries or picked a sort for.
const TUNED: usize = 64;
pub(crate) const PLACES: usize = PROGRAMS.len() + TUNED;
static TUNED_HASH: [OnceLock<String>; TUNED] = [const { OnceLock::new() }; TUNED];

/// The program at `place`, while it has one.
pub(crate) fn hash_of(place: usize) -> Option<&'static str> {
    match place.checked_sub(PROGRAMS.len()) {
        None => Some(PROGRAMS[place]),
        Some(tuned) => TUNED_HASH.get(tuned)?.get().map(String::as_str),
    }
}

/// Whether the program is one of the light programs, which follow the player's "Light
/// programs" pick or the light test: the program test leaves those to them.
pub(crate) fn light_program(hash: &str) -> bool {
    PROGRAMS.contains(&hash)
}

/// What the pipelines of one compute program ask at each dispatch: 1 more than its place,
/// 0 while it has none.
pub(crate) struct Cell(AtomicU8);
const _: () = assert!(PLACES < u8::MAX as usize);

impl Cell {
    #[inline(always)]
    pub(super) fn place(&self) -> Option<u8> {
        self.0.load(Relaxed).checked_sub(1)
    }
}

/// The cells by program, filled at the first compute pipeline (with the saved picks).
static CELLS: Mutex<Option<HashMap<String, &'static Cell>>> = Mutex::new(None);

fn cells() -> std::sync::MutexGuard<'static, Option<HashMap<String, &'static Cell>>> {
    CELLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The cell of a pipeline's program, asked once as the title makes it; `None` for one that
/// cannot come to have a place in this run.
pub(super) fn place(shaders: &[Arc<Shader>]) -> Option<&'static Cell> {
    let [shader] = shaders else { return None };
    if shader.stage != "compute" {
        return None;
    }
    let mut cells = cells();
    let cells = cells.get_or_insert_with(first_cells);
    if let Some(cell) = cells.get(&shader.hash) {
        return Some(cell);
    }
    let fixed = PROGRAMS.iter().position(|p| *p == shader.hash);
    // Others only where the program test can come to them.
    if fixed.is_none() && !crate::abtest::on() {
        return None;
    }
    let cell: &'static Cell = Box::leak(Box::new(Cell(AtomicU8::new(fixed.map_or(0, |at| at as u8 + 1)))));
    cells.insert(shader.hash.clone(), cell);
    Some(cell)
}

/// The cells there are before the title makes a pipeline: those of the saved picks.
fn first_cells() -> HashMap<String, &'static Cell> {
    let mut cells = HashMap::new();
    for (hash, sort) in crate::tuning::saved() {
        match assign(&mut cells, &hash) {
            Some(place) => SAVED[place].store(sort, Relaxed),
            None => tracing::warn!(hash, sort = SORTS[sort].0, "program test pick left out: every place is taken"),
        }
    }
    cells
}

/// Gives the program a place, the one it has if it has one. `None`: the places are full.
fn assign(cells: &mut HashMap<String, &'static Cell>, hash: &str) -> Option<usize> {
    assign_in(cells, hash, &TUNED_HASH)
}

/// [`assign`] with the tuned places' programs in `tuned` (a test's own table).
fn assign_in(cells: &mut HashMap<String, &'static Cell>, hash: &str, tuned: &[OnceLock<String>]) -> Option<usize> {
    let cell = *cells.entry(hash.to_owned()).or_insert_with(|| Box::leak(Box::new(Cell(AtomicU8::new(0)))));
    if let Some(place) = cell.place() {
        return Some(usize::from(place));
    }
    let place = match PROGRAMS.iter().position(|p| *p == hash) {
        Some(fixed) => fixed,
        None => {
            let free = tuned.iter().position(|h| h.get().is_none())?;
            let _ = tuned[free].set(hash.to_owned());
            PROGRAMS.len() + free
        }
    };
    cell.0.store(place as u8 + 1, Relaxed);
    Some(place)
}

/// The program test's: `hash` gets a place, and its pipelines go by it from their next
/// dispatch on. `None`: every place is taken.
pub(crate) fn register(hash: &str) -> Option<usize> {
    let mut cells = cells();
    assign(cells.get_or_insert_with(first_cells), hash)
}

/// A pipeline once it is made; `None` in it: it could not be, or it is the usual one's code.
/// Boxed: there are [`PLACES`] times [`SORTS`] of them.
struct Slot(OnceLock<Option<Box<HostPipeline>>>);
// SAFETY: D3D12 objects are free-threaded, as `make::Pending`'s are; the rest is plain data.
unsafe impl Send for Slot {}
// SAFETY: as above.
unsafe impl Sync for Slot {}

static MADE: [[Slot; SORTS.len()]; PLACES] = [const { [const { Slot(OnceLock::new()) }; SORTS.len()] }; PLACES];
/// The program test's pick by place, a place in [`SORTS`]; 0: none.
static SAVED: [AtomicUsize; PLACES] = [const { AtomicUsize::new(0) }; PLACES];
/// Whether the saved picks run ("Tested programs", `LARP_TUNED_PROGRAMS`); 2: not asked yet.
static USE_SAVED: AtomicU8 = AtomicU8::new(2);
/// Which of [`SORTS`] runs; `usize::MAX`: not asked of the variable yet.
static CHOSEN: AtomicUsize = AtomicUsize::new(usize::MAX);

pub(crate) fn sort_of(name: &str) -> Option<usize> {
    SORTS.iter().position(|s| s.0.eq_ignore_ascii_case(name.trim()))
}

fn chosen() -> usize {
    match CHOSEN.load(Relaxed) {
        usize::MAX => {
            let at = std::env::var("LARP_LIGHT_PROGRAMS").ok().and_then(|v| sort_of(&v)).unwrap_or(0);
            CHOSEN.store(at, Relaxed);
            at
        }
        at => at,
    }
}

/// The menu's pick, from the next dispatch on (the usual one runs while it is made).
pub(crate) fn choose(name: &str) {
    if let Some(at) = sort_of(name) {
        CHOSEN.store(at, Relaxed);
    }
}

/// "Tested programs" on or off, from the next dispatch on.
pub(crate) fn use_saved(on: bool) {
    USE_SAVED.store(u8::from(on), Relaxed);
}

pub(crate) fn saved_on() -> bool {
    match USE_SAVED.load(Relaxed) {
        2 => {
            let on = std::env::var(crate::tuning::SWITCH).map_or(true, |v| v.trim() != "0");
            USE_SAVED.store(u8::from(on), Relaxed);
            on
        }
        on => on == 1,
    }
}

/// The program test's pick for `place` from now on, kept in its file by `crate::tuning`.
pub(crate) fn set_saved(place: usize, at: usize) {
    SAVED[place].store(at, Relaxed);
}

/// The sort the program at `place` runs with outside the tests: the player's light pick for
/// those that follow it, else the program test's.
pub(crate) fn own(place: usize) -> usize {
    match place {
        _ if place < PROVEN => chosen(),
        _ if saved_on() => SAVED[place].load(Relaxed),
        _ => 0,
    }
}

/// While a test holds another one, by place: 1 more than its place in [`SORTS`].
static HELD: [AtomicUsize; PLACES] = [const { AtomicUsize::new(0) }; PLACES];

/// The light test's: all of [`PROGRAMS`] on sort `at`; `None`: as before.
pub(crate) fn hold(at: Option<usize>) {
    for place in 0..PROGRAMS.len() {
        hold_place(place, at);
    }
}

/// The program test's: one program on sort `at`; `None`: as before.
pub(crate) fn hold_place(place: usize, at: Option<usize>) {
    HELD[place].store(at.map_or(0, |at| at + 1), Relaxed);
}

fn now(place: usize) -> usize {
    match HELD[place].load(Relaxed) {
        0 => own(place),
        held => held - 1,
    }
}

/// The programs the title has run, and by place by bit the sorts asked for.
static USED: [OnceLock<Arc<Shader>>; PLACES] = [const { OnceLock::new() }; PLACES];
static WANTED: [AtomicUsize; PLACES] = [const { AtomicUsize::new(0) }; PLACES];

/// Has every sort the light test knows made for [`PROGRAMS`].
pub(crate) fn want_all() {
    for place in 0..PROGRAMS.len() {
        want(place, (1 << LIGHT_SORTS) - 1);
    }
}

/// Has every sort made for the program at `place`, for the program test.
pub(crate) fn want_every(place: usize) {
    want(place, program_sort_bits());
}

/// The bits of [`PROGRAM_SORTS`] but the first, the usual one (never made).
fn program_sort_bits() -> usize {
    PROGRAM_SORTS.iter().filter_map(|name| sort_of(name)).filter(|&at| at != 0).fold(0, |bits, at| bits | 1 << at)
}

/// A test is over: what it wanted for `place` and is not made yet is not made after all.
/// What is being made goes on to its end; a pick wants its own sort again at its next
/// dispatch ([`picked`]).
pub(crate) fn unwant(place: usize) {
    WANTED[place].store(0, Relaxed);
}

/// The light test is over: as [`unwant`] for each of [`PROGRAMS`].
pub(crate) fn unwant_light() {
    (0..PROGRAMS.len()).for_each(unwant);
}

/// Whether the title has run the program at `place` since it got its place.
pub(crate) fn used(place: usize) -> bool {
    USED[place].get().is_some()
}

/// How many builds are being made now or are asked for and will be, of any program: the
/// processor is or will be busy with them. (One asked for of a program the title has not run
/// since is not made until it runs.)
pub(crate) fn in_flight() -> usize {
    (0..PLACES)
        .map(|p| {
            let (wanted, used) = (WANTED[p].load(Relaxed), USED[p].get().is_some());
            (1..SORTS.len())
                .filter(|&at| {
                    let asked = TAKEN[p][at].load(Relaxed) || (used && wanted & (1 << at) != 0);
                    asked && MADE[p][at].0.get().is_none()
                })
                .count()
        })
        .sum()
}

/// What the program at `place` was asked for and has not begun to be made: asked no more.
/// Those being made go on. The sorts not made, for the log.
pub(crate) fn unwant_unbegun(place: usize) -> Vec<usize> {
    let wanted = WANTED[place].load(Relaxed);
    let dropped: Vec<usize> = (1..SORTS.len())
        .filter(|&at| wanted & (1 << at) != 0 && !TAKEN[place][at].load(Relaxed) && MADE[place][at].0.get().is_none())
        .collect();
    let bits = dropped.iter().fold(0, |bits, at| bits | 1 << at);
    WANTED[place].fetch_and(!bits, Relaxed);
    dropped
}

fn want(place: usize, bits: usize) {
    if WANTED[place].load(Relaxed) & bits != bits {
        WANTED[place].fetch_or(bits, Relaxed);
        worker();
    }
}

/// How far the making for the light test is, 0 to 1.
pub(crate) fn light_progress() -> f32 {
    progress(0..PROGRAMS.len())
}

/// How far the making of all that is wanted for `places` is, 0 to 1.
pub(crate) fn progress(places: impl Iterator<Item = usize>) -> f32 {
    let (mut done, mut all) = (0, 0);
    for place in places.filter(|&p| USED[p].get().is_some()) {
        let wanted = WANTED[place].load(Relaxed);
        for at in (1..SORTS.len()).filter(|at| wanted & (1 << at) != 0) {
            all += 1;
            done += usize::from(MADE[place][at].0.get().is_some());
        }
    }
    if all == 0 { 0.0 } else { done as f32 / all as f32 }
}

/// Whether sort `at` is there for the light programs the title runs: `None` while some are
/// still being made, else how many of them have it. `waited`: those still being made count as
/// not made (0.5.7: three translations of the test's ran for minutes, and the test waited).
pub(crate) fn made(at: usize, waited: bool) -> Option<usize> {
    let mut n = 0;
    for place in (0..PROGRAMS.len()).filter(|&p| USED[p].get().is_some()) {
        n += usize::from(made_at(place, at, waited)?);
    }
    Some(n)
}

/// Whether the program at `place` has sort `at`: `None` while it is being made or the title
/// has not run the program since it got its place, unless `waited`.
pub(crate) fn made_at(place: usize, at: usize, waited: bool) -> Option<bool> {
    match MADE[place][at].0.get() {
        _ if at == 0 => Some(true),
        Some(made) => Some(made.is_some()),
        None if waited => Some(false),
        None => None,
    }
}

/// The title makes a pipeline of the program at `place`, long before the world is there: the
/// player's pick of it, or the program test's, is made from now on.
pub(super) fn created(place: u8, shader: &Arc<Shader>) {
    let place = usize::from(place);
    let own = own(place);
    if own != 0 {
        let _ = USED[place].set(Arc::clone(shader));
        want(place, 1 << own);
    }
}

/// The pipeline a dispatch of the program at `place` runs with, for its `usual` one.
pub(super) fn picked<'a>(place: u8, shader: &Arc<Shader>, usual: &'a HostPipeline) -> &'a HostPipeline {
    let place = usize::from(place);
    if USED[place].get().is_none() {
        let _ = USED[place].set(Arc::clone(shader));
    }
    let at = now(place);
    if at == 0 {
        return usual;
    }
    match MADE[place][at].0.get() {
        Some(made) => made.as_deref().unwrap_or(usual),
        None => {
            want(place, 1 << at);
            usual
        }
    }
}

/// Begun at the first want: so many threads make them, the player's pick before the rest.
const WORKERS: usize = 3;

fn worker() {
    static RUNS: AtomicBool = AtomicBool::new(false);
    if RUNS.swap(true, Relaxed) {
        return;
    }
    for n in 0..WORKERS {
        let thread =
            std::thread::Builder::new().name(format!("vannum-light-{n}")).stack_size(64 << 20).spawn(|| {
                // Below the title's threads: the game is short of processor time in busy
                // streets, and a translation can take minutes.
                #[cfg(windows)]
                // SAFETY: this thread's own pseudo handle.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
                    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
                }
                loop {
                    make_next();
                }
            });
        if let Err(e) = thread {
            tracing::warn!(error = %e, "light programs: no thread to make them, the usual ones run");
        }
    }
}

/// Which are being made or were.
static TAKEN: [[AtomicBool; SORTS.len()]; PLACES] =
    [const { [const { AtomicBool::new(false) }; SORTS.len()] }; PLACES];

/// What is being made and not yet done, by program and sort, for the log of a test that waited.
pub(crate) fn still_making() -> Vec<String> {
    let mut all = Vec::new();
    for (place, sorts) in TAKEN.iter().enumerate() {
        for (at, taken) in sorts.iter().enumerate() {
            if taken.load(Relaxed) && MADE[place][at].0.get().is_none() {
                all.push(format!("{} {}", hash_of(place).unwrap_or("?"), SORTS[at].0));
            }
        }
    }
    all
}

fn make_next() {
    let next = (1..SORTS.len()).find_map(|at| {
        let place = (0..PLACES).find(|&p| {
            WANTED[p].load(Relaxed) & (1 << at) != 0 && USED[p].get().is_some() && !TAKEN[p][at].swap(true, Relaxed)
        })?;
        Some((place, at))
    });
    let Some((place, at)) = next else {
        std::thread::sleep(std::time::Duration::from_millis(200));
        return;
    };
    let shader = USED[place].get().expect("looked at above");
    let what = match place {
        _ if place < PROGRAMS.len() => "light programs",
        _ if crate::abtest::trying() => "program test",
        _ => "tested programs",
    };
    crate::tuning::building();
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(shader, at, what))).unwrap_or_else(|_| {
        tracing::warn!(hash = %shader.hash, sort = SORTS[at].0, "{what}: the translator stopped");
        None
    });
    let _ = MADE[place][at].0.set(made.map(Box::new));
}

/// `shader` by sort `at`, as a host pipeline with a layout of its own; `what` it is for, as
/// the log says it.
fn make(shader: &Shader, at: usize, what: &str) -> Option<HostPipeline> {
    let (name, recipe) = SORTS[at];
    let started = std::time::Instant::now();
    let refused = |why: &str| {
        tracing::warn!(hash = %shader.hash, sort = name, why, "{what}: not made, the usual one runs");
        None
    };
    crate::descriptor::host::probe_view_limit();
    let usual = shader.translated()?;
    if usual.replaced {
        tracing::info!(hash = %shader.hash, "{what}: has a replacement, left alone");
        return None;
    }
    // With the screen effects the player left out, as the usual build is
    // (`crate::shader_cache`): some of them change compute programs.
    let strips = crate::shader_cache::postfx_strips(&shader.container);
    let host = match larp_shader::emit::with_postfx_strips(strips, || translate_as(&shader.container, recipe)) {
        Ok(host) => host,
        Err(e) => return refused(&e.to_string()),
    };
    let (bytes, groups) = (host.dxil.len(), host.lds_meetings);
    // The same code as the usual build (a sort of the profile the program has anyway): none
    // of its own, so no test tries it and no pick runs it in the usual one's place.
    if shader.dxil_bytes(false, false).is_some_and(|usual| *usual == *host.dxil) {
        tracing::info!(hash = %shader.hash, sort = name, "{what}: the same code as the usual one, that one runs");
        return None;
    }
    let programs = larp_shader::Container::parse(&shader.container)
        .ok()
        .and_then(|c| larp_shader::native_programs(c.part(larp_shader::FourCC::DXIL)?.data).ok())
        .unwrap_or_default();
    let mut translated: Translated = native_half(host, programs);
    translated.store_dxil();
    let ours = Arc::new(Shader::with_translation(shader, translated));
    let Some(made) = HostPipeline::new(&[ours], None, false) else {
        return refused("the host refused the pipeline");
    };
    let before = shader.dxil_bytes(false, false).map_or(0, |b| b.len());
    tracing::info!(
        hash = %shader.hash,
        sort = name,
        bytes,
        usual_bytes = before,
        group_meetings = ?groups,
        ms = started.elapsed().as_millis() as u64,
        "{what}: made"
    );
    Some(made)
}

#[cfg(test)]
mod light_program_tests {
    use super::*;

    #[test]
    fn every_sort_has_a_name_of_its_own_and_the_first_is_the_runs_own() {
        assert_eq!(SORTS[0].1, Recipe::default());
        for (i, (name, recipe)) in SORTS.iter().enumerate() {
            assert_eq!(sort_of(name), Some(i));
            assert!(SORTS[..i].iter().all(|(n, r)| n != name && r != recipe), "{name}");
        }
        assert_eq!(sort_of(" Light "), Some(1));
        assert_eq!(sort_of("nothing"), None);
        assert!((1..PROGRAMS.len()).all(|i| !PROGRAMS[..i].contains(&PROGRAMS[i])));
        assert!(PROGRAMS.iter().all(|p| p.len() == 16 && u64::from_str_radix(p, 16).is_ok()));
        assert!(LIGHT_SORTS <= SORTS.len() && SORTS.len() < usize::BITS as usize);
        assert!(PROGRAM_SORTS.iter().all(|name| sort_of(name).is_some()) && PROGRAM_SORTS[0] == SORTS[0].0);
        assert!(!PROGRAM_SORTS.contains(&"light"));
        for (name, _) in crate::vannum::SWITCHES.iter().find(|s| s.key == "LARP_LIGHT_PROGRAMS").unwrap().choices {
            assert!(sort_of(name).is_some_and(|at| at < LIGHT_SORTS), "{name}");
        }
    }

    #[test]
    fn a_program_keeps_its_place_and_the_places_run_out() {
        // A table of its own: the run's places stay as they are.
        let tuned: [OnceLock<String>; TUNED] = [const { OnceLock::new() }; TUNED];
        let mut cells = HashMap::new();
        assert_eq!(assign_in(&mut cells, PROGRAMS[6], &tuned), Some(6));
        let first = assign_in(&mut cells, "00000000000000a1", &tuned).unwrap();
        assert_eq!(first, PROGRAMS.len());
        assert_eq!(assign_in(&mut cells, "00000000000000a1", &tuned), Some(first));
        assert_eq!(cells["00000000000000a1"].place(), Some(first as u8));
        assert_eq!(tuned[0].get().map(String::as_str), Some("00000000000000a1"));
        let mut n = 0;
        while assign_in(&mut cells, &format!("{n:016x}"), &tuned).is_some() {
            n += 1;
        }
        assert_eq!(n, TUNED - 1);
        assert_eq!(cells[&format!("{n:016x}")].place(), None);
    }

    #[test]
    fn the_program_test_wants_its_own_sorts_only() {
        let bits = program_sort_bits();
        assert_eq!(bits & 1, 0, "the usual one is never made");
        assert_eq!(bits & (1 << sort_of("light").unwrap()), 0);
        assert_eq!(bits.count_ones() as usize, PROGRAM_SORTS.len() - 1);
    }
}
