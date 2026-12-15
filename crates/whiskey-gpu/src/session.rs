//! What a run was like, kept from start to end at the cost of an atomic add
//! per frame: every frame's time in a histogram of tenths of a millisecond,
//! from which [`summary`] says, when the title ends, the mean rate, the
//! slowest hundredth and thousandth of frames (as the mean of those frames,
//! as the performance panel figures them), the longest frame and the
//! hitches. One line in the log per run lets two builds be compared on the
//! same PC from what players actually played, not from one minute on screen.
//!
//! It also keeps the layer's state where a crash report can read it without
//! a lock ([`crash_note`]): the frame, the card's memory at the last look,
//! and the host pipelines made and being made.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Buckets of a tenth of a millisecond, the last of them every frame from
/// 199.9 ms on, whose time in all [`LONG_US`] keeps too.
const BUCKETS: usize = 2000;
const BUCKET_US: u64 = 100;

static TIMES: [AtomicU32; BUCKETS] = [const { AtomicU32::new(0) }; BUCKETS];
/// Frames, and their time in all, in microseconds.
static FRAMES: AtomicU64 = AtomicU64::new(0);
static TOTAL_US: AtomicU64 = AtomicU64::new(0);
/// The longest frame, and the time in all of those in the last bucket.
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static LONG_US: AtomicU64 = AtomicU64::new(0);

/// A frame was presented `interval` after the one before it.
pub(crate) fn frame(interval: Duration) {
    let us = interval.as_micros().min(u128::from(u64::MAX)) as u64;
    // The first frames of a run come seconds apart while it loads: they are
    // a loading screen's, not the game's, and the rate is not theirs to say.
    // Two seconds or more is loading, whenever it comes.
    if us >= 2_000_000 {
        return;
    }
    let at = ((us / BUCKET_US) as usize).min(BUCKETS - 1);
    TIMES[at].fetch_add(1, Relaxed);
    if at == BUCKETS - 1 {
        LONG_US.fetch_add(us, Relaxed);
    }
    FRAMES.fetch_add(1, Relaxed);
    TOTAL_US.fetch_add(us, Relaxed);
    LONGEST_US.fetch_max(us, Relaxed);
}

/// The figures of a run so far, in milliseconds where they are times.
#[derive(Debug, Clone, PartialEq)]
pub struct Figures {
    pub frames: u64,
    pub seconds: f64,
    pub mean_fps: f64,
    /// The mean time of the slowest hundredth and thousandth of frames.
    pub low_1: f64,
    pub low_01: f64,
    pub longest: f64,
    /// Frames of more than twice the mean frame's time, and of 100 ms or more.
    pub hitches: u64,
    pub long: u64,
    /// The median frame's time, and the frames of more than twice it: the
    /// mean moves with the hitches it counts, the median hardly does.
    pub median: f64,
    pub past_twice_median: u64,
}

/// The figures from a histogram like [`TIMES`] (`counts`), the frames' time
/// in all and that of the last bucket's frames, and the longest frame.
fn figures(counts: &[u32], total_us: u64, long_us: u64, longest_us: u64) -> Option<Figures> {
    let frames: u64 = counts.iter().map(|&c| u64::from(c)).sum();
    if frames == 0 || total_us == 0 {
        return None;
    }
    let last = counts.len() - 1;
    let mid = |i: usize| (i as f64 + 0.5) * BUCKET_US as f64;
    // A bucket's frames' mean time: its middle, or for the last bucket the
    // time its frames had.
    let mean_of = |i: usize| {
        if i == last && counts[last] > 0 { long_us as f64 / f64::from(counts[last]) } else { mid(i) }
    };
    // The mean of the slowest `share` of frames, from the slowest bucket down.
    let low = |share: f64| {
        let mut want = ((frames as f64 * share).ceil() as u64).max(1);
        let (mut sum, mut took) = (0.0, 0u64);
        for i in (0..counts.len()).rev() {
            let n = u64::from(counts[i]).min(want);
            sum += n as f64 * mean_of(i);
            took += n;
            want -= n;
            if want == 0 {
                break;
            }
        }
        sum / took.max(1) as f64 / 1000.0
    };
    let mean_us = total_us as f64 / frames as f64;
    let hitches = counts
        .iter()
        .enumerate()
        .filter(|&(i, _)| i as f64 * BUCKET_US as f64 >= 2.0 * mean_us)
        .map(|(_, &c)| u64::from(c))
        .sum();
    let long = counts[(100_000 / BUCKET_US) as usize..].iter().map(|&c| u64::from(c)).sum();
    // The median's bucket: the first at which half the frames are counted.
    let (mut seen, mut median_at) = (0u64, last);
    for (i, &c) in counts.iter().enumerate() {
        seen += u64::from(c);
        if seen * 2 >= frames {
            median_at = i;
            break;
        }
    }
    let median_us = mean_of(median_at);
    let past_twice_median = counts
        .iter()
        .enumerate()
        .filter(|&(i, _)| i as f64 * BUCKET_US as f64 >= 2.0 * median_us)
        .map(|(_, &c)| u64::from(c))
        .sum();
    Some(Figures {
        frames,
        seconds: total_us as f64 / 1e6,
        mean_fps: 1e6 / mean_us,
        low_1: low(0.01),
        low_01: low(0.001),
        longest: longest_us as f64 / 1000.0,
        hitches,
        long,
        median: median_us / 1000.0,
        past_twice_median,
    })
}

/// What a window of frames was like (the log's line every few seconds,
/// `crate::host`'s meter), from the times between their presents in
/// microseconds, shortest first: the lows as [`figures`] has them (the mean
/// of the slowest `share`, one frame at least), the median and the longest,
/// in milliseconds, and the frames of more than twice the median.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Window {
    pub low_1: f64,
    pub low_01: f64,
    pub median: f64,
    pub longest: f64,
    pub past_twice_median: usize,
}

/// [`Window`] of `sorted` (shortest first); none for no frames. No
/// allocation: the caller sorts what it already keeps.
pub(crate) fn window(sorted: &[u32]) -> Option<Window> {
    let (&longest, n) = (sorted.last()?, sorted.len());
    let low = |share: f64| {
        let k = ((n as f64 * share).ceil() as usize).clamp(1, n);
        sorted[n - k..].iter().map(|&us| f64::from(us)).sum::<f64>() / k as f64 / 1000.0
    };
    let median = sorted[n / 2];
    // The first frame past twice the median, and all after it.
    let past = n - sorted.partition_point(|&us| u64::from(us) <= 2 * u64::from(median));
    Some(Window {
        low_1: low(0.01),
        low_01: low(0.001),
        median: f64::from(median) / 1000.0,
        longest: f64::from(longest) / 1000.0,
        past_twice_median: past,
    })
}

/// The run's figures so far, if it has had a frame.
pub fn figures_now() -> Option<Figures> {
    let counts: Vec<u32> = TIMES.iter().map(|c| c.load(Relaxed)).collect();
    figures(&counts, TOTAL_US.load(Relaxed), LONG_US.load(Relaxed), LONGEST_US.load(Relaxed))
}

/// One line for the log saying what the run was like, if it had frames.
pub fn summary() -> Option<String> {
    let f = figures_now()?;
    let [made, loaded, _, _] = crate::pipeline::host_counts();
    Some(format!(
        "whiskey: this run: {} frames in {:.0} s, mean {:.1} fps ({:.2} ms); slowest 1% {:.2} ms ({:.1} fps), \
         slowest 0.1% {:.2} ms ({:.1} fps), longest {:.1} ms; {} hitches past twice the mean, {} frames past twice \
         the median ({:.2} ms), {} frames of 100 ms or more; host pipelines {made} made here and {loaded} loaded from \
         disk",
        f.frames,
        f.seconds,
        f.mean_fps,
        1000.0 / f.mean_fps,
        f.low_1,
        1000.0 / f.low_1,
        f.low_01,
        1000.0 / f.low_01,
        f.longest,
        f.hitches,
        f.past_twice_median,
        f.median,
        f.long,
    ))
}

/// The card's memory at the last look, in bytes: its budget and use, and the
/// use of the PC's memory shared with it.
static CARD_MEMORY: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Notes the card's memory as last looked at.
pub(crate) fn card_memory(budget: u64, used: u64, shared_used: u64) {
    for (slot, v) in CARD_MEMORY.iter().zip([budget, used, shared_used]) {
        slot.store(v, Relaxed);
    }
}

/// The layer's state for a crash report: read from atomics only, so it can
/// be said from a thread that faulted holding any of the layer's locks.
pub fn crash_note() -> String {
    let [made, loaded, making, waiting] = crate::pipeline::host_counts();
    let [budget, used, shared] = CARD_MEMORY.each_ref().map(|v| v.load(Relaxed) >> 20);
    let mut note = format!(
        "  layer: frame {}; host pipelines {made} made, {loaded} loaded, {making} being made, {waiting} waiting; \
         card memory {used} of {budget} MB budget, {shared} MB of the PC's shared",
        crate::frame::current()
    );
    if let Some(f) = figures_now() {
        note.push_str(&format!("; {:.1} fps mean over {:.0} s, longest frame {:.1} ms", f.mean_fps, f.seconds, f.longest));
    }
    note.push('\n');
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    fn histogram(frames: &[(u64, u32)]) -> (Vec<u32>, u64, u64, u64) {
        let mut counts = vec![0u32; BUCKETS];
        let (mut total, mut long, mut longest) = (0, 0, 0);
        for &(us, n) in frames {
            let at = ((us / BUCKET_US) as usize).min(BUCKETS - 1);
            counts[at] += n;
            total += us * u64::from(n);
            if at == BUCKETS - 1 {
                long += us * u64::from(n);
            }
            longest = longest.max(us);
        }
        (counts, total, long, longest)
    }

    #[test]
    fn a_steady_run_has_its_lows_at_its_mean() {
        let (c, t, l, m) = histogram(&[(33_350, 1000)]);
        let f = figures(&c, t, l, m).unwrap();
        assert!((f.mean_fps - 29.985).abs() < 0.01, "{f:?}");
        assert!((f.low_1 - 33.35).abs() < 0.06 && (f.low_01 - 33.35).abs() < 0.06, "{f:?}");
        assert_eq!((f.hitches, f.long), (0, 0));
    }

    #[test]
    fn the_slowest_hundredth_is_the_mean_of_the_slowest_frames() {
        // 990 frames of 16.7 ms and 10 of 50 ms: the slowest hundredth is
        // the ten long ones; the thousandth, one of them.
        let (c, t, l, m) = histogram(&[(16_700, 990), (50_000, 10)]);
        let f = figures(&c, t, l, m).unwrap();
        assert!((f.low_1 - 50.05).abs() < 0.06, "{f:?}");
        assert!((f.low_01 - 50.05).abs() < 0.06, "{f:?}");
        assert_eq!(f.hitches, 10);
        assert_eq!(f.long, 0);
    }

    #[test]
    fn frames_past_the_histogram_keep_their_own_time() {
        let (c, t, l, m) = histogram(&[(16_700, 999), (900_000, 1)]);
        let f = figures(&c, t, l, m).unwrap();
        assert!((f.low_01 - 900.0).abs() < 0.01, "{f:?}");
        assert!((f.longest - 900.0).abs() < 0.01);
        assert_eq!(f.long, 1);
    }

    #[test]
    fn a_run_without_frames_says_nothing() {
        assert!(figures(&[0; BUCKETS], 0, 0, 0).is_none());
    }

    #[test]
    fn frames_past_twice_the_median_are_counted_whatever_the_mean() {
        // Many long frames raise the mean past half their time: twice the
        // mean misses them, twice the median does not.
        let (c, t, l, m) = histogram(&[(16_700, 990), (40_000, 10)]);
        let f = figures(&c, t, l, m).unwrap();
        assert!((f.median - 16.75).abs() < 0.06, "{f:?}");
        assert_eq!((f.past_twice_median, f.hitches), (10, 10), "{f:?}");
        let (c, t, l, m) = histogram(&[(16_700, 600), (40_000, 400)]);
        let f = figures(&c, t, l, m).unwrap();
        assert_eq!((f.past_twice_median, f.hitches), (400, 0), "{f:?}");
    }

    #[test]
    fn a_window_has_its_lows_its_median_and_the_frames_past_twice_it() {
        let mut times: Vec<u32> = vec![16_700; 297];
        times.extend([40_000, 50_000, 90_000]);
        times.sort_unstable();
        let w = window(&times).unwrap();
        // 300 frames: the slowest hundredth is the three long ones, the
        // thousandth the longest alone.
        assert!((w.low_1 - 60.0).abs() < 1e-9, "{w:?}");
        assert!((w.low_01 - 90.0).abs() < 1e-9, "{w:?}");
        assert!((w.median - 16.7).abs() < 1e-9 && (w.longest - 90.0).abs() < 1e-9);
        assert_eq!(w.past_twice_median, 3);
    }

    #[test]
    fn a_frame_of_exactly_twice_the_median_is_not_past_it() {
        let w = window(&[10_000, 10_000, 10_000, 20_000]).unwrap();
        assert_eq!(w.past_twice_median, 0);
        assert!(window(&[]).is_none());
        let one = window(&[33_000]).unwrap();
        assert_eq!((one.low_1, one.low_01, one.past_twice_median), (33.0, 33.0, 0));
    }
}
