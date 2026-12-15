//! The performance panel, in the output's top right corner
//! ([`super::show_in_corner`]), made to be left on while playing. F9
//! (`whiskey_hle`'s gameinput) goes from hidden to compact, to detailed, and
//! back to hidden; `WHISKEY_PERF_OVERLAY=1` shows it compact from the start.
//! The settings menu, in the middle, shows beside it.
//!
//! Compact: the title's frame rate over the last second, large, with the
//! rate frame generation presents at while it runs, and the frame time; a
//! graph of the last frames' times with a dashed line at the time the title
//! is paced at, hitches in amber; the slowest hundredth and thousandth of
//! the last minute's frames; gauges of how busy the card and the processor
//! are and of the card's and the PC's memory; and, while any are being
//! made, the shaders being compiled. Detailed adds the whole run's figures
//! (`crate::session`), the longest frame and the hitches of the last minute,
//! the pace, what a frame copies, the pipelines made, the PC's memory shared
//! with the card, and what of the card's memory each of the layer's pools
//! holds (`crate::hostmem`).
//!
//! Hidden, a present reads one atomic here. Shown, each of the title's
//! frames at the host's present notes its time ([`frame`]), and four times a
//! second the panel is made anew from counts kept elsewhere: atomics, the
//! frame line's per-second figures ([`second`]) and the system's memory and
//! processor-time queries; no lock of the submission path is taken.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Presses of F9 so far: the panel is hidden, compact or detailed as this is
/// 0, 1 or 2 modulo 3; [`UNREAD`] until the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let on = std::env::var("WHISKEY_PERF_OVERLAY").is_ok_and(|v| !matches!(v.trim(), "" | "0"));
    let _ = TOGGLES.compare_exchange(UNREAD, u32::from(on), Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// What the panel is at a count of presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hidden,
    Compact,
    Detailed,
}

fn mode(toggles: u32) -> Mode {
    match toggles % 3 {
        0 => Mode::Hidden,
        1 => Mode::Compact,
        _ => Mode::Detailed,
    }
}

/// F9: shows the panel compact if it is hidden, detailed if it is compact,
/// and hides it if it is detailed.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let _sampler = sampler::lock();
    if mode(TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1)) == Mode::Hidden {
        super::hide_corner();
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Frames shown by a present beyond the one it was given: those Streamline's
/// frame generation adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy share in percent, and the megabytes of title
/// memory a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: f64, copied_mb: f64) {
    BUSY.store((busy_percent as f32).to_bits(), Ordering::Relaxed);
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

pub(crate) use sampler::frame;

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use super::super::{Band, Panel, Row, Span, Tone};
    use super::{BUSY, COPIED, Mode, Ordering, PRESENTS, TOGGLES, mode, toggles};
    use crate::hostmem::{Place, Pool};

    /// The panel's width in characters. The graph has a bar for each three
    /// pixels of it before scaling ([`GRAPH`] frames).
    pub(super) const COLUMNS: u16 = 32;
    const GRAPH: usize = COLUMNS as usize * 4;
    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(250);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The lows have a figure from this many frames on.
    const LOWS_LEAST: usize = 100;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;
    /// The gauges' columns: a label before them, a value after.
    const GAUGE: (u16, u16) = (5, 19);

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The showing it belongs to ([`TOGGLES`] / 3): shown again after it
        /// was hidden, it starts anew; from compact to detailed it goes on.
        showing: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
        /// The process's processor time at the last refresh, and when; the
        /// share of all the processors it took since the one before.
        cpu_at: Option<(Instant, u64)>,
        cpu: Option<f32>,
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        if mode(toggles()) == Mode::Hidden {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if mode(t) == Mode::Hidden {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.showing != t / 3) {
            *held = Some(Sampler {
                showing: t / 3,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
                cpu_at: None,
                cpu: None,
            });
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > GRAPH {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        // The processor: the process's time over the wall's since the last
        // refresh, on every logical processor.
        if let Some(used) = process_time() {
            if let Some((at, before)) = s.cpu_at {
                let wall = now.duration_since(at).as_secs_f64() * 1e7 * processors() as f64;
                if wall > 0.0 {
                    s.cpu = Some((used.saturating_sub(before) as f64 / wall * 100.0).clamp(0.0, 100.0) as f32);
                }
            }
            s.cpu_at = Some((now, used));
        }
        let reading = s.reading(mode(t) == Mode::Detailed);
        super::super::show_in_corner(panel(&reading));
    }

    /// The process's processor time so far, user and kernel, in 100 ns.
    fn process_time() -> Option<u64> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: the current process's pseudo handle; four times to fill.
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) } != 0;
        let n = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        ok.then(|| n(kernel) + n(user))
    }

    fn processors() -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    }

    /// The PC's physical memory, in bytes (0 if it cannot be read).
    fn physical_memory() -> u64 {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        static TOTAL: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        *TOTAL.get_or_init(|| {
            // SAFETY: a plain structure of numbers, its size set as the call asks.
            let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            // SAFETY: as above.
            if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { m.ullTotalPhys } else { 0 }
        })
    }

    /// The figures the panel shows, gathered.
    #[derive(Debug, Clone, Default)]
    pub(super) struct Reading {
        pub detailed: bool,
        /// The last second's frames: their rate and mean time.
        pub rate: Option<(f32, f32)>,
        /// The rate frame generation presents at, while it runs.
        pub generated: Option<f64>,
        /// The last frames' times, oldest first, and the time the title is
        /// paced at, in milliseconds.
        pub times: Vec<f32>,
        pub target_ms: f32,
        /// The last minute's frames, slowest first.
        pub minute: Vec<f32>,
        /// Percent: the card busy, the processor; the MB a frame copies.
        pub gpu: Option<f32>,
        pub cpu: Option<f32>,
        pub copied: Option<f32>,
        /// The process's memory and the PC's, in bytes.
        pub ram: (u64, u64),
        /// The card's own and shared memory groups (budget, use, ..), and the
        /// use the layer aims to stay under.
        pub vram: Option<([[u64; 4]; 2], u64)>,
        pub pipelines: [u64; 4],
        pub run: Option<crate::session::Figures>,
    }

    impl Sampler {
        fn reading(&self, detailed: bool) -> Reading {
            let each = crate::dlssfg::generated_each();
            let generated = match (self.presents.front(), self.presents.back()) {
                (Some(&(t0, c0)), Some(&(t1, c1))) if each > 0 && t1 > t0 => {
                    Some((c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64())
                }
                _ => None,
            };
            let (mut n, mut sum) = (0u32, 0.0f32);
            for &ms in self.times.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let mut minute: Vec<f32> = self.minute.iter().copied().collect();
            minute.sort_by(|a, b| b.total_cmp(a));
            let [busy, copied] = [&BUSY, &COPIED].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            // The memories as the once-a-second look saw them, and the
            // layer's aim as its last look had it: asked here, on the thread
            // that presents, the system took milliseconds now and then, the
            // very hitches the panel is there to show.
            let seen = crate::hostmem::seen();
            let vram = seen.groups.map(|g| (g, crate::cardmem::target_seen().unwrap_or(g[0][0])));
            Reading {
                detailed,
                rate: (n > 0).then(|| (n as f32 * 1000.0 / sum, sum / n as f32)),
                generated,
                times: self.times.iter().copied().collect(),
                target_ms: crate::frame::interval().as_secs_f32() * 1000.0,
                minute,
                gpu: (!busy.is_nan()).then_some(busy),
                cpu: self.cpu,
                copied: (!copied.is_nan()).then_some(copied),
                ram: (seen.resident, physical_memory()),
                vram,
                pipelines: crate::pipeline::host_counts(),
                run: if detailed { crate::session::figures_now() } else { None },
            }
        }
    }

    fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
        Span { column, text: text.into(), tone }
    }

    /// A span that ends at the panel's right edge.
    fn right(text: impl Into<String>, tone: Tone) -> Span {
        let text = text.into();
        span(COLUMNS.saturating_sub(text.chars().count() as u16), text, tone)
    }

    /// A row of a label at the left and its value at the right.
    fn line(label: &str, value: impl Into<String>, tone: Tone) -> Row {
        Row { band: Band::Plain, spans: vec![span(0, label, Tone::Dim), right(value, tone)] }
    }

    /// A frame's bar in the graph: dimmer than the target line over it.
    const BAR: [u8; 3] = [128, 119, 106];
    /// A gauge's lit part: Whiskey's white, a little under the values'.
    const LIT: [u8; 3] = [232, 226, 216];
    /// A gauge's lit part when it warns: the panel's amber.
    const WARN: [u8; 3] = [232, 170, 82];

    /// A gauge row: its label, `share` (0 to 1) of its track lit, in amber
    /// when `warn`, a mark at `mark`, and its value at the right.
    fn gauge(label: &str, share: f64, mark: Option<f64>, warn: bool, value: String) -> Row {
        let at = |k: f64| (k.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16;
        Row {
            band: Band::Gauge { from: GAUGE.0, to: GAUGE.1, fill: at(share), colour: if warn { WARN } else { LIT }, mark: mark.map(at) },
            spans: vec![span(0, label, Tone::Dim), right(value, if warn { Tone::Fixed } else { Tone::Value })],
        }
    }

    fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    /// A size as the pools' rows give it: GB with a decimal from 1 GB on,
    /// else MB.
    fn size(bytes: u64) -> String {
        if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
    }

    /// A count with a thin space between its thousands: 12 345.
    fn count(n: u64) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push('\u{2009}');
            }
            out.push(c);
        }
        out
    }

    /// A pool's colour, distinct from the others' on the panel's dark
    /// ground.
    fn colour(pool: Pool) -> [u8; 3] {
        match pool {
            Pool::Streamed => [86, 156, 255],
            Pool::Textures => [255, 146, 72],
            Pool::Copies => [96, 206, 124],
            Pool::FedHeap => [236, 206, 76],
            Pool::Geometry => [184, 124, 255],
            Pool::RayTracing => [255, 98, 124],
            Pool::Bind => [80, 214, 214],
            Pool::FrameGen => [244, 124, 206],
            Pool::Sharpen => [140, 232, 176],
            Pool::Upload => [168, 196, 92],
            Pool::ReadBack => [204, 164, 126],
            Pool::Diagnostics => [164, 164, 196],
            Pool::AliasPool => [226, 232, 120],
        }
    }

    /// The free space of the layer's heaps, what is under [`ROW_LEAST`]
    /// together, and the card's memory no pool names.
    const FREE: [u8; 3] = [112, 132, 162];
    const OTHER: [u8; 3] = [136, 140, 150];
    const UNNAMED: [u8; 3] = [84, 92, 110];

    /// A pool with less than this on the card has no row of its own.
    const ROW_LEAST: u64 = 64 << 20;

    /// The card's memory by the layer's pools: a bar of the pools and the
    /// free space of the layer's heaps stacked, largest first, and the
    /// memory no pool names after them, on a scale whose whole width is the
    /// larger of `budget` and `used` (or of what the pools hold), with a mark
    /// at the budget; then, largest first, a row for each of these of
    /// [`ROW_LEAST`] or more, its name in its colour and its size, with a bar
    /// of its share of the same scale under it; the smaller ones, whatever
    /// they are, in one row.
    fn memory(rows: &mut Vec<Row>, budget: u64, used: u64) {
        // The streamed textures' heaps as the memory look saw them: their
        // allocator asks the system for the budget every 30 of its changes.
        let a = crate::hostmem::now_with(crate::hostmem::seen().streamed);
        let mut parts: Vec<(&str, u64, [u8; 3])> =
            a.largest(Place::Card).into_iter().map(|(p, bytes)| (p.name(), bytes, colour(p))).collect();
        if a.free[Place::Card as usize] > 0 {
            parts.push(("heaps' free space", a.free[Place::Card as usize], FREE));
        }
        parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
        let named = a.total(Place::Card);
        let unnamed = used.saturating_sub(named);
        let scale = budget.max(used).max(named).max(1);
        let share = |bytes: u64| (u128::from(bytes) * u128::from(u16::MAX) / u128::from(scale)) as u16;
        let meter = |parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8| Row {
            band: Band::Meter { parts, mark, thick },
            spans: Vec::new(),
        };
        rows.push(line("card memory by pool", "", Tone::Dim));
        let stacked = parts.iter().map(|&(_, bytes, c)| (share(bytes), c)).chain([(share(unnamed), UNNAMED)]).collect();
        rows.push(meter(stacked, Some(share(budget)), 4));
        if unnamed > 0 {
            let at = parts.iter().position(|p| p.1 < unnamed).unwrap_or(parts.len());
            parts.insert(at, ("named by no pool", unnamed, UNNAMED));
        }
        let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
        parts.retain(|p| p.1 >= ROW_LEAST);
        if small > 0 {
            parts.push(("the smaller ones", small, OTHER));
        }
        for (name, bytes, c) in parts {
            // The remainder's name in the panel's dim tone: its colour is
            // dimmer, as its bar's place is.
            let tone = if c == UNNAMED { Tone::Dim } else { Tone::Rgb(c) };
            let spans = vec![span(0, name, tone), right(size(bytes), Tone::Text)];
            rows.push(Row { band: Band::Plain, spans });
            rows.push(meter(vec![(share(bytes), c)], None, 2));
        }
    }

    /// The mean time of the slowest `share` of `slowest` (slowest first; one
    /// frame at least).
    fn low(slowest: &[f32], share: f32) -> f32 {
        let k = ((slowest.len() as f32 * share).ceil() as usize).clamp(1, slowest.len().max(1));
        slowest[..k.min(slowest.len())].iter().sum::<f32>() / k as f32
    }

    /// Whether a frame of `ms` is a hitch among frames whose median is
    /// `median`, paced at `target`: half again as long as most, and past
    /// the pace by a tenth (a frame that only meets the pace is none).
    fn hitch(ms: f32, median: f32, target: f32) -> bool {
        ms > 1.5 * median && ms > 1.1 * target
    }

    /// A frame time as the rate it makes.
    fn fps(ms: f32) -> String {
        format!("{:.0} fps", 1000.0 / ms.max(0.001))
    }

    pub(super) fn panel(r: &Reading) -> Panel {
        let mut rows = vec![Row {
            band: Band::Brand,
            spans: vec![
                span(super::super::BRAND_COLUMNS + 1, "Performance", Tone::Dim),
                right(if r.detailed { "F9 hide" } else { "F9 more" }, Tone::Dim),
            ],
        }];
        // The rate, large, the rate presented after it while frame
        // generation runs, and the frame time at the right.
        let mut head = Vec::new();
        match r.rate {
            Some((rate, ms)) => {
                let rate = format!("{rate:.0}");
                let after = rate.chars().count() as u16 * 2;
                head.push(span(0, rate, Tone::Heading));
                head.push(span(after, "fps", Tone::Dim));
                if let Some(shown) = r.generated {
                    head.push(span(after + 4, format!("{shown:.0} shown"), Tone::Now));
                }
                head.push(right(format!("{ms:.1} ms"), Tone::Value));
            }
            None => {
                head.push(span(0, "-", Tone::Dim));
                head.push(span(3, "fps", Tone::Dim));
            }
        }
        rows.push(Row { band: Band::Head, spans: head });
        // The frames' times, a bar each, against the pace: the graph's top is
        // the longest frame, from half again the pace to four times it (a
        // longer one fills it), the dashed line the pace itself.
        let target = r.target_ms.max(1.0);
        let mut sorted = r.times.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(target);
        let longest = sorted.last().copied().unwrap_or(0.0);
        let top = longest.clamp(1.5 * target, 4.0 * target);
        let bars = r
            .times
            .iter()
            .map(|&ms| {
                let tone = if hitch(ms, median, target) { Tone::Fixed } else { Tone::Rgb(BAR) };
                ((ms / top * 255.0).clamp(0.0, 255.0) as u8, tone)
            })
            .collect();
        rows.push(Row { band: Band::Bars(bars, Some((target / top * 255.0).clamp(0.0, 255.0) as u8)), spans: Vec::new() });
        // The last minute's slowest hundredth and thousandth, as rates.
        let enough = r.minute.len() >= LOWS_LEAST;
        let [one, tenth] = [0.01, 0.001].map(|share| if enough { fps(low(&r.minute, share)) } else { "-".to_owned() });
        rows.push(Row {
            band: Band::Plain,
            spans: vec![span(0, "1% low", Tone::Dim), span(6, one, Tone::Value), span(16, "0.1% low", Tone::Dim), right(tenth, Tone::Value)],
        });
        // The card, the processor and the memories.
        if let Some(gpu) = r.gpu {
            rows.push(gauge("GPU", f64::from(gpu) / 100.0, None, false, format!("{gpu:.0}%")));
        }
        if let Some(cpu) = r.cpu {
            rows.push(gauge("CPU", f64::from(cpu) / 100.0, None, false, format!("{cpu:.0}%")));
        }
        if let Some((g, aim)) = r.vram {
            let (budget, used) = (g[0][0], g[0][1]);
            let scale = budget.max(used).max(1) as f64;
            rows.push(gauge(
                "VRAM",
                used as f64 / scale,
                Some(aim.min(budget) as f64 / scale),
                used > budget,
                format!("{:.1} / {:.1} GB", gb(used), gb(budget)),
            ));
        }
        let (ram, total) = r.ram;
        if total > 0 {
            let share = ram as f64 / total as f64;
            rows.push(gauge("RAM", share, None, share > 0.9, format!("{:.1} / {:.0} GB", gb(ram), gb(total))));
        }
        // Shaders being compiled: those now, and those queued behind them
        // (the queue's count holds both).
        let [made, loaded, making, waiting] = r.pipelines;
        if waiting > 0 {
            rows.push(line("compiling shaders", format!("{making} now, {} queued", count(waiting.saturating_sub(making))), Tone::Fixed));
        }
        if !r.detailed {
            return Panel { columns: COLUMNS, rows };
        }
        rows.push(Row { band: Band::Rule, spans: Vec::new() });
        if let Some(run) = &r.run {
            rows.push(line(
                &format!("this run, {:.0} min", run.seconds / 60.0),
                format!("{:.1} fps, 1% {}", run.mean_fps, fps(run.low_1 as f32)),
                Tone::Value,
            ));
        }
        if enough {
            let median = r.minute[r.minute.len() / 2];
            let hitches = r.minute.iter().filter(|&&ms| hitch(ms, median, target)).count();
            // As the log's line counts them: past twice the median, whatever
            // the pace.
            let past = r.minute.iter().take_while(|&&ms| ms > 2.0 * median).count();
            rows.push(line("longest frame", format!("{:.1} ms", r.minute[0]), Tone::Value));
            rows.push(line("hitches, last minute", hitches.to_string(), if hitches > 0 { Tone::Fixed } else { Tone::Value }));
            rows.push(line("past twice the median", past.to_string(), if past > 0 { Tone::Fixed } else { Tone::Value }));
        }
        rows.push(line("paced at", format!("{target:.1} ms, {}", fps(target)), Tone::Value));
        if let Some(copied) = r.copied {
            rows.push(line("copied", format!("{copied:.0} MB a frame"), Tone::Value));
        }
        rows.push(line("pipelines", format!("{}, {} from disk", count(made + loaded), count(loaded)), Tone::Value));
        if let Some((g, aim)) = r.vram {
            rows.push(line("VRAM the layer aims at", format!("{:.1} GB", gb(aim)), Tone::Value));
            if g[1][1] >= 1 << 29 {
                let over = g[1][1] > g[1][0];
                rows.push(line("shared memory", format!("{:.1} / {:.1} GB", gb(g[1][1]), gb(g[1][0])), if over { Tone::Fixed } else { Tone::Value }));
            }
            memory(&mut rows, g[0][0], g[0][1]);
        }
        Panel { columns: COLUMNS, rows }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Band, Look, Panel, Tone, raster};
    use super::sampler::{Reading, panel};
    use super::{Mode, mode};

    #[test]
    fn f9_goes_from_hidden_to_compact_to_detailed_and_back() {
        assert_eq!([0, 1, 2, 3, 4].map(mode), [Mode::Hidden, Mode::Compact, Mode::Detailed, Mode::Hidden, Mode::Compact]);
    }

    /// A steady 30 with a hitch now and then, as a run at the console's pace.
    fn reading(detailed: bool) -> Reading {
        let times: Vec<f32> = (0..128).map(|i| if i % 37 == 0 { 71.0 } else { 33.3 + (i % 5) as f32 * 0.4 }).collect();
        let mut minute: Vec<f32> = (0..1800).map(|i| if i % 97 == 0 { 58.0 } else { 33.4 }).collect();
        minute.sort_by(|a, b| b.total_cmp(a));
        Reading {
            detailed,
            rate: Some((29.8, 33.6)),
            generated: None,
            times,
            target_ms: 33.33,
            minute,
            gpu: Some(87.0),
            cpu: Some(41.0),
            copied: Some(12.0),
            ram: (14_200 << 20, 32 << 30),
            vram: Some(([[11_200 << 20, 9_100 << 20, 0, 0], [16 << 30, 600 << 20, 0, 0]], 10_400 << 20)),
            pipelines: [312, 11_904, 3, 41],
            run: None,
        }
    }

    fn says(p: &Panel, what: &str) -> bool {
        p.rows.iter().flat_map(|r| &r.spans).any(|s| s.text.contains(what))
    }

    #[test]
    fn the_compact_panel_is_short_and_the_detailed_one_says_more() {
        let compact = panel(&reading(false));
        let detailed = panel(&reading(true));
        assert!(compact.rows.len() <= 10, "{} rows", compact.rows.len());
        assert!(detailed.rows.len() > compact.rows.len());
        for what in ["Performance", "GPU", "CPU", "VRAM", "RAM", "1% low", "compiling shaders"] {
            assert!(says(&compact, what), "{what}");
        }
        assert!(says(&detailed, "pipelines") && !says(&compact, "pipelines"));
    }

    #[test]
    fn the_detailed_panel_counts_the_frames_past_twice_the_median() {
        let past = |minute: &[f32]| {
            let mut r = reading(true);
            r.minute = minute.to_vec();
            r.minute.sort_by(|a, b| b.total_cmp(a));
            let p = panel(&r);
            let row = p.rows.iter().find(|r| r.spans.iter().any(|s| s.text == "past twice the median")).expect("the row");
            row.spans.last().map(|s| s.text.clone())
        };
        // One frame in a hundred of 80 ms among frames of 33.4: ten of 1000.
        let minute: Vec<f32> = (0..1000).map(|i| if i % 100 == 0 { 80.0 } else { 33.4 }).collect();
        assert_eq!(past(&minute).as_deref(), Some("10"));
        // 58 ms is a hitch at a pace of 33.3 ms, but not past twice the median.
        let minute: Vec<f32> = (0..1000).map(|i| if i % 100 == 0 { 58.0 } else { 33.4 }).collect();
        assert_eq!(past(&minute).as_deref(), Some("0"));
    }

    #[test]
    fn a_frame_that_only_meets_the_pace_is_no_hitch() {
        let p = panel(&reading(false));
        let Band::Bars(bars, line) = &p.rows[2].band else { panic!("the graph is the third row") };
        let amber = bars.iter().filter(|b| b.1 == Tone::Fixed).count();
        assert_eq!(amber, 4, "the 71 ms frames, and only they");
        assert!(line.is_some_and(|l| l > 100 && l < 200), "{line:?}");
    }

    /// The panels as pictures, where `WHISKEY_OVERLAY_PICTURES` names a folder.
    #[test]
    fn the_panels_are_drawn() {
        for (name, detailed, scale) in [("perf", false, 1.0), ("perf-detailed", true, 1.0), ("perf-1080p", false, 0.75)] {
            let picture = raster(&panel(&reading(detailed)), Look::corner(scale));
            super::super::tests::keep(&picture, name);
            assert!(picture.width < 600, "{name}: {} wide", picture.width);
        }
    }
}
