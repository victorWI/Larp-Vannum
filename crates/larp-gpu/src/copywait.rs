//! Larp-Vannum, `LARP_COPY_WAIT_ON_CPU=1` (a test, off by default): the processor waits for
//! the copy queue in place of the graphics queue, where the card has work enough ahead.
//!
//! The bytes the title wrote for a submission go up on the copy queue just ahead of it, and
//! the graphics queue is told to wait for them (`crate::host` `behind_copies`), about six
//! times a frame. A measuring run on an RX 6650 XT (0.5.17, `LARP_CARD_TIMES`) had 1.7 ms a
//! frame of the graphics queue standing still behind those waits. Half was where the
//! processor had just sent the submission and the copies were still running: the card had
//! caught up and waited for the bytes, whatever the queue. The other half was in about four
//! and a half stretches a frame before submissions sent 13 ms on average before the card got
//! to them, by when the copies had long run: 0.19 ms each, against 0.09 ms between
//! submissions with no wait put on the queue. What a wait for another queue costs there is
//! the system's, not the copies'.
//!
//! With the switch on, when the graphics queue still has the two submissions before this one
//! to run, the submitting thread waits up to [`LIMIT`] for the copy queue's fence before it
//! sends the submission: it looks for [`SPIN`], then sleeps on an event that either fence sets,
//! the copies' or the card's at the submission before last. Where the copies are done by then,
//! the wait the queue would be told to make is one the fence has reached, and `behind_copies`
//! puts none, as it does now whenever the copies are done before the submission is sent; the
//! submission goes as one with no wait. Where the card gets as far as the submission before
//! last, or the time is up, the submission goes behind a wait on the queue as before. Not
//! tried at all where the copy queue was itself told to wait for the card that far, or for
//! tile mappings not made yet ([`copy_queue_behind_card`]): its copies cannot win then.
//!
//! What it does not change: the order of anything. The graphics queue runs nothing of the
//! submission before the copy queue has run every copy sent so far: either the processor saw
//! the fence there before the submission was sent, or the queue waits for it. The same test
//! of the fence decides both (`behind_copies`), on the value of the copies sent last. The
//! title's fences, the copy queue's own waits and the lists' lifetimes are as they were.
//!
//! What it costs: the submitting thread's time (the title's own with `LARP_SUBMIT_AHEAD`
//! off), under the submission lock, at most [`LIMIT`] and a timer tick a submission, asleep but
//! for [`SPIN`], and only while the card is two submissions behind: a card that far behind
//! does not run out of work in that time. The report ([`report`], with `LARP_CARD_TIMES`, on
//! the copy queue's line) says how many waits the processor took off the queue, how many it
//! did not try, and the submitting thread's milliseconds. The card's times say the rest: a submission that went with no wait is counted
//! under "a submission sent and not begun, no wait put on the queue" instead of "behind a
//! wait for the copy queue".

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// The switch.
pub(crate) const SWITCH: &str = "LARP_COPY_WAIT_ON_CPU";

/// Whether the switch is on. Read once.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = wanted(std::env::var("LARP_COPY_WAIT_ON_CPU").ok().as_deref());
        if on {
            tracing::info!(
                "copy waits on the processor ({SWITCH}=1): where the graphics queue has two submissions ahead, the \
                 processor waits up to {} ms for the copies before it sends one",
                LIMIT.as_secs_f64() * 1e3
            );
        }
        on
    })
}

fn wanted(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// The longest the processor looks at the copy queue's fence for one submission.
pub(crate) const LIMIT: Duration = Duration::from_millis(1);

/// The graphics queue's fence as it was signalled last before each of the last two
/// submissions' lists ([`Ahead::note`]): the older first.
pub(crate) struct Ahead {
    before: [AtomicU64; 2],
}

impl Ahead {
    pub(crate) const fn new() -> Self {
        Ahead { before: [AtomicU64::new(0), AtomicU64::new(0)] }
    }

    /// A submission is about to go to the graphics queue, whose fence was signalled last at
    /// `signalled`: the value the card has to pass before it runs any of the submission
    /// before last, which the processor may wait for the copies while the card has not
    /// (0: none). Under the submission lock.
    pub(crate) fn note(&self, signalled: u64) -> u64 {
        let older = self.before[1].swap(signalled, Relaxed);
        self.before[0].swap(older, Relaxed)
    }
}

/// What the processor does next while it waits for the copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The copies are done: the submission goes with no wait for them.
    Done,
    /// Look again.
    Again,
    /// The card is close to the submission, or the time is up: the queue waits.
    Queue,
}

/// The next step, after `waited`: whether the copy queue's fence reached the copies,
/// whether the graphics queue's has reached `ahead` ([`Ahead::note`]).
pub(crate) fn step(copies_done: bool, card_at: u64, ahead: u64, waited: Duration) -> Step {
    if copies_done {
        Step::Done
    } else if ahead == 0 || card_at >= ahead || waited >= LIMIT {
        Step::Queue
    } else {
        Step::Again
    }
}

/// How long the processor looks at the fences before it sleeps on them.
const SPIN: Duration = Duration::from_micros(5);

/// Since the last report: waits the processor took off the queue, waits it handed back, waits
/// it did not try for the copy queue's own wait for the card ([`copy_queue_behind_card`]), and
/// the microseconds it spent on the first two.
static DONE: AtomicU64 = AtomicU64::new(0);
static HANDED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static SPENT_US: AtomicU64 = AtomicU64::new(0);

/// Whether the copy queue itself waits for the graphics queue where its copies cannot be done
/// before the card reaches `ahead` ([`Ahead::note`]): for a graphics fence value `marks` the
/// card (at `card_at`) has not reached, at or past `ahead` (the heap scatter's and the uploads
/// in the submissions' own calls, `crate::host` `copies_behind_uploads`), or for tile mappings
/// whose fence has not got there (`tiles_pending`, another fence of the graphics queue's, with
/// no order against `ahead` known). Then the processor does not wait; counted where it would have.
pub(crate) fn copy_queue_behind_card(marks: u64, card_at: u64, ahead: u64, tiles_pending: bool) -> bool {
    let behind = tiles_pending || (marks > card_at && marks >= ahead);
    if behind && ahead != 0 && card_at < ahead {
        SKIPPED.fetch_add(1, Relaxed);
    }
    behind
}

/// Waits for the copies on the processor, as [`step`] says: whether they are done. `copies_done`
/// and `card_at` read the two fences; after a few microseconds of looking, `sleep` sleeps until
/// either fence moves or the time given is up (false: it cannot, and the queue waits).
pub(crate) fn wait(
    ahead: u64,
    copies_done: impl Fn() -> bool,
    card_at: impl Fn() -> u64,
    mut sleep: impl FnMut(Duration) -> bool,
) -> bool {
    if ahead == 0 || card_at() >= ahead {
        // The card is near: as before, not counted.
        return false;
    }
    let started = Instant::now();
    let done = loop {
        let waited = started.elapsed();
        match step(copies_done(), card_at(), ahead, waited) {
            Step::Done => break true,
            Step::Queue => break false,
            Step::Again if waited < SPIN => std::hint::spin_loop(),
            Step::Again => {
                if !sleep(LIMIT.saturating_sub(waited)) {
                    break false;
                }
            }
        }
    };
    SPENT_US.fetch_add(started.elapsed().as_micros() as u64, Relaxed);
    (if done { &DONE } else { &HANDED }).fetch_add(1, Relaxed);
    done
}

/// Before the copy queue's line (`crate::host` `copy_line`), over `frames`: at info where the
/// card's times are asked for (`shown`).
pub(crate) fn report(frames: f64, shown: bool) {
    if !on() {
        return;
    }
    let (done, handed, skipped) = (DONE.swap(0, Relaxed), HANDED.swap(0, Relaxed), SKIPPED.swap(0, Relaxed));
    let us = SPENT_US.swap(0, Relaxed);
    if done + handed + skipped == 0 && !shown {
        return;
    }
    let n = |v: u64| v as f64 / frames.max(1.0);
    let line = format!(
        "copy waits on the processor ({SWITCH}), per frame: {:.1} copies done before the submission went (no wait \
         on the queue), {:.1} handed to the queue (the card near or {} ms up), {:.1} not tried (the copy queue \
         waits for the card); {:.3} ms of the submitting thread, {:.3} ms a wait tried",
        n(done),
        n(handed),
        LIMIT.as_secs_f64() * 1e3,
        n(skipped),
        n(us) / 1e3,
        us as f64 / 1e3 / (done + handed).max(1) as f64,
    );
    if shown {
        tracing::info!("{line}");
    } else {
        tracing::debug!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_for_with_the_usual_words() {
        for v in [None, Some(""), Some("0"), Some("off"), Some("2")] {
            assert!(!wanted(v), "{v:?}");
        }
        for v in ["1", " on ", "TRUE", "yes"] {
            assert!(wanted(Some(v)), "{v}");
        }
    }

    #[test]
    fn the_card_two_submissions_behind() {
        let ahead = Ahead::new();
        // No submission before: nothing to wait behind.
        assert_eq!(ahead.note(10), 0);
        assert_eq!(ahead.note(14), 0);
        // The third waits while the card has not passed what came before the first.
        assert_eq!(ahead.note(20), 10);
        assert_eq!(ahead.note(21), 14);
    }

    #[test]
    fn the_queue_waits_unless_the_copies_are_done_in_time() {
        let short = Duration::from_micros(10);
        assert_eq!(step(true, 0, 10, short), Step::Done);
        // Done counts even at the limit and with the card near.
        assert_eq!(step(true, 10, 10, LIMIT), Step::Done);
        assert_eq!(step(false, 9, 10, short), Step::Again);
        assert_eq!(step(false, 10, 10, short), Step::Queue);
        assert_eq!(step(false, 9, 10, LIMIT), Step::Queue);
        assert_eq!(step(false, 0, 0, short), Step::Queue);
    }

    #[test]
    fn the_processor_waits_only_while_the_card_is_behind() {
        use std::cell::Cell;
        let no_sleep = |_: Duration| -> bool { panic!("no sleep") };
        // The card near: no look at the copies.
        assert!(!wait(10, || panic!("not looked at"), || 10, no_sleep));
        assert!(!wait(0, || panic!("not looked at"), || 0, no_sleep));
        // The copies done on the third look.
        let looks = Cell::new(0);
        assert!(wait(10, || {
            looks.set(looks.get() + 1);
            looks.get() == 3
        }, || 5, |_| true));
        // The card reaches the submission before last first.
        let card = Cell::new(5);
        assert!(!wait(10, || false, || {
            card.set(card.get() + 1);
            card.get()
        }, |_| true));
        assert!(card.get() >= 10);
        // Neither: the time is up.
        let (started, sleeps) = (Instant::now(), Cell::new(0));
        assert!(!wait(10, || false, || 5, |left| {
            assert!(left <= LIMIT);
            sleeps.set(sleeps.get() + 1);
            std::thread::sleep(left);
            true
        }));
        assert!(started.elapsed() >= LIMIT && sleeps.get() >= 1);
        // Sleeping that fails hands the wait to the queue at once.
        assert!(!wait(10, || false, || 5, |_| false));
    }

    #[test]
    fn not_tried_where_the_copy_queue_waits_for_the_card_past_the_point() {
        // A mark the card has passed, or one below the point: the copies can still be done first.
        assert!(!copy_queue_behind_card(7, 8, 10, false));
        assert!(!copy_queue_behind_card(9, 8, 10, false));
        // At or past the point and not reached.
        assert!(copy_queue_behind_card(10, 8, 10, false));
        assert!(copy_queue_behind_card(12, 8, 10, false));
        // Tile mappings not made yet, whatever the marks.
        assert!(copy_queue_behind_card(0, 8, 10, true));
    }
}
