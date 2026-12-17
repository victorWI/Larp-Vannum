//! Larp-Vannum, `LARP_RT_SPREAD_UPDATES=1`: the ray tracing shapes that move every frame
//! (people, animals, whatever is skinned) are brought up to date every second frame, half of
//! them in one frame and half in the next.
//!
//! A shape left for the next frame stands whole, as it was one frame before: nothing is
//! traced that was not built. Only reflections and bounced light read these shapes here, so
//! what shows is a mirrored person one frame behind. The shape's place and direction come
//! from the top level, which is still built every frame.
//!
//! Not done: updating the top level in place in the same way. D3D12 asks for the same
//! number of instances and forbids one that was empty to come alive in an update. The title's
//! list changes while driving, and a trace through a broken top level never ends on RDNA 2.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// The shapes updated lately: by address, the frame of the last update done, 0 after one left.
#[derive(Default)]
struct Spread {
    last: HashMap<u64, u64>,
}

/// Shapes kept in mind at most; over it, those not updated in the last frames go.
const KEPT: usize = 2048;
const FRAMES_KEPT: u64 = 8;

impl Spread {
    /// Whether the update of `dest` in `frame` is left for the next frame. Never twice in a
    /// row, and never for a shape that was not updated the frame before: a pose that is set
    /// once and then stands is always taken.
    fn leaves(&mut self, dest: u64, frame: u64) -> bool {
        let turn = (u64::from((dest >> 8).count_ones()) ^ frame) & 1 == 0;
        if !turn && self.last.get(&dest).is_some_and(|&l| l != 0 && l + 1 == frame) {
            self.last.insert(dest, 0);
            return true;
        }
        if self.last.len() >= KEPT && !self.last.contains_key(&dest) {
            self.last.retain(|_, l| *l + FRAMES_KEPT >= frame);
            if self.last.len() >= KEPT {
                return false;
            }
        }
        self.last.insert(dest, frame);
        false
    }
}

fn asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// What the player picked in F10 (`crate::vannum`): 0 nothing, 1 off, 2 on.
static PICKED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn set(on: bool) {
    PICKED.store(1 + u64::from(on), Relaxed);
}

fn on() -> bool {
    if let picked @ 1.. = PICKED.load(Relaxed) {
        return picked == 2;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = asked(std::env::var("LARP_RT_SPREAD_UPDATES").ok().as_deref());
        if on {
            tracing::info!("host ray tracing: moving shapes are updated every second frame (LARP_RT_SPREAD_UPDATES=1)");
        }
        on
    })
}

/// Whether the in-place update of the bottom level at `dest` is left for the next frame.
pub(crate) fn leaves(dest: u64) -> bool {
    if !crate::abtest::spread_updates(on()) {
        return false;
    }
    static SPREAD: OnceLock<Mutex<Spread>> = OnceLock::new();
    let left = SPREAD.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner()).leaves(dest, crate::frame::current());
    if left {
        COUNTS[LEFT].fetch_add(1, Relaxed);
    }
    left
}

const TOPS: usize = 0;
const INSTANCES: usize = 1;
const UPDATES: usize = 2;
const BUILDS: usize = 3;
const LEFT: usize = 4;
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// A build the title asked for that goes to the card: a top level of `count` instances, or a
/// bottom level updated in place or built.
pub(crate) fn note(top: bool, updating: bool, count: u32) {
    if top {
        COUNTS[TOPS].fetch_add(1, Relaxed);
        COUNTS[INSTANCES].fetch_add(u64::from(count), Relaxed);
    } else {
        COUNTS[if updating { UPDATES } else { BUILDS }].fetch_add(1, Relaxed);
    }
}

/// What was built since the last line, a frame (with the card's times).
pub(crate) fn report(frames: f64) {
    let n = COUNTS.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames.max(1.0));
    tracing::info!(
        "ray tracing structures (LARP_CARD_TIMES), per frame: {:.1} top levels of {:.0} instances in all, {:.1} bottom \
         levels updated, {:.1} left for the next frame, {:.1} built",
        n[TOPS], n[INSTANCES], n[UPDATES], n[LEFT], n[BUILDS]
    );
}

#[cfg(test)]
mod spread_updates_tests {
    use super::{KEPT, Spread, asked};

    #[test]
    fn a_shape_that_moves_every_frame_is_updated_every_second_one() {
        for dest in [0x1000, 0x1100, 0x2300] {
            let mut s = Spread::default();
            let left: Vec<bool> = (10..30).map(|f| s.leaves(dest, f)).collect();
            assert!(!left[0], "the first is done");
            assert!(left.windows(2).all(|w| !(w[0] && w[1])), "never two in a row");
            let n = left.iter().filter(|l| **l).count();
            assert!((9..=10).contains(&n), "{n} of 20");
        }
    }

    #[test]
    fn half_of_them_go_in_each_frame() {
        let mut s = Spread::default();
        let shapes: Vec<u64> = (0..256).map(|i| 0x10_0000 + i * 0x100).collect();
        for f in 1..4 {
            shapes.iter().for_each(|&d| { s.leaves(d, f); });
        }
        for f in 4..8 {
            assert_eq!(shapes.iter().filter(|&&d| s.leaves(d, f)).count(), 128);
        }
    }

    #[test]
    fn a_single_pose_is_always_taken() {
        let mut s = Spread::default();
        for f in (5..200).step_by(2) {
            assert!(!s.leaves(0x1000, f));
            assert!(!s.leaves(0x1100, f));
        }
        // Two lists of one frame, or a counter that stood still after one was left.
        let mut s = Spread::default();
        for d in [0x1000, 0x1100] {
            assert!(!s.leaves(d, 7));
            assert!(!s.leaves(d, 7));
            if s.leaves(d, 8) {
                assert!(!s.leaves(d, 8));
            }
        }
    }

    #[test]
    fn what_is_kept_in_mind_is_bounded() {
        let mut s = Spread::default();
        for f in 1..50 {
            for i in 0..500 {
                s.leaves(f * 0x100_0000 + i * 0x100, f);
            }
            assert!(s.last.len() <= KEPT);
        }
        assert!(asked(Some(" on ")) && asked(Some("1")));
        assert!(!asked(None) && !asked(Some("0")) && !asked(Some("")));
    }
}
