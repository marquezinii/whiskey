//! Draws and dispatches that run no work (`WHISKEY_SKIP_EMPTY_WORK=1`, off by default).
//!
//! D3D12 defines a `DrawInstanced` or `DrawIndexedInstanced` with no vertices, indices or
//! instances, a `Dispatch` with a group count of 0 in any dimension and a mesh dispatch of 0
//! groups as commands that do nothing: no vertex, pixel or thread runs, so nothing is written.
//! The layer still binds such a call's pipeline, tables, root views and descriptors, brings its
//! vertex and index buffers up to date and notes its targets' uses before the host records the
//! empty command. With the switch on, [`skip`] lets the call go before any of that.
//!
//! Why it is off: what a call that is let go of does not do is not only the command. Its
//! buffers are not brought up to date and its targets' uses are not noted at that call, but at
//! the next one that draws; a host list may then record its transitions later than it did, and
//! nothing here has been run in the title to show that no later call relies on them. A title
//! occlusion query open on the list is told of every draw (`crate::query`), so a call is never
//! let go of while one is open.
//!
//! The counters are kept with the switch off too: they say what it would let go of
//! ([`report`]).
//!
//! The idea is that of VIctory Bogdy (pull request 215, `emptywork.rs`), GPL-3.0, written anew
//! without its guards for passes this layer does not have, and for any card (it asks for an
//! AMD one).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::host::HostList;

/// The kinds of call counted, in [`COUNTS`] order (seen, then let go of).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `DrawInstanced`, `DrawIndexedInstanced`.
    Draw = 0,
    /// `Dispatch`, `DispatchX`.
    Dispatch = 1,
    /// `DispatchMesh`.
    Mesh = 2,
}

const SEEN: usize = 0;
const SKIPPED: usize = 3;

/// Since the last report: empty draws, dispatches and mesh dispatches seen; then the same,
/// let go of.
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// Whether a value of `WHISKEY_SKIP_EMPTY_WORK` (`None`: not set) asks for the cut: `1`, `on`
/// or `true`, as the layer's other switches that are off until asked for.
fn asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
}

/// The switch (read once).
fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = asked(std::env::var("WHISKEY_SKIP_EMPTY_WORK").ok().as_deref());
        if on {
            tracing::info!("draws: WHISKEY_SKIP_EMPTY_WORK=1, draws and dispatches that run no work are let go of");
        }
        on
    })
}

/// A draw that runs no vertex: no vertices (or indices), or no instances.
pub(crate) fn draw_is_empty(count: u32, instances: u32) -> bool {
    count == 0 || instances == 0
}

/// A dispatch of no thread group: a count of 0 in a dimension (in groups or in threads alike,
/// 0 threads being 0 groups).
pub(crate) fn dispatch_is_empty(groups: [u32; 3]) -> bool {
    groups.contains(&0)
}

/// Whether an empty call is let go of: the switch is on and no query is open on its list.
fn may_skip(on: bool, query_open: bool) -> bool {
    on && !query_open
}

/// An empty call of `kind` on `list` ([`draw_is_empty`], [`dispatch_is_empty`]): counted, and
/// true if it is let go of.
pub(crate) fn skip(list: &HostList, kind: Kind) -> bool {
    COUNTS[SEEN + kind as usize].fetch_add(1, Ordering::Relaxed);
    if !may_skip(enabled(), list.queries().open()) {
        return false;
    }
    COUNTS[SKIPPED + kind as usize].fetch_add(1, Ordering::Relaxed);
    true
}

/// Once a sweep (`crate::host`, once a second): every ten seconds, a line of what the empty
/// calls were since the last one, if there was any.
pub(crate) fn report(now_ms: u64) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let last = LAST.load(Ordering::Relaxed);
    if now_ms < last + 10_000 || LAST.compare_exchange(last, now_ms, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let [draws, dispatches, meshes, draws_cut, dispatches_cut, meshes_cut] =
        std::array::from_fn(|i| COUNTS[i].swap(0, Ordering::Relaxed));
    if draws + dispatches + meshes == 0 {
        return;
    }
    tracing::debug!(
        draws,
        draws_cut,
        dispatches,
        dispatches_cut,
        meshes,
        meshes_cut,
        switch = if enabled() { "WHISKEY_SKIP_EMPTY_WORK=1" } else { "off: counted only" },
        "draws: calls that run no work since the last line, and those let go of"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A title command, as the layer gets it.
    #[derive(Clone, Copy, Debug)]
    enum Cmd {
        State(u32),
        Draw { count: u32, instances: u32 },
        Dispatch([u32; 3]),
        DispatchThreads([u32; 3], [u32; 3]),
        Mesh(u32),
    }

    /// What the card is asked to run (the work of each command that runs some, with the state
    /// it runs with), with the empty calls let go of (`cut`) or not.
    fn run(list: &[Cmd], cut: bool) -> Vec<(u32, u64)> {
        let mut state = 0;
        let mut work = Vec::new();
        for &c in list {
            let (empty, units) = match c {
                Cmd::State(s) => {
                    state = s;
                    continue;
                }
                Cmd::Draw { count, instances } => (draw_is_empty(count, instances), u64::from(count) * u64::from(instances)),
                Cmd::Dispatch(g) => (dispatch_is_empty(g), g.iter().map(|&n| u64::from(n)).product()),
                Cmd::DispatchThreads(t, size) => {
                    let g: [u32; 3] = std::array::from_fn(|d| t[d].div_ceil(size[d]));
                    (dispatch_is_empty(t), g.iter().map(|&n| u64::from(n)).product())
                }
                Cmd::Mesh(x) => (x == 0, u64::from(x)),
            };
            if !(cut && empty) {
                work.push((state, units));
            }
        }
        work.retain(|&(_, units)| units != 0);
        work
    }

    #[test]
    fn empty_is_exactly_no_work() {
        let counts = [0, 1, 2, 65_535, u32::MAX];
        for &a in &counts {
            for &b in &counts {
                assert_eq!(draw_is_empty(a, b), u64::from(a) * u64::from(b) == 0, "{a} x {b}");
                for &c in &counts {
                    assert_eq!(dispatch_is_empty([a, b, c]), a == 0 || b == 0 || c == 0, "{a} {b} {c}");
                }
            }
        }
    }

    #[test]
    fn a_list_with_its_empty_calls_let_go_of_runs_what_the_whole_list_runs() {
        let list = [
            Cmd::State(1),
            Cmd::Draw { count: 3, instances: 1 },
            Cmd::Draw { count: 0, instances: 4 },
            Cmd::State(2),
            Cmd::Draw { count: 36, instances: 0 },
            Cmd::Dispatch([8, 1, 1]),
            Cmd::Dispatch([8, 0, 1]),
            Cmd::DispatchThreads([0, 4, 4], [64, 1, 1]),
            Cmd::DispatchThreads([1, 4, 4], [64, 1, 1]),
            Cmd::State(3),
            Cmd::Mesh(0),
            Cmd::Mesh(5),
        ];
        assert_eq!(run(&list, false), run(&list, true));
        assert_eq!(run(&list, true).len(), 4);
    }

    #[test]
    fn a_call_is_let_go_of_only_with_the_switch_on_and_no_query_open() {
        assert!(may_skip(true, false));
        assert!(!may_skip(false, false));
        assert!(!may_skip(true, true));
    }

    #[test]
    fn the_switch_is_off_unless_it_says_1_on_or_true() {
        for v in [None, Some(""), Some("0"), Some("off"), Some("2")] {
            assert!(!asked(v), "{v:?}");
        }
        for v in ["1", " 1 ", "on", "True"] {
            assert!(asked(Some(v)), "{v}");
        }
    }
}
