//! Larp-Vannum, `LARP_AUTO_DETAIL`: the draw distance follows the frame rate. Below the
//! frame rate aimed at, objects and grass far away are drawn a step less far; with room to
//! spare they come back. `1` aims at 30 frames a second, a number from 20 to 120 at that.
//!
//! Not the render resolution: the title makes every render target again for a new size,
//! which stood for 2.3 s on an RX 6650 XT. The draw distance is a number in the title's
//! settings that it takes in the next frame ([`super::apply_draw_scale`]), and the setting
//! made in the menu stays the most there is.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Instant;

/// The part of the draw distance setting at each step down.
const STEPS: [f64; 4] = [1.0, 0.9, 0.8, 0.7];
/// No step goes under the menu's own least.
const LEAST: f64 = 0.20;
const DEFAULT_FPS: f64 = 30.0;
/// A frame over this is a loading screen or a stop, and says nothing of the place.
const STOP_MS: f64 = 250.0;
const LOOK_MS: f64 = 1_000.0;
/// Looks under the aim before a step down, and the least time after any step.
const SLOW_LOOKS: u32 = 2;
const REST_MS: f64 = 3_000.0;
/// Under this part of the aim one look is enough, and it goes to the last step at once.
const DEEP: f64 = 0.8;
/// Over the aim by this much before a step up, for [`UP_MS`] (twice as long each time a step
/// up had to be taken back, to [`UP_MOST_MS`]).
const ROOM: f64 = 1.25;
const UP_MS: f64 = 8_000.0;
const UP_MOST_MS: f64 = 64_000.0;

struct Controller {
    aim_fps: f64,
    step: usize,
    look_ms: f64,
    look_frames: u32,
    slow: u32,
    roomy_ms: f64,
    since_ms: f64,
    up_ms: f64,
    went_up: bool,
}

impl Controller {
    fn new(aim_fps: f64) -> Self {
        Self { aim_fps, step: 0, look_ms: 0.0, look_frames: 0, slow: 0, roomy_ms: 0.0, since_ms: 0.0, up_ms: UP_MS, went_up: false }
    }

    /// One frame of `ms`, with the cap the title runs at; the frame rate of the last look if
    /// the step changed.
    fn frame(&mut self, ms: f64, cap: Option<f64>) -> Option<f64> {
        if !(0.0..STOP_MS).contains(&ms) {
            (self.look_ms, self.look_frames, self.slow, self.roomy_ms) = (0.0, 0, 0, 0.0);
            return None;
        }
        self.since_ms += ms;
        self.look_ms += ms;
        self.look_frames += 1;
        if self.look_ms < LOOK_MS {
            return None;
        }
        let fps = f64::from(self.look_frames) * 1e3 / self.look_ms;
        let took = std::mem::take(&mut self.look_ms);
        self.look_frames = 0;
        // Under a cap there is never more room than the cap: at it is as good as it gets.
        let cap = cap.filter(|&c| c > 0.0).unwrap_or(f64::INFINITY);
        let aim = self.aim_fps.min(cap);
        let roomy = (self.aim_fps * ROOM).min(cap * 0.98);
        self.slow = if fps < aim * 0.97 { self.slow + 1 } else { 0 };
        self.roomy_ms = if fps >= roomy { self.roomy_ms + took } else { 0.0 };
        if self.since_ms < REST_MS {
            return None;
        }
        let deep = fps < aim * DEEP;
        if (deep || self.slow >= SLOW_LOOKS) && self.step + 1 < STEPS.len() {
            if self.went_up && self.since_ms < self.up_ms * 2.0 {
                self.up_ms = (self.up_ms * 2.0).min(UP_MOST_MS);
            }
            self.went_up = false;
            self.step = if deep { STEPS.len() - 1 } else { self.step + 1 };
        } else if self.roomy_ms >= self.up_ms && self.step > 0 {
            self.went_up = true;
            self.step -= 1;
            if self.step == 0 {
                self.up_ms = UP_MS;
            }
        } else {
            return None;
        }
        (self.slow, self.roomy_ms, self.since_ms) = (0, 0.0, 0.0);
        Some(fps)
    }
}

/// The frame rate aimed at; `None`: off.
fn aim_from(value: Option<&str>) -> Option<f64> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(DEFAULT_FPS),
        v => v.parse::<f64>().ok().filter(|f| (20.0..=120.0).contains(f)),
    }
}

/// The step the draw distance is at, and whether the title is still to be told.
static STEP: AtomicU32 = AtomicU32::new(0);
static DUE: AtomicBool = AtomicBool::new(false);
static CAP: AtomicU32 = AtomicU32::new(0);
/// A step was ever taken: the title's block may hold a scaled value, which must not be taken
/// for the title's own, so a scale of 1 is said from then on instead of none.
static STEPPED: AtomicBool = AtomicBool::new(false);

/// The frame cap the title runs at (0: none).
pub(super) fn note_cap(fps: u32) {
    CAP.store(fps, Relaxed);
}

/// The frame rate aimed at (`None`: off), and the frames measured since it was set.
#[derive(Default)]
struct Run {
    aim: Option<f64>,
    asked: bool,
    last: Option<(Instant, Controller)>,
}
static RUN: Mutex<Run> = Mutex::new(Run { aim: None, asked: false, last: None });

/// The player's pick in F10 (`larp_gpu::vannum`), from now on: the draw distance goes back
/// to the menu's own and is measured anew. Not in a measuring run, whose test its steps
/// would hide.
pub(crate) fn set(value: &str) {
    let mut run = RUN.lock().unwrap_or_else(|e| e.into_inner());
    *run = Run { aim: aim_from(Some(value)).filter(|_| !larp_gpu::abtest::on()), asked: true, last: None };
    if STEP.swap(0, Relaxed) != 0 {
        DUE.store(true, Relaxed);
    }
}

/// Once a frame of the title's: whether a new step waits to be given to the title.
pub(super) fn frame() -> bool {
    let mut guard = RUN.lock().unwrap_or_else(|e| e.into_inner());
    let run = &mut *guard;
    if !std::mem::replace(&mut run.asked, true) {
        // Its steps would hide what an A/B test measures.
        run.aim = aim_from(std::env::var("LARP_AUTO_DETAIL").ok().as_deref()).filter(|_| !larp_gpu::abtest::on());
        if let Some(fps) = run.aim {
            tracing::info!(fps, "auto detail: the draw distance follows the frame rate (LARP_AUTO_DETAIL)");
        }
    }
    let Some(aim) = run.aim else { return DUE.load(Relaxed) };
    let now = Instant::now();
    let (before, controller) = run.last.get_or_insert_with(|| (now, Controller::new(aim)));
    let ms = now.saturating_duration_since(std::mem::replace(before, now)).as_secs_f64() * 1e3;
    if let Some(fps) = controller.frame(ms, Some(f64::from(CAP.load(Relaxed)))) {
        STEPPED.store(true, Relaxed);
        STEP.store(controller.step as u32, Relaxed);
        DUE.store(true, Relaxed);
        tracing::info!(
            draw_distance = format_args!("{:.0}%", STEPS[controller.step] * 100.0),
            fps = format_args!("{fps:.1}"),
            "auto detail: a new step"
        );
    }
    DUE.load(Relaxed)
}

/// Whether a new step waited, now given.
pub(super) fn take_due() -> bool {
    DUE.swap(false, Relaxed)
}

/// The draw distance scale `chosen` in the menu (`None`: the title's own) at the present step.
pub(super) fn scaled(chosen: Option<f64>) -> Option<f64> {
    at_step(chosen, STEP.load(Relaxed) as usize).or_else(|| STEPPED.load(Relaxed).then_some(1.0))
}

fn at_step(chosen: Option<f64>, step: usize) -> Option<f64> {
    if step == 0 {
        return chosen;
    }
    let chosen = chosen.unwrap_or(1.0);
    Some((chosen * STEPS[step.min(STEPS.len() - 1)]).max(LEAST.min(chosen)))
}

#[cfg(test)]
mod auto_detail_tests {
    use super::{Controller, STEPS, aim_from, at_step};

    /// Runs `seconds` at `fps`; the steps taken.
    fn run(c: &mut Controller, seconds: f64, fps: f64, cap: Option<f64>) -> usize {
        (0..(seconds * fps) as usize).filter(|_| c.frame(1e3 / fps, cap).is_some()).count()
    }

    #[test]
    fn a_heavy_place_steps_down_and_a_light_one_back_up() {
        let mut c = Controller::new(30.0);
        assert_eq!(run(&mut c, 2.5, 26.0, None), 0, "not at once");
        run(&mut c, 30.0, 26.0, None);
        assert_eq!(c.step, STEPS.len() - 1, "to the last step, no further");
        assert_eq!(run(&mut c, 60.0, 32.0, None), 0, "between the two nothing moves");
        run(&mut c, 60.0, 50.0, None);
        assert_eq!(c.step, 0);
    }

    #[test]
    fn a_deep_dip_goes_to_the_last_step_at_once() {
        let mut c = Controller::new(30.0);
        run(&mut c, 10.0, 32.0, None);
        assert_eq!(run(&mut c, 2.2, 18.0, None), 1);
        assert_eq!(c.step, STEPS.len() - 1);
    }

    #[test]
    fn a_step_up_that_does_not_hold_is_tried_less_often() {
        let mut c = Controller::new(30.0);
        run(&mut c, 30.0, 26.0, None);
        // 40 fps at the last step, 28 at the one before it.
        let steps = (0..20 * 60 * 30).filter(|_| {
            let fps = if c.step + 1 == STEPS.len() { 40.0 } else { 28.0 };
            c.frame(1e3 / fps, None).is_some()
        });
        let n = steps.count();
        assert!((2..=44).contains(&n), "{n} steps in about a quarter of an hour");
        assert!(c.up_ms >= 64_000.0);
    }

    #[test]
    fn a_cap_at_the_aim_still_lets_it_back_up() {
        let mut c = Controller::new(30.0);
        run(&mut c, 30.0, 24.0, Some(30.0));
        assert!(c.step > 0);
        run(&mut c, 60.0, 30.0, Some(30.0));
        assert_eq!(c.step, 0);
        assert_eq!(run(&mut c, 60.0, 20.0, Some(20.0)), 0, "a cap under the aim is no slow place");
    }

    #[test]
    fn loading_screens_and_stops_are_not_measured() {
        let mut c = Controller::new(30.0);
        for _ in 0..200 {
            assert!(c.frame(400.0, None).is_none());
            assert!(c.frame(700.0, None).is_none());
        }
        assert_eq!(c.step, 0);
        assert!(c.frame(f64::NAN, None).is_none());
    }

    #[test]
    fn the_menus_choice_is_the_most_there_is() {
        assert_eq!(at_step(None, 0), None);
        assert_eq!(at_step(Some(1.5), 0), Some(1.5));
        assert_eq!(at_step(None, 2), Some(0.8));
        assert_eq!(at_step(Some(0.5), 1), Some(0.45));
        assert_eq!(at_step(Some(0.2), 3), Some(0.2));
        assert!(at_step(Some(0.25), 9).unwrap() >= 0.2);
        assert_eq!(aim_from(Some("1")), Some(30.0));
        assert_eq!(aim_from(Some(" 40 ")), Some(40.0));
        for off in [None, Some("0"), Some("off"), Some("5"), Some("nan"), Some("")] {
            assert_eq!(aim_from(off), None);
        }
    }
}
