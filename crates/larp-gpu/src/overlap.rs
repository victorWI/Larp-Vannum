//! Larp-Vannum, `LARP_FRAME_OVERLAP=1` (opt-in, off by default): one more frame of the
//! layer's own in the air, so the title's submit thread is not held while the card still
//! runs the frame before. Real frames only: nothing is made up or shown twice.
//!
//! The layer holds the title back for the card in two places (`crate::host`). A present
//! waits until fewer than its limit of earlier presents are unfinished on the card: with
//! three swap chain buffers and no frame generation the limit is one, so present N waits
//! until the card has finished frame N-1. And a submission waits while the flights hold the
//! most host lists (256: about 1.75 of the city's frames at 146 lists a frame). With the
//! switch on, both allow one frame more: two presents, 384 lists.
//!
//! The present limit is the swap chain's buffers less two (`crate::host`): one buffer on the
//! screen, one for the present being made, the rest for presents the card has not finished.
//! Two presents unfinished on three buffers would leave the new one none, and the system
//! would hold the present or the graphics queue, which carries the title's next frame: a
//! stall, not an overlap. So the switch gives the swap chain a fourth buffer
//! ([`native_buffers`]) and the limit follows. What else goes by the buffers goes deeper with
//! them: the view slots' and the released textures' waits count one frame more. A count of
//! buffers asked for (`LARP_SWAPCHAIN_BUFFERS`) stays as asked, and with it the present
//! limit; only the list limit rises then.
//!
//! Where presents are held to whole refreshes (VSync on a fixed refresh at a divisor of it,
//! `crate::host` `vblanks`), the layer lets at most one flip wait in the system's queue after
//! each present: that holds the overlap back again. It is said once when it happens.
//!
//! What it does not do: let the title past its own fence wait sooner. Once its fence says a
//! frame is done the title writes memory that frame's lists read and reads what its shaders
//! wrote. The layer keeps one copy of each title buffer, brought up to date from title memory
//! at every submission (`crate::shadow`), and sets the fence only once the card has run the
//! work and what its shaders wrote is back in title memory (`crate::host::late`). A title let
//! past early would change bytes a frame still on the card reads, or read results not there
//! yet. How long the title waits there is told by `crate::framewaits` (its fence waits).
//!
//! Every limit raised here is one the layer already runs past elsewhere: presents have no
//! limit at all with frame generation or Streamline, four buffers are `LARP_SWAPCHAIN_BUFFERS=4`,
//! and 384 lists were switched in by turns in 0.5.14 and 0.5.15. What the layer frees behind the card (the title's view slots,
//! released textures) waits for a submission's fence besides a count of frames.
//!
//! The report ([`report`], with `LARP_CARD_TIMES`) says how often a present was made while
//! the card still ran the frame before, and how long each limit held the title: so a run
//! with the switch and one without say whether it ran ahead, and whether that was worth it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Whether the switch is on (`LARP_FRAME_OVERLAP`). Read once.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| wanted(std::env::var("LARP_FRAME_OVERLAP").ok().as_deref()))
}

fn wanted(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
}

/// The most host lists in the air with the switch on: [`crate::host::LATE_MOST`] and about
/// one city frame more.
pub(crate) const MORE_LISTS: usize = 384;

/// The swap chain's buffers with the switch on, where no count is asked for.
const OVERLAP_BUFFERS: u32 = 4;

/// The native swap chain's buffers the layer makes, when it would make `buffers` and the
/// player `asked` for a count or not.
pub(crate) fn native_buffers(asked: bool, buffers: u32) -> u32 {
    if on() { overlap_buffers(asked, buffers) } else { buffers }
}

fn overlap_buffers(asked: bool, buffers: u32) -> u32 {
    if asked { buffers } else { buffers.max(OVERLAP_BUFFERS) }
}

/// Presents are held to whole refreshes and the flips drained after them (`crate::host`):
/// with the switch on, said once, since that keeps a single flip queued.
pub(crate) fn flips_drained() {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if on() && !SAID.swap(true, Relaxed) {
        tracing::info!(
            "frame overlap (LARP_FRAME_OVERLAP): presents are held to whole refreshes, and after each the flips are \
             drained to one queued: fewer flips wait while that lasts, so the overlap gains less"
        );
    }
}

/// Since the last report: tables refused for want of dynamic descriptor slots
/// (`crate::descriptor`), in every build. More flights hold more slots.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// A table got no run of dynamic descriptor slots.
pub(crate) fn table_refused() {
    REFUSED.fetch_add(1, Relaxed);
}

/// The most host lists in the air the layer goes by when it would go by `limit`.
pub(crate) fn list_limit(limit: usize) -> usize {
    if on() { limit.max(MORE_LISTS) } else { limit }
}

/// The places of [`PRESENTS`]: presents made with no earlier one unfinished on the card,
/// with one, with two or more.
const AHEAD: usize = 3;

/// Since the last report, by how many earlier presents the card had not finished when the
/// present was made ([`AHEAD`]).
static PRESENTS: [AtomicU64; AHEAD] = [const { AtomicU64::new(0) }; AHEAD];

/// Since the last report: the present limit's waits, their microseconds, the longest.
static PRESENT_WAITS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Since the last report: the list limit's waits, their microseconds, the longest.
static LIST_WAITS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A present is made with `air` earlier presents unfinished on the card.
pub(crate) fn presented(air: u64) {
    if crate::cardzones::times() {
        PRESENTS[(air as usize).min(AHEAD - 1)].fetch_add(1, Relaxed);
    }
}

fn waited(sums: &[AtomicU64; 3], took: Duration) {
    if crate::cardzones::times() {
        let us = took.as_micros() as u64;
        sums[0].fetch_add(1, Relaxed);
        sums[1].fetch_add(us, Relaxed);
        sums[2].fetch_max(us, Relaxed);
    }
}

/// A present waited `took` for the card to finish an earlier one.
pub(crate) fn present_waited(took: Duration) {
    waited(&PRESENT_WAITS, took);
}

/// A submission waited `took` for the flights to hold fewer lists.
pub(crate) fn lists_waited(took: Duration) {
    waited(&LIST_WAITS, took);
}

/// The share in percent of the presents made while the card still ran an earlier one.
fn ahead_share(presents: [u64; AHEAD]) -> f64 {
    let all: u64 = presents.iter().sum();
    if all == 0 { 0.0 } else { (all - presents[0]) as f64 * 100.0 / all as f64 }
}

/// Behind the report of the card's time: the sums here since the last report, `frames`
/// being the frames of that time.
pub(crate) fn report(frames: f64) {
    let presents = PRESENTS.each_ref().map(|c| c.swap(0, Relaxed));
    let [pn, pus, plong] = PRESENT_WAITS.each_ref().map(|c| c.swap(0, Relaxed));
    let [ln, lus, llong] = LIST_WAITS.each_ref().map(|c| c.swap(0, Relaxed));
    let refused = REFUSED.swap(0, Relaxed);
    if presents.iter().sum::<u64>() == 0 {
        // Tables refused while no present was counted still have to be said.
        if refused > 0 && on() {
            tracing::warn!(refused, "frame overlap: tables refused for want of dynamic descriptor slots (must be 0)");
        }
        return;
    }
    let ms = |us: u64| us as f64 / 1e3 / frames;
    tracing::info!(
        "frame overlap (LARP_FRAME_OVERLAP {}; LARP_CARD_TIMES), per frame over {frames:.0} frames: presents made while the \
         card still ran the frame before {:.1} % ({} with one earlier present unfinished, {} with two or more, {} with none); \
         the present limit ({} unfinished at most, 0: none) held the title {:.2} ms in {:.2} waits, the longest {:.2} ms; the list limit ({} host lists) {:.2} ms in \
         {:.2} waits, the longest {:.2} ms; {} tables refused for want of dynamic descriptor slots (a draw or a copy \
         left out; must be 0), {} swap chain buffers",
        if on() { "on" } else { "off" },
        ahead_share(presents),
        presents[1],
        presents[2],
        presents[0],
        crate::host::present_limit_now(),
        ms(pus),
        pn as f64 / frames,
        plong as f64 / 1e3,
        crate::abtest::list_limit(),
        ms(lus),
        ln as f64 / frames,
        llong as f64 / 1e3,
        refused,
        crate::host::swap_chain_buffers(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_takes_only_plain_yes() {
        for v in ["1", " on ", "TRUE", "On"] {
            assert!(wanted(Some(v)), "{v}");
        }
        for v in ["", "0", "off", "2", "yes"] {
            assert!(!wanted(Some(v)), "{v}");
        }
        assert!(!wanted(None));
    }

    #[test]
    fn a_fourth_buffer_unless_a_count_is_asked_for() {
        // Three buffers by default: four, so the limit of buffers less two is two.
        assert_eq!(overlap_buffers(false, 3), 4);
        assert_eq!(overlap_buffers(false, 4), 4);
        // Asked for: as asked, and the present limit with it.
        assert_eq!(overlap_buffers(true, 2), 2);
        assert_eq!(overlap_buffers(true, 3), 3);
    }

    #[test]
    fn more_lists_is_about_one_city_frame_more() {
        assert!(MORE_LISTS > crate::host::LATE_MOST);
        // 146 host lists a frame in the city: two frames in the air fit, 256 held 1.75.
        assert!(MORE_LISTS >= 2 * 146);
    }

    #[test]
    fn the_share_ahead_counts_every_present_with_an_earlier_one_unfinished() {
        assert_eq!(ahead_share([0, 0, 0]), 0.0);
        assert_eq!(ahead_share([4, 0, 0]), 0.0);
        assert_eq!(ahead_share([1, 2, 1]), 75.0);
    }
}
