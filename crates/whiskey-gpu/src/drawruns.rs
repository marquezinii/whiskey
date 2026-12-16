//! Diagnostics for a question of batching: how the title's draws fall into
//! runs that one indirect execution could record (`ExecuteIndirect` with a
//! command signature, the card reading each draw's arguments as the
//! console's command processor reads its packets). Changes nothing that is
//! recorded.
//!
//! A run is a stretch of draws of one host list with the same host
//! pipeline, root signature and render targets, and no other command
//! recorded between them on the thread (a barrier, a copy, a clear, a
//! dispatch, a query, a wait or a write): an indirect execution runs its
//! draws one after another with nothing between them. A draw inside a run
//! (after its first) is told by what changed on the host list since the
//! draw before it: nothing; only what a command signature can change (root
//! constants, root views, vertex and index buffers); a descriptor table too,
//! which no command signature changes; or other state (viewports, scissors,
//! the blend factor, the stencil reference, the topology, the depth bounds,
//! the descriptor heaps, state a pass of the layer's left).
//!
//! Counted in each list's draw state ([`Runs`]) and added up into the line
//! of every five seconds ([`report`]). On unless `WHISKEY_DRAW_RUNS=0`: a
//! draw costs a few compares and adds in memory the list already has at
//! hand (`crate::draw`'s benchmarks time it).

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// What changed on the host list since the draw before, a bit each
/// ([`Track::changed`]).
pub(crate) const CONSTANTS: u8 = 1;
pub(crate) const VIEWS: u8 = 2;
pub(crate) const INPUTS: u8 = 4;
pub(crate) const TABLES: u8 = 8;
pub(crate) const OTHER: u8 = 16;

/// What a draw inside a run changed, as [`Counts::inside`] counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Inside {
    Nothing,
    /// Root constants, root views, vertex or index buffers alone.
    Signature,
    /// A descriptor table, with those or alone.
    Tables,
    /// Other state.
    Other,
}

impl Inside {
    fn of(changed: u8) -> Inside {
        if changed == 0 {
            Inside::Nothing
        } else if changed & OTHER != 0 {
            Inside::Other
        } else if changed & TABLES != 0 {
            Inside::Tables
        } else {
            Inside::Signature
        }
    }
}

/// Runs of this length or longer share the histogram's last place.
pub(crate) const RUN_PLACES: usize = 256;

/// The counts, of one list ([`Runs`]) or of all ([`TOTAL`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) draws: u64,
    /// Draws whose pipeline, root signature, targets were others than the
    /// list's draw before.
    pub(crate) pipelines: u64,
    pub(crate) roots: u64,
    pub(crate) targets: u64,
    /// Runs ended, by length: `runs[n - 1]` of length n, the last place
    /// [`RUN_PLACES`] or longer.
    pub(crate) runs: [u64; RUN_PLACES],
    pub(crate) longest: u32,
    /// Draws inside a run (after its first), by [`Inside`].
    pub(crate) inside: [u64; 4],
}

impl Counts {
    pub(crate) const ZERO: Counts =
        Counts { draws: 0, pipelines: 0, roots: 0, targets: 0, runs: [0; RUN_PLACES], longest: 0, inside: [0; 4] };

    fn ended(&mut self, len: u32) {
        self.runs[(len as usize).clamp(1, RUN_PLACES) - 1] += 1;
        self.longest = self.longest.max(len);
    }

    fn add(&mut self, other: &Counts) {
        self.draws += other.draws;
        self.pipelines += other.pipelines;
        self.roots += other.roots;
        self.targets += other.targets;
        for (a, b) in self.runs.iter_mut().zip(&other.runs) {
            *a += b;
        }
        self.longest = self.longest.max(other.longest);
        for (a, b) in self.inside.iter_mut().zip(&other.inside) {
            *a += b;
        }
    }

    /// Runs ended.
    pub(crate) fn run_count(&self) -> u64 {
        self.runs.iter().sum()
    }

    /// The median run's length, and whether it is [`RUN_PLACES`] or more
    /// (the histogram's last place); none without runs.
    pub(crate) fn median(&self) -> Option<(u32, bool)> {
        let total = self.run_count();
        if total == 0 {
            return None;
        }
        let half = total.div_ceil(2);
        let mut seen = 0;
        for (i, &n) in self.runs.iter().enumerate() {
            seen += n;
            if seen >= half {
                return Some((i as u32 + 1, i + 1 == RUN_PLACES));
            }
        }
        None
    }
}

/// The key a draw is run with: host pipeline, root signature and targets
/// (`crate::draw::State`'s numbers for them).
pub(crate) type Key = (usize, usize, u64);

/// A list's run so far, kept in its draw state.
#[derive(Default)]
pub(crate) struct Track {
    /// The key of the list's draw before; none before its first.
    last: Option<Key>,
    /// Draws in the run so far (0: none open).
    run: u32,
    /// What changed on the host list since the draw before.
    changed: u8,
    /// The recording thread's count of other commands at the draw before
    /// ([`others`]).
    others: u64,
}

impl Track {
    /// `what` ([`CONSTANTS`], ...) changed on the host list.
    pub(crate) fn changed(&mut self, what: u8) {
        self.changed |= what;
    }

    /// A draw recorded on the host list with `key`, the recording thread's
    /// count of other commands `others`: counted into `c`.
    pub(crate) fn draw(&mut self, key: Key, others: u64, c: &mut Counts) {
        c.draws += 1;
        let changed = std::mem::take(&mut self.changed);
        let between = std::mem::replace(&mut self.others, others) != others;
        if let Some(last) = self.last {
            if last == key && !between && self.run > 0 {
                self.run += 1;
                c.inside[Inside::of(changed) as usize] += 1;
                return;
            }
            c.pipelines += u64::from(last.0 != key.0);
            c.roots += u64::from(last.1 != key.1);
            c.targets += u64::from(last.2 != key.2);
        }
        self.end(c);
        self.last = Some(key);
        self.run = 1;
    }

    /// The open run ends here (the host list ends, or something not of the
    /// title's recorded into it); the key stays for the next draw's compare.
    pub(crate) fn end(&mut self, c: &mut Counts) {
        if self.run > 0 {
            c.ended(self.run);
            self.run = 0;
        }
    }

    /// The list is reset or let go: its run ends, and nothing of it is kept.
    pub(crate) fn forget(&mut self, c: &mut Counts) {
        self.end(c);
        *self = Track::default();
    }
}

/// Draws a list counts before it adds its counts up.
const TOGETHER: u32 = 1024;

/// A list's run so far and its counts not yet in [`TOTAL`], kept in its
/// draw state: a draw counts into memory the list's recording thread has at
/// hand, no thread-local or shared memory but the thread's count of other
/// commands.
pub(crate) struct Runs {
    track: Track,
    counts: Counts,
    /// Draws counted since the counts last went to [`TOTAL`].
    events: u32,
}

impl Default for Runs {
    fn default() -> Runs {
        Runs { track: Track::default(), counts: Counts::ZERO, events: 0 }
    }
}

impl Runs {
    /// `what` ([`CONSTANTS`], ...) changed on the host list.
    #[inline]
    pub(crate) fn changed(&mut self, what: u8) {
        self.track.changed(what);
    }

    fn flush(&mut self) {
        TOTAL.lock().unwrap_or_else(|e| e.into_inner()).add(&self.counts);
        self.counts = Counts::ZERO;
        self.events = 0;
    }
}

thread_local! {
    /// Commands other than draws and state recorded on this thread ([`other`]).
    static OTHERS: Cell<u64> = const { Cell::new(0) };
}

static TOTAL: Mutex<Counts> = Mutex::new(Counts::ZERO);

/// Whether runs are counted: `WHISKEY_DRAW_RUNS=0` turns it off.
pub(crate) fn on() -> bool {
    static ON: AtomicU8 = AtomicU8::new(0);
    match ON.load(Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let on = std::env::var("WHISKEY_DRAW_RUNS").map_or(true, |v| v.trim() != "0");
            ON.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
    }
}

/// A command that is neither a draw nor state for one was recorded on this
/// thread: the open runs of its lists end at their next draw.
#[inline]
pub(crate) fn other() {
    OTHERS.with(|o| o.set(o.get() + 1));
}

/// A draw recorded with `key` on the list of `runs` follows.
pub(crate) fn drawn(runs: &mut Runs, key: Key) {
    if !on() {
        return;
    }
    let others = OTHERS.with(Cell::get);
    runs.track.draw(key, others, &mut runs.counts);
    runs.events += 1;
    if runs.events >= TOGETHER {
        runs.flush();
    }
}

/// [`Track::end`].
pub(crate) fn end(runs: &mut Runs) {
    runs.track.end(&mut runs.counts);
}

/// [`Track::forget`]; the list's counts go to [`TOTAL`].
pub(crate) fn forget(runs: &mut Runs) {
    runs.track.forget(&mut runs.counts);
    if runs.events > 0 {
        runs.flush();
    }
}

/// The 5-second line: the counts since the last, per frame of `frames`.
/// The draws and runs are those recorded one by one on the host (an
/// indirect execution of the title's is not among them, and ends a run).
/// A list's counts come in when it is reset, or every [`TOGETHER`] draws:
/// those of a list recorded across the line's moment come in the next.
pub(crate) fn report(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let c =std::mem::replace(&mut *TOTAL.lock().unwrap_or_else(|e| e.into_inner()), Counts::ZERO);
    if c.draws == 0 {
        return;
    }
    let per = |n: u64| n as f64 / frames;
    let runs = c.run_count();
    let median = match c.median() {
        Some((n, true)) => format!("{n} or more"),
        Some((n, false)) => n.to_string(),
        None => "none".to_owned(),
    };
    let inside: u64 = c.inside.iter().sum();
    let share = |n: u64| if inside == 0 { 0.0 } else { 100.0 * n as f64 / inside as f64 };
    tracing::info!(
        "draw runs (for batching by indirect execution): {:.0} draws a frame; changes of pipeline {:.0}, of render \
         targets {:.0}, of root signature {:.0} a frame; runs of draws with the same pipeline, targets and root \
         signature and no other command between them: {:.0} a frame, median {median}, mean {:.1}, longest {}; of the \
         draws inside a run (after its first): {:.0}% change nothing, {:.0}% only root constants, root views or \
         vertex/index buffers (what a command signature can change), {:.0}% a descriptor table, {:.0}% other state \
         (WHISKEY_DRAW_RUNS=0 turns this off)",
        per(c.draws),
        per(c.pipelines),
        per(c.targets),
        per(c.roots),
        per(runs),
        if runs == 0 { 0.0 } else { (c.draws as f64) / runs as f64 },
        c.longest,
        share(c.inside[Inside::Nothing as usize]),
        share(c.inside[Inside::Signature as usize]),
        share(c.inside[Inside::Tables as usize]),
        share(c.inside[Inside::Other as usize]),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Key = (1, 10, 100);
    const B: Key = (2, 10, 100);
    const C: Key = (2, 10, 200);

    /// The draws of one list with these keys, each after these changes
    /// and with the thread's count of other commands at it; the list then
    /// reset.
    fn counted(draws: &[(Key, u8, u64)]) -> Counts {
        let (mut t, mut c) = (Track::default(), Counts::ZERO);
        for &(key, changed, others) in draws {
            t.changed(changed);
            t.draw(key, others, &mut c);
        }
        t.forget(&mut c);
        c
    }

    #[test]
    fn draws_with_one_key_and_nothing_between_are_one_run() {
        let c = counted(&[(A, 0, 0), (A, 0, 0), (A, CONSTANTS, 0), (A, 0, 0)]);
        assert_eq!((c.draws, c.run_count(), c.longest), (4, 1, 4));
        assert_eq!(c.runs[3], 1);
        assert_eq!((c.pipelines, c.roots, c.targets), (0, 0, 0));
        assert_eq!(c.inside, [2, 1, 0, 0]);
    }

    #[test]
    fn a_change_of_pipeline_or_targets_ends_the_run_and_is_counted() {
        let c = counted(&[(A, 0, 0), (A, 0, 0), (B, 0, 0), (C, 0, 0), (C, 0, 0), (C, 0, 0)]);
        assert_eq!(c.run_count(), 3);
        assert_eq!((c.runs[0], c.runs[1], c.runs[2]), (1, 1, 1));
        assert_eq!((c.pipelines, c.roots, c.targets), (1, 0, 1));
        assert_eq!(c.longest, 3);
    }

    #[test]
    fn another_command_between_two_draws_ends_the_run_and_changes_no_pipeline() {
        let c = counted(&[(A, 0, 0), (A, 0, 0), (A, 0, 1), (A, 0, 1)]);
        assert_eq!((c.run_count(), c.runs[1]), (2, 2));
        assert_eq!(c.pipelines, 0);
    }

    #[test]
    fn a_draw_inside_a_run_is_told_by_the_most_it_changed() {
        let c = counted(&[
            (A, 0, 0),
            (A, CONSTANTS | VIEWS | INPUTS, 0),
            (A, TABLES | CONSTANTS, 0),
            (A, OTHER | TABLES, 0),
            (A, 0, 0),
        ]);
        assert_eq!(c.inside, [1, 1, 1, 1]);
    }

    #[test]
    fn what_changed_before_a_runs_first_draw_is_not_counted_inside_it() {
        let c = counted(&[(A, 0, 0), (B, OTHER, 0), (B, 0, 0)]);
        assert_eq!(c.inside, [1, 0, 0, 0]);
    }

    #[test]
    fn the_median_run_is_found_in_the_histogram() {
        let mut c = Counts::ZERO;
        for len in [1, 1, 2, 5, 9] {
            c.ended(len);
        }
        assert_eq!(c.median(), Some((2, false)));
        assert_eq!(c.longest, 9);
        let mut long = Counts::ZERO;
        long.ended(3);
        long.ended(1000);
        long.ended(2000);
        assert_eq!(long.median(), Some((RUN_PLACES as u32, true)));
        assert_eq!(long.longest, 2000);
        assert_eq!(Counts::ZERO.median(), None);
    }

    #[test]
    fn a_reset_list_starts_with_no_key_and_counts_no_change() {
        let (mut t, mut c) = (Track::default(), Counts::ZERO);
        t.draw(A, 0, &mut c);
        t.forget(&mut c);
        t.draw(B, 0, &mut c);
        t.forget(&mut c);
        assert_eq!((c.pipelines, c.run_count()), (0, 2));
    }

    #[test]
    fn counts_added_up_keep_the_longest_and_every_place() {
        let mut a = counted(&[(A, 0, 0), (A, 0, 0)]);
        let b = counted(&[(B, 0, 0), (B, 0, 0), (B, 0, 0)]);
        a.add(&b);
        assert_eq!((a.draws, a.run_count(), a.longest, a.runs[1], a.runs[2]), (5, 2, 3, 1, 1));
    }
}
