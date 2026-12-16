//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
    /// The interval the title asked for (`interval` is it, or the cap's).
    asked: Duration,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let asked = match length {
        0 => SIXTIETH,
        us => Duration::from_micros(u64::from(us)),
    };
    let interval = paced(asked);
    if interval == asked {
        tracing::info!(interval = ?asked, "frame interval: asked by the title");
    } else {
        tracing::info!(?asked, ?interval, "frame interval: asked by the title, the clock ticks at the cap (WHISKEY_FRAME_CAP)");
    }
    *clock() = Some(Clock::starting(asked, interval));
    S_OK
}

impl Clock {
    /// A clock of `interval` for the title's `asked`: a new interval starts
    /// from now, after the last tick handed out.
    fn starting(asked: Duration, interval: Duration) -> Self {
        let first = LAST
            .iter()
            .map(|t| t.load(Ordering::Relaxed))
            .max()
            .unwrap_or(0);
        Clock {
            start: Instant::now(),
            interval,
            first,
            asked,
        }
    }
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().as_ref().map_or_else(|| paced(SIXTIETH), |c| c.interval)
}

/// The time the title's frames are paced at now: the interval it asked for,
/// or the cap's (the performance panel's target line).
pub(crate) fn interval() -> Duration {
    clock_interval()
}

/// What `WHISKEY_FRAME_CAP` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cap {
    /// Unset or empty: the title's own interval.
    None,
    /// Frames a second, 1 to 1000.
    Rate(u32),
    /// `vrr`: a little under the refresh rate of the screen the window is on
    /// ([`vrr_cap`]), once that is known ([`screen_refresh`]).
    Vrr,
}

/// The cap a value names; `None` for one that names none.
fn parse_cap(value: &str) -> Option<Cap> {
    let value = value.trim();
    if value.is_empty() {
        Some(Cap::None)
    } else if value.eq_ignore_ascii_case("vrr") {
        Some(Cap::Vrr)
    } else {
        value.parse::<u32>().ok().filter(|c| (1..=1000).contains(c)).map(Cap::Rate)
    }
}

/// The cap `WHISKEY_FRAME_CAP` names, read once.
fn cap() -> Cap {
    static CAP: OnceLock<Cap> = OnceLock::new();
    *CAP.get_or_init(|| {
        let Ok(value) = std::env::var("WHISKEY_FRAME_CAP") else { return Cap::None };
        let Some(cap) = parse_cap(&value) else {
            tracing::warn!(value, "WHISKEY_FRAME_CAP: not a number from 1 to 1000 nor vrr; taken as unset");
            return Cap::None;
        };
        if cap == Cap::Vrr {
            tracing::info!(
                "WHISKEY_FRAME_CAP=vrr: the clock is capped a little under the screen's refresh rate, from where \
                 the swap chain is made and the rate read"
            );
        }
        cap
    })
}

/// The frames a second `WHISKEY_FRAME_CAP=vrr` caps the clock at for a
/// screen of `refresh` refreshes a second: under it by a twentieth, and by
/// three at least (57 at 60, 114 at 120, 136.8 at 144, 228 at 240), the
/// usual advice for a screen of variable refresh, which follows the pictures
/// only below its rate: at the rate itself it tears (the layer's presents)
/// or waits (the driver's own sync). None for a rate too low to be one.
fn vrr_cap(refresh: u32) -> Option<f64> {
    let refresh = f64::from(refresh);
    (refresh >= 24.0).then(|| refresh - (refresh / 20.0).max(3.0))
}

/// With `WHISKEY_FRAME_CAP=vrr`: the least interval of the clock, in
/// nanoseconds, for the screen the window is on; 0 while that screen's rate
/// is not known (no cap). [`screen_refresh`].
static VRR_LEAST: AtomicU64 = AtomicU64::new(0);

/// The swap chain is made on a screen of `refresh` refreshes a second (none:
/// the rate could not be read). With `WHISKEY_FRAME_CAP=vrr` the clock is
/// capped under it from here on ([`vrr_cap`]), a running clock included;
/// with a rate that could not be read or is none, it is not capped, as with
/// the switch unset.
pub(crate) fn screen_refresh(refresh: Option<u32>) {
    if cap() != Cap::Vrr {
        return;
    }
    match refresh.and_then(|r| Some((r, vrr_cap(r)?))) {
        Some((refresh, rate)) => {
            VRR_LEAST.store(vrr_least(rate), Ordering::Relaxed);
            tracing::info!(
                refresh_hz = refresh,
                cap = format_args!("{rate:.1}"),
                "WHISKEY_FRAME_CAP=vrr: the clock ticks no faster than the cap, frames a second"
            );
        }
        None => {
            VRR_LEAST.store(0, Ordering::Relaxed);
            tracing::warn!(
                ?refresh,
                "WHISKEY_FRAME_CAP=vrr: the screen's refresh rate could not be read, or is none; no cap, as with the \
                 switch unset"
            );
        }
    }
    // The title set its interval before its first present made the swap
    // chain: the clock that runs takes the cap now.
    let mut clock = clock();
    if let Some(c) = clock.as_mut() {
        let (asked, interval) = (c.asked, paced(c.asked));
        if interval != c.interval {
            tracing::info!(?asked, ?interval, "frame interval: the clock ticks at the cap from here on (WHISKEY_FRAME_CAP)");
            *c = Clock::starting(asked, interval);
        }
    }
}

/// The interval the clock ticks at for one the title asks for: never
/// shorter than `WHISKEY_FRAME_CAP` frames a second allow. A cap between the
/// title's own steps (30, 40 and 60, from which it makes its game clock's
/// least step as well): the title is given the step above it, and a frame
/// that takes longer than that step is one it moves its world for, as when
/// the card is slow. The clock never ticks faster than the title asks.
///
/// So a cap above the title's step (`WHISKEY_FRAME_RATE`, which sets the
/// interval the title asks for here) does nothing: the user gets the title's
/// step. That is the common case of `vrr`: at a step of 60 a screen of 144
/// (capped at 136.8) shows 60 frames a second, well inside its range, and
/// only a screen whose cap is under the step (57 at 60 refreshes) slows the
/// clock, the title moving its world by the longer frames as above. The cap
/// is of the title's frames: those frame generation adds (`crate::dlssfg`)
/// are shown between them and are not counted, so with it the pictures
/// shown can pass the screen's rate (a numeric cap of the rate wanted over
/// the pictures to each frame holds them under it).
fn paced(asked: Duration) -> Duration {
    least(cap(), VRR_LEAST.load(Ordering::Relaxed)).map_or(asked, |least| asked.max(least))
}

/// The clock's least interval under `cap`; `vrr_least` is [`VRR_LEAST`].
fn least(cap: Cap, vrr_least: u64) -> Option<Duration> {
    match cap {
        Cap::None => None,
        Cap::Rate(cap) => Some(Duration::from_nanos(1_000_000_000 / u64::from(cap))),
        Cap::Vrr => (vrr_least != 0).then(|| Duration::from_nanos(vrr_least)),
    }
}

/// [`VRR_LEAST`] for a cap of `rate` frames a second.
fn vrr_least(rate: f64) -> u64 {
    (1e9 / rate) as u64
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: paced(SIXTIETH),
        first: 0,
        asked: SIXTIETH,
    });
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval.as_nanos().max(1);
    let tick =
        (c.first + (elapsed / interval + 1) as u64).max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - c.first) * interval;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
    )
}

/// The end of a wait for a tick that is spun rather than slept ([`pause`]).
const SPIN: Duration = Duration::from_micros(1500);

/// Waits `wait`: asleep until [`SPIN`] before its end, then on the processor,
/// giving its turn to other threads, until the end. Windows' sleep wakes up to
/// a millisecond or more past the time asked, and a tick that ends late is a
/// frame begun late: the frames at the cap came unevenly spaced.
fn pause(wait: Duration) {
    let until = Instant::now() + wait;
    if wait > SPIN {
        std::thread::sleep(wait - SPIN);
    }
    while Instant::now() < until {
        std::thread::yield_now();
    }
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    whiskey_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < clock_interval() {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    if limit >= wait
        && tick > last(kind).load(Ordering::Relaxed) + 1
    {
        tick -= 1;
        wait = Duration::ZERO;
    }
    crate::framewaits::slept(wait.min(limit).as_micros() as u64);
    let hr = if wait > limit {
        std::thread::sleep(limit);
        TIMEOUT
    } else {
        pause(wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        crate::record::note(crate::record::FRAME, frame, 0, 0);
        // The title's frame as it begins one: the origin event's new token.
        whiskey_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_cap_switch_parses() {
        for unset in ["", "  "] {
            assert_eq!(parse_cap(unset), Some(Cap::None), "{unset:?}");
        }
        for (value, rate) in [("1", 1), ("50", 50), (" 60 ", 60), ("144", 144), ("1000", 1000)] {
            assert_eq!(parse_cap(value), Some(Cap::Rate(rate)), "{value:?}");
        }
        for vrr in ["vrr", "VRR", " Vrr "] {
            assert_eq!(parse_cap(vrr), Some(Cap::Vrr), "{vrr:?}");
        }
        for bad in ["0", "1001", "-60", "60.0", "60fps", "auto", "gsync", "vrr60"] {
            assert_eq!(parse_cap(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn frame_cap_vrr_is_a_little_under_the_refresh_rate() {
        let close = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-9);
        // Three under, up to 60 refreshes; a twentieth under, above.
        assert!(close(vrr_cap(48), 45.0));
        assert!(close(vrr_cap(59), 56.0));
        assert!(close(vrr_cap(60), 57.0));
        assert!(close(vrr_cap(75), 71.25));
        assert!(close(vrr_cap(120), 114.0));
        assert!(close(vrr_cap(144), 136.8));
        assert!(close(vrr_cap(165), 156.75));
        assert!(close(vrr_cap(240), 228.0));
        assert!(close(vrr_cap(360), 342.0));
        // Always under the rate, and a rate.
        for refresh in 24..=1000 {
            let cap = vrr_cap(refresh).unwrap();
            assert!(cap > 0.0 && cap <= f64::from(refresh) - 3.0, "{refresh}: {cap}");
        }
        // No rate: no cap.
        for refresh in [0, 1, 23] {
            assert_eq!(vrr_cap(refresh), None, "{refresh}");
        }
    }

    #[test]
    fn frame_cap_least_interval_is_the_caps() {
        assert_eq!(least(Cap::None, 0), None);
        assert_eq!(least(Cap::None, 5_000_000), None);
        // The numeric cap, as it always was: whole nanoseconds of a second.
        assert_eq!(least(Cap::Rate(50), 0), Some(Duration::from_millis(20)));
        assert_eq!(least(Cap::Rate(60), 0), Some(Duration::from_nanos(16_666_666)));
        assert_eq!(least(Cap::Rate(1000), 7), Some(Duration::from_millis(1)));
        // `vrr` before the screen's rate is known, or with none read: no cap.
        assert_eq!(least(Cap::Vrr, 0), None);
        assert_eq!(least(Cap::Vrr, 5_000_000), Some(Duration::from_millis(5)));
    }

    /// What the title gets of `vrr` at its step of 60 (`SIXTIETH`).
    #[test]
    fn frame_cap_vrr_slows_only_a_step_above_it() {
        let paced = |refresh: u32| {
            let least = least(Cap::Vrr, vrr_least(vrr_cap(refresh).unwrap())).unwrap();
            SIXTIETH.max(least)
        };
        // A screen of 144, 120 or 75: the cap is above the step, which stays.
        for refresh in [75, 120, 144, 240] {
            assert_eq!(paced(refresh), SIXTIETH, "{refresh}");
        }
        // A screen of 60: the clock ticks 57 times a second.
        let at_60 = paced(60);
        assert!(at_60 > SIXTIETH);
        assert!((1.0 / at_60.as_secs_f64() - 57.0).abs() < 0.001);
        // A step of 30 on it stays.
        let thirtieth = Duration::from_micros(33_333);
        assert_eq!(thirtieth.max(least(Cap::Vrr, vrr_least(57.0)).unwrap()), thirtieth);
    }
}
