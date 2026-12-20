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

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use larp_shader::emit::recipe::{Recipe, translate_as};

use super::host::HostPipeline;
use super::{Shader, Translated, native_half};

const fn profile(name: &'static str) -> Recipe {
    Recipe { passes: None, profile: Some(name), plain: false, unpromoted: false, wave32: false }
}

/// What the variable, the menu and the log call each, and how it is translated. The first is
/// the run's own. "balanced" keeps more of what loops share, but little enough for the
/// registers: for where the light one shows dark spots, if it is the light one that does.
pub(crate) const SORTS: [(&str, Recipe); 5] = [
    ("vodka", Recipe { passes: None, profile: None, plain: false, unpromoted: false, wave32: false }),
    ("light", profile("aggressive")),
    ("balanced", profile("balanced")),
    // 0.5.9, for the test alone: two more ways, since 39f0e9aeb156a61c (1.9 ms a frame in every
    // street) was not made in either of the two above after minutes.
    ("nohoist", profile("nohoist")),
    ("remat", profile("rematonly")),
];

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

/// The place of a pipeline's program among [`PROGRAMS`], asked once as the title makes it.
pub(super) fn place(shaders: &[Arc<Shader>]) -> Option<u8> {
    let [shader] = shaders else { return None };
    if shader.stage != "compute" {
        return None;
    }
    PROGRAMS.iter().position(|p| *p == shader.hash).map(|i| i as u8)
}

/// A pipeline once it is made; `None` in it: it could not be.
struct Slot(OnceLock<Option<HostPipeline>>);
// SAFETY: D3D12 objects are free-threaded, as `make::Pending`'s are; the rest is plain data.
unsafe impl Send for Slot {}
// SAFETY: as above.
unsafe impl Sync for Slot {}

static MADE: [[Slot; SORTS.len()]; PROGRAMS.len()] =
    [const { [const { Slot(OnceLock::new()) }; SORTS.len()] }; PROGRAMS.len()];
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

/// While the light test holds another one (F12 in a measuring run): 1 more than its place.
static HELD: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn hold(at: Option<usize>) {
    HELD.store(at.map_or(0, |at| at + 1), Relaxed);
}

fn now(place: usize) -> usize {
    match HELD.load(Relaxed) {
        0 if place < PROVEN => chosen(),
        0 => 0,
        held => held - 1,
    }
}

/// The programs the title has run, and by bit the sorts asked for.
static USED: [OnceLock<Arc<Shader>>; PROGRAMS.len()] = [const { OnceLock::new() }; PROGRAMS.len()];
static WANTED: AtomicUsize = AtomicUsize::new(0);

/// Has every sort made, for the light test.
pub(crate) fn want_all() {
    want(ALL);
}
const ALL: usize = (1 << SORTS.len()) - 1;

fn want(bits: usize) {
    if WANTED.load(Relaxed) & bits != bits {
        WANTED.fetch_or(bits, Relaxed);
        worker();
    }
}

/// How far the making of all that is wanted is, 0 to 1.
pub(crate) fn progress() -> f32 {
    let wanted = WANTED.load(Relaxed);
    let (mut done, mut all) = (0, 0);
    for place in (0..PROGRAMS.len()).filter(|&p| USED[p].get().is_some()) {
        for at in (1..SORTS.len()).filter(|at| wanted & (1 << at) != 0) {
            all += 1;
            done += usize::from(MADE[place][at].0.get().is_some());
        }
    }
    if all == 0 { 0.0 } else { done as f32 / all as f32 }
}

/// Whether sort `at` is there for the programs the title runs: `None` while some are still
/// being made, else how many of them have it. `waited`: those still being made count as not
/// made (0.5.7: three translations of the test's ran for minutes, and the test waited).
pub(crate) fn made(at: usize, waited: bool) -> Option<usize> {
    let mut n = 0;
    for (place, _) in USED.iter().enumerate().filter(|(_, s)| s.get().is_some()) {
        n += usize::from(match MADE[place][at].0.get() {
            _ if at == 0 => true,
            Some(made) => made.is_some(),
            None if waited => false,
            None => return None,
        });
    }
    Some(n)
}

/// The title makes a pipeline of the program at `place`, long before the world is there: the
/// player's pick of it is made from now on.
pub(super) fn created(place: u8, shader: &Arc<Shader>) {
    let place = usize::from(place);
    if place < PROVEN && chosen() != 0 {
        let _ = USED[place].set(Arc::clone(shader));
        want(1 << chosen());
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
        Some(made) => made.as_ref().unwrap_or(usual),
        None => {
            want(1 << at);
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
static TAKEN: [[AtomicBool; SORTS.len()]; PROGRAMS.len()] =
    [const { [const { AtomicBool::new(false) }; SORTS.len()] }; PROGRAMS.len()];

/// What is being made and not yet done, by program and sort, for the log of a test that waited.
pub(crate) fn still_making() -> Vec<String> {
    let mut all = Vec::new();
    for (place, sorts) in TAKEN.iter().enumerate() {
        for (at, taken) in sorts.iter().enumerate() {
            if taken.load(Relaxed) && MADE[place][at].0.get().is_none() {
                all.push(format!("{} {}", PROGRAMS[place], SORTS[at].0));
            }
        }
    }
    all
}

fn make_next() {
    let wanted = WANTED.load(Relaxed);
    let next = (1..SORTS.len()).filter(|at| wanted & (1 << at) != 0).find_map(|at| {
        let place = (0..PROGRAMS.len()).find(|&p| {
            // Out of the test only what the pick is for.
            (p < PROVEN || wanted == ALL) && USED[p].get().is_some() && !TAKEN[p][at].swap(true, Relaxed)
        })?;
        Some((place, at))
    });
    let Some((place, at)) = next else {
        std::thread::sleep(std::time::Duration::from_millis(200));
        return;
    };
    let shader = USED[place].get().expect("looked at above");
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(shader, at))).unwrap_or_else(|_| {
        tracing::warn!(hash = %shader.hash, sort = SORTS[at].0, "light programs: the translator stopped");
        None
    });
    let _ = MADE[place][at].0.set(made);
}

/// `shader` by sort `at`, as a host pipeline with a layout of its own.
fn make(shader: &Shader, at: usize) -> Option<HostPipeline> {
    let (name, recipe) = SORTS[at];
    let started = std::time::Instant::now();
    let refused = |why: &str| {
        tracing::warn!(hash = %shader.hash, sort = name, why, "light programs: not made, the usual one runs");
        None
    };
    crate::descriptor::host::probe_view_limit();
    let usual = shader.translated()?;
    if usual.replaced {
        return refuse_replaced(shader);
    }
    let host = match translate_as(&shader.container, recipe) {
        Ok(host) => host,
        Err(e) => return refused(&e.to_string()),
    };
    let (bytes, groups) = (host.dxil.len(), host.lds_meetings);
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
        "light programs: made"
    );
    Some(made)
}

fn refuse_replaced(shader: &Shader) -> Option<HostPipeline> {
    tracing::info!(hash = %shader.hash, "light programs: has a replacement, left alone");
    None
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
    }
}
