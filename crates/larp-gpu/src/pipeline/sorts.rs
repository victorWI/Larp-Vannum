//! Larp-Vannum: the programs of bounced light in more than one translation, switched while the
//! title runs ("Light programs" on the F10 page "Vannum", `LARP_LIGHT_PROGRAMS`).
//!
//! On an RX 6650 XT five compute programs took 3 ms a frame in one street and 27 ms in another
//! with many lamps, while LarpCity 1.3.1 ran the same street at 36 ms a frame and a higher
//! render size against 56 here. The title's settings were the same, the rest of the frame cost
//! the same as elsewhere. What differs between the two is how the programs are translated:
//! LarpCity cleans them up with a few passes, VODKA with many more that keep values alive over
//! the program's long light loops.
//!
//! The pipelines of a sort are made on a thread of their own when it is first picked, and the
//! usual ones run until then. A dispatch asks once which one it runs with and is bound by that one's own
//! layout, so a switch between two dispatches is like the title binding another pipeline.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use larp_shader::emit::recipe::{LARPCITY_PASSES, Recipe, translate_as};

use super::host::HostPipeline;
use super::{Shader, Translated, native_half};

const USUAL: Recipe = Recipe { passes: None, profile: None, plain: false, unpromoted: false, wave32: false };

/// What the variable and the menu call each, and how it is translated. The first is the run's own.
pub(crate) const SORTS: [(&str, Recipe); 5] = [
    ("vodka", USUAL),
    ("larpcity", Recipe { passes: Some(LARPCITY_PASSES), profile: Some("standard"), plain: true, unpromoted: true, ..USUAL }),
    ("light", Recipe { profile: Some("aggressive"), ..USUAL }),
    ("small", Recipe { wave32: true, ..USUAL }),
    ("small-larpcity", Recipe { wave32: true, passes: Some(LARPCITY_PASSES), profile: Some("standard"), plain: true, unpromoted: true }),
];

/// `IrradianceCache_Shade` and the four that go up and down with it.
const PROGRAMS: [&str; 5] =
    ["a53a7977fe762268", "2fe078146e7045ff", "5a51983c7d66607b", "b80cd30e37e3fa05", "ba8d7e9186d13c60"];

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

fn now() -> usize {
    match HELD.load(Relaxed) {
        0 => chosen(),
        held => held - 1,
    }
}

/// The programs the title has run, and by bit the sorts asked for.
static USED: [OnceLock<Arc<Shader>>; PROGRAMS.len()] = [const { OnceLock::new() }; PROGRAMS.len()];
static WANTED: AtomicUsize = AtomicUsize::new(0);

/// Has every sort made, for the light test.
pub(crate) fn want_all() {
    want((1 << SORTS.len()) - 1);
}

fn want(bits: usize) {
    if WANTED.load(Relaxed) & bits != bits {
        WANTED.fetch_or(bits, Relaxed);
        worker();
    }
}

/// Whether sort `at` is there for the programs the title runs: `None` while some are still
/// being made, else how many of them have it.
pub(crate) fn made(at: usize) -> Option<usize> {
    let mut n = 0;
    for (place, _) in USED.iter().enumerate().filter(|(_, s)| s.get().is_some()) {
        n += usize::from(at == 0 || MADE[place][at].0.get()?.is_some());
    }
    Some(n)
}

/// The pipeline a dispatch of the program at `place` runs with, for its `usual` one.
pub(super) fn picked<'a>(place: u8, shader: &Arc<Shader>, usual: &'a HostPipeline) -> &'a HostPipeline {
    let place = usize::from(place);
    if USED[place].get().is_none() {
        let _ = USED[place].set(Arc::clone(shader));
    }
    let at = now();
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

/// The one thread that makes them, begun at the first want.
fn worker() {
    static RUNS: AtomicBool = AtomicBool::new(false);
    if RUNS.swap(true, Relaxed) {
        return;
    }
    let thread = std::thread::Builder::new().name("vannum-light".into()).stack_size(64 << 20).spawn(|| {
        loop {
            let wanted = WANTED.load(Relaxed);
            let next = (1..SORTS.len()).filter(|at| wanted & (1 << at) != 0).find_map(|at| {
                let place = (0..PROGRAMS.len()).find(|&p| USED[p].get().is_some() && MADE[p][at].0.get().is_none())?;
                Some((place, at))
            });
            let Some((place, at)) = next else {
                std::thread::sleep(std::time::Duration::from_millis(200));
                continue;
            };
            let shader = USED[place].get().expect("looked at above");
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(shader, at))).unwrap_or_else(|_| {
                tracing::warn!(hash = %shader.hash, sort = SORTS[at].0, "light programs: the translator stopped");
                None
            });
            let _ = MADE[place][at].0.set(made);
        }
    });
    if let Err(e) = thread {
        tracing::warn!(error = %e, "light programs: no thread to make them, the usual ones run");
    }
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
        assert_eq!(sort_of(" LarpCity "), Some(1));
        assert_eq!(sort_of("nothing"), None);
        assert!(PROGRAMS.iter().all(|p| p.len() == 16 && u64::from_str_radix(p, 16).is_ok()));
    }
}
