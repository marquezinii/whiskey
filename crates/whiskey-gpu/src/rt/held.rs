//! The title's frees of its structure arena's ranges, held until the card has run what may
//! still use them.
//!
//! The title gives a range of its arena back with `xmem_free_bvh` as the world streams out,
//! and the arena may hand that range to the next structure at once. A free is meant to come
//! once the card is done with what lies there; here a submission of ours that builds the
//! structure, builds a top level over it or traces through it may still be on the card when
//! the free comes (Porto, from its 0.1.3, counted 569 to 597 such frees a run on an
//! RX 9060 XT, all as the world appears). The next structure's build then writes over bytes
//! that a list in flight still reads.
//!
//! So the title's own function runs for such a range only once every submission started at
//! its free has finished, the wait [`crate::host::retire`] makes for the layer's objects:
//! [`hold`] keeps the address, and [`give_held`] runs the function for those whose wait is
//! over, at the title's next free or next call into the builder. It runs on those title
//! threads and never on one of ours: it is the title's code, which takes the arena's lock.
//! The structure's record ends at the free as before (`super::end_at`); only the range's
//! return to the arena waits, so for a submission or two the arena has less room than the
//! title counts (its failed allocations are in the diagnostics report).
//!
//! An address the title frees again while its first free is held is the arena's block
//! whose first range it was (or a second free): the held free goes first, in the title's
//! order ([`take`]). A block of ours the title frees takes back the held frees inside it
//! first, while its arena is current ([`within`]). A held range the arena no longer has
//! handed out, or that lies in no arena (the arena gone), is let be.
//!
//! `WHISKEY_RT_HOLD_FREES=0` (or `off`) gives each range back at its free, as before. The
//! idea is Porto's (0.1.3, "Ray-tracing memory is held longer"), written here anew: Porto
//! publishes no source.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Frees held, oldest first: the last submission started at the free, and the address.
/// Submissions are counted by `crate::host` from 1.
#[derive(Default)]
pub(super) struct HeldFrees {
    held: VecDeque<(u64, u64)>,
}

impl HeldFrees {
    const fn new() -> HeldFrees {
        HeldFrees { held: VecDeque::new() }
    }

    /// Holds the free of `at`, made while submissions up to `started` had started.
    fn hold(&mut self, started: u64, at: u64) {
        self.held.push_back((started, at));
    }

    /// Takes the frees whose submissions have all finished (`finished`, the last one
    /// finished), in the order they were held. A free held behind one still waiting waits
    /// with it: the title's order is kept.
    fn due(&mut self, finished: u64) -> Vec<u64> {
        let mut out = Vec::new();
        while let Some(&(started, at)) = self.held.front() {
            if started > finished {
                break;
            }
            out.push(at);
            self.held.pop_front();
        }
        out
    }

    /// Takes the held free of `at`, if there is one.
    fn take(&mut self, at: u64) -> bool {
        match self.held.iter().position(|&(_, a)| a == at) {
            Some(i) => {
                self.held.remove(i);
                true
            }
            None => false,
        }
    }

    /// Takes the held frees of addresses in `[from, to)`, in the order they were held.
    fn within(&mut self, from: u64, to: u64) -> Vec<u64> {
        let mut out = Vec::new();
        self.held.retain(|&(_, at)| {
            let inside = (from..to).contains(&at);
            if inside {
                out.push(at);
            }
            !inside
        });
        out
    }

    fn len(&self) -> usize {
        self.held.len()
    }
}

static HELD: Mutex<HeldFrees> = Mutex::new(HeldFrees::new());

/// [`HELD`]'s length as of its last change, so that the builder's calls look at no lock
/// while nothing is held.
static HELD_N: AtomicUsize = AtomicUsize::new(0);

/// `xmem_free_bvh` as it was (`apps/whiskey`'s detour), as an address; 0 until the detour is
/// placed, and then nothing is held.
static TITLE_FREE: AtomicUsize = AtomicUsize::new(0);

/// Frees held, given back by the title's function, let be (the arena no longer had the range
/// handed out, or there is no arena), since the last report; the most held at once since the
/// start.
const HELD_FREES: usize = 0;
const GIVEN: usize = 1;
const LET_BE: usize = 2;
static COUNTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static MOST: AtomicU64 = AtomicU64::new(0);

/// Takes [`HELD`], runs `f` on it and notes its length.
fn with_held<R>(f: impl FnOnce(&mut HeldFrees) -> R) -> R {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let r = f(&mut held);
    HELD_N.store(held.len(), Ordering::Relaxed);
    r
}

/// The detour of `xmem_free_bvh` is placed: `free` is the function as it was.
pub(crate) fn title_free_is(free: usize) {
    TITLE_FREE.store(free, Ordering::Release);
}

/// `WHISKEY_RT_HOLD_FREES`, on unless `0`, `off`, `false` or blank.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = crate::perf_flags::switch("WHISKEY_RT_HOLD_FREES", true);
        if !on {
            tracing::info!(
                "host ray tracing: the title's frees of its structure arena's ranges go back at once, while the card may \
                 still use them (WHISKEY_RT_HOLD_FREES)"
            );
        }
        on
    })
}

/// The title frees the range of its arena at `at`, whose record has ended: true if the free
/// is held, and the title's function is not to run now. Held while a submission of ours that
/// started before it has not finished.
pub(super) fn hold(at: u64) -> bool {
    if TITLE_FREE.load(Ordering::Acquire) == 0 || !on() {
        return false;
    }
    let (started, finished) = crate::host::submissions();
    if started <= finished {
        return false;
    }
    let n = with_held(|h| {
        h.hold(started, at);
        h.len()
    });
    COUNTS[HELD_FREES].fetch_add(1, Ordering::Relaxed);
    MOST.fetch_max(n as u64, Ordering::Relaxed);
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        tracing::info!(
            at = format_args!("{at:#x}"),
            "host ray tracing: the title gave back a range of its structure arena while a submission of ours that \
             may use it was on the card; such ranges go back to the arena once the card has run those submissions \
             (WHISKEY_RT_HOLD_FREES=0: at once; said once)"
        );
    });
    true
}

/// Gives the frees whose submissions have finished back to the title's arena. On a title
/// thread, with no lock of `crate::rt` held (the title's function takes the arena's lock).
pub(super) fn give_held() {
    if HELD_N.load(Ordering::Relaxed) == 0 {
        return;
    }
    let finished = crate::host::finished();
    let due = with_held(|h| h.due(finished));
    give_back(due);
}

/// The title frees `at` again while its first free is held: that one goes back first, as
/// the title ordered them. As [`give_held`], on a title thread with no lock held.
pub(super) fn take(at: u64) {
    if HELD_N.load(Ordering::Relaxed) == 0 {
        return;
    }
    if with_held(|h| h.take(at)) {
        give_back(vec![at]);
    }
}

/// A block of ours in `[from, to)` is freed: the held frees inside it go back first, while
/// its arena is current. As [`give_held`].
pub(super) fn within(from: u64, to: u64) {
    if HELD_N.load(Ordering::Relaxed) == 0 {
        return;
    }
    let inside = with_held(|h| h.within(from, to));
    give_back(inside);
}

/// Runs the title's function for each of `ranges`, in order, that its arena still has handed
/// out; the others are let be (counted).
fn give_back(ranges: Vec<u64>) {
    if ranges.is_empty() {
        return;
    }
    let free = TITLE_FREE.load(Ordering::Acquire);
    for at in ranges {
        if free == 0 || !crate::bvh::in_arena(at) || crate::bvh::handed_out(at) == 0 {
            COUNTS[LET_BE].fetch_add(1, Ordering::Relaxed);
            continue;
        }
        // SAFETY: `xmem_free_bvh` as it was (the detour's trampoline), called as the title
        // calls it, on a title thread with no lock of the layer's held, for a range its arena
        // handed out, which the title freed and the arena has not had back.
        let free: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(free) };
        free(at);
        COUNTS[GIVEN].fetch_add(1, Ordering::Relaxed);
    }
}

/// The report's line (diagnostics).
#[cfg(feature = "diagnostics")]
pub(super) fn report(frames: f64) {
    let c: [u64; 3] = std::array::from_fn(|i| COUNTS[i].swap(0, Ordering::Relaxed));
    let per = |i: usize| c[i] as f64 / frames;
    tracing::debug!(
        "  host ray tracing, the title's frees of its arena's ranges held until the card has run the submissions \
         in flight at the free (WHISKEY_RT_HOLD_FREES), per frame: held {:.2}, given back {:.2}, let be (no longer \
         handed out, or no arena) {:.2}; held now {}, the most at once {}",
        per(HELD_FREES),
        per(GIVEN),
        per(LET_BE),
        HELD_N.load(Ordering::Relaxed),
        MOST.load(Ordering::Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::HeldFrees;

    #[test]
    fn a_free_waits_until_the_submissions_started_before_it_have_finished() {
        let mut h = HeldFrees::new();
        h.hold(5, 0x1000);
        assert!(h.due(4).is_empty(), "submission 5 is still on the card");
        assert_eq!(h.due(5), vec![0x1000]);
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn frees_go_back_in_the_order_the_title_made_them() {
        let mut h = HeldFrees::new();
        h.hold(5, 0x1000);
        h.hold(5, 0x3000);
        h.hold(7, 0x2000);
        assert_eq!(h.due(6), vec![0x1000, 0x3000]);
        assert_eq!(h.due(9), vec![0x2000]);
    }

    #[test]
    fn a_free_held_behind_one_still_waiting_waits_with_it() {
        // Two title threads read the count a moment apart and hold out of its order.
        let mut h = HeldFrees::new();
        h.hold(8, 0x1000);
        h.hold(7, 0x2000);
        assert!(h.due(7).is_empty());
        assert_eq!(h.due(8), vec![0x1000, 0x2000]);
    }

    #[test]
    fn a_second_free_of_a_held_address_takes_the_first_out() {
        let mut h = HeldFrees::new();
        h.hold(5, 0x1000);
        h.hold(5, 0x2000);
        assert!(h.take(0x1000));
        assert!(!h.take(0x1000), "taken once");
        assert_eq!(h.due(5), vec![0x2000]);
    }

    #[test]
    fn a_freed_block_takes_the_held_frees_inside_it_and_leaves_the_others() {
        let mut h = HeldFrees::new();
        h.hold(5, 0x1000);
        h.hold(5, 0x9000);
        h.hold(6, 0x1f00);
        h.hold(6, 0x2000);
        assert_eq!(h.within(0x1000, 0x2000), vec![0x1000, 0x1f00]);
        assert_eq!(h.due(6), vec![0x9000, 0x2000]);
    }
}
