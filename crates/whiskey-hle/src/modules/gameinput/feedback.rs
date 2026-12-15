//! The title scales its own effects. At zero it can still submit nonzero
//! GameInput levels, trigger effects and PadHaptics audio. Mute all three,
//! without applying a second gain curve at any other slider position.
//!
//! And mute them while the keyboard or the mouse is the device in use
//! ([`set_input_muted`]): a pad lying on the desk went on rumbling, and a
//! DualSense's triggers went on pushing back, while the player drove with
//! the keyboard.
//!
//! Ported from VODKA (skuza-oss/vodka, commit 926b76c), GPL-3.0-or-later;
//! the mute by the device in use from its open pull request #2767, written
//! again here.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{haptics, playstation};

// Bit 0 stays free for the request marker `Motors` packs. Bit 1 mutes while
// the keyboard or the mouse was used last (`set_input_muted`), bit 2 while
// the title's strength is zero. The bits above count every change, so even
// a mute and unmute between two of the workers' ticks cannot replay a held
// effect.
static GENERATION: AtomicU32 = AtomicU32::new(0);

/// The two mutes' bits.
const INPUT_MUTE: u32 = 0b010;
const STRENGTH_MUTE: u32 = 0b100;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Feedback(u32);

impl Feedback {
    pub(super) fn current() -> Self {
        Self(GENERATION.load(Ordering::Acquire))
    }

    pub(super) fn enabled(self) -> bool {
        self.0 & (INPUT_MUTE | STRENGTH_MUTE) == 0
    }

    pub(super) fn allows(self) -> bool {
        self.enabled() && self == Self::current()
    }

    /// `low_bits` for the mutes, one change counted.
    fn bumped(self, low_bits: u32) -> Self {
        Self(((self.0 >> 3).wrapping_add(1) << 3) | (low_bits & 0b111))
    }

    fn with_strength(self, strength: u32) -> Self {
        // The title's mute is its bit alone: a strength set under the input's
        // mute still lands, and a zero outlasts the input's unmute.
        if strength <= 10 && (strength != 0) != (self.0 & STRENGTH_MUTE == 0) {
            self.bumped((self.0 & !STRENGTH_MUTE) | if strength == 0 { STRENGTH_MUTE } else { 0 })
        } else {
            self
        }
    }

    fn with_input_muted(self, muted: bool) -> Self {
        if (self.0 & INPUT_MUTE != 0) == muted {
            return self;
        }
        self.bumped((self.0 & !INPUT_MUTE) | if muted { INPUT_MUTE } else { 0 })
    }

    pub(super) fn motors(self, low: u16, high: u16) -> Motors {
        if !self.enabled() {
            return Motors::default();
        }
        // Even generation leaves bit 32 available as a pending flag.
        Motors((u64::from(self.0 | 1) << 32) | (u64::from(low) << 16) | u64::from(high))
    }
}

/// Whether the pads' feedback follows the device in use: on unless
/// `WHISKEY_VIBRATION_FOLLOWS_INPUT=0` (the launcher's Controller page), read
/// once.
fn follows_input() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("WHISKEY_VIBRATION_FOLLOWS_INPUT")
            .map_or(true, |v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        tracing::info!(
            on,
            "controller feedback: muted while the keyboard or the mouse is used (WHISKEY_VIBRATION_FOLLOWS_INPUT)"
        );
        on
    })
}

/// Sets the state from the one last seen through `change`, so the strength's
/// writer and the input's never lose each other's bit. The state before and
/// after.
fn update(change: impl Fn(Feedback) -> Feedback) -> (Feedback, Feedback) {
    let mut previous = Feedback::current();
    loop {
        let next = change(previous);
        if next == previous {
            return (previous, next);
        }
        match GENERATION.compare_exchange_weak(previous.0, next.0, Ordering::Release, Ordering::Acquire) {
            Ok(_) => return (previous, next),
            Err(seen) => previous = Feedback(seen),
        }
    }
}

/// The device used last (`super::note_input`): the keyboard or the mouse
/// (`muted`) mutes every pad's rumble, triggers and haptics, a pad unmutes
/// them. The mute's edge drops held trigger effects and queued haptic sound,
/// as the title's zero does.
pub(super) fn set_input_muted(muted: bool) {
    let muted = muted && follows_input();
    let (previous, next) = update(|state| state.with_input_muted(muted));
    if previous != next && muted {
        playstation::clear_triggers();
        haptics::clear_pending();
    }
}

/// Only the title's settings manager publishes this value. Hardware I/O
/// stays on the output threads, even when the title stops issuing requests.
pub(crate) fn set_feedback_strength(strength: u32) {
    let (previous, next) = update(|state| state.with_strength(strength));
    if previous != next {
        if !next.enabled() {
            playstation::clear_triggers();
            haptics::clear_pending();
        }
        tracing::info!(
            strength,
            muted = next.0 & STRENGTH_MUTE != 0,
            "controller feedback: applied in-game Vibration & Haptics Strength"
        );
    }
}

/// Latest motor request. Zero is an empty mailbox, distinct from an
/// explicit stop. A stale request resolves to a stop at the output device.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Motors(pub(super) u64);

impl Motors {
    pub(super) fn speeds(self) -> (u16, u16) {
        self.at(Feedback::current())
    }

    fn at(self, now: Feedback) -> (u16, u16) {
        if now.enabled() && (self.0 >> 32) as u32 == (now.0 | 1) {
            ((self.0 >> 16) as u16, self.0 as u16)
        } else {
            (0, 0)
        }
    }

    pub(super) fn needs_send(self, previous: &mut Feedback, now: Feedback) -> bool {
        let changed = *previous != now;
        *previous = now;
        changed || self.0 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonzero_strength_preserves_title_levels_and_invalid_values_do_nothing() {
        let initial = Feedback::default();
        let request = initial.motors(0x9876, 0xabcd);
        for strength in 1..=10 {
            assert_eq!(
                request.at(initial.with_strength(strength)),
                (0x9876, 0xabcd)
            );
        }
        let muted = initial.with_strength(0);
        assert_eq!(muted.with_strength(0), muted);
        assert_eq!(muted.with_strength(11), muted);
        assert_eq!(initial.with_strength(u32::MAX), initial);
    }

    #[test]
    fn queued_and_held_requests_cannot_replay_after_mute() {
        let initial = Feedback::default();
        let request = initial.motors(1, u16::MAX);
        let muted = initial.with_strength(0);
        let resumed = muted.with_strength(1);
        assert_eq!(request.at(muted), (0, 0));
        assert_eq!(request.at(resumed), (0, 0));
        assert_eq!(muted.motors(1, 1).at(resumed), (0, 0));
        assert_eq!(resumed.motors(1, 2).at(resumed), (1, 2));
    }

    #[test]
    fn worker_sends_one_stop_even_without_another_title_request() {
        let mut seen = Feedback::default();
        let muted = seen.with_strength(0);
        let empty = Motors::default();
        assert!(empty.needs_send(&mut seen, muted));
        assert_eq!(empty.at(muted), (0, 0));
        assert!(!empty.needs_send(&mut seen, muted));
        let resumed = muted.with_strength(10);
        assert!(empty.needs_send(&mut seen, resumed));
        assert!(resumed.motors(0, 0).needs_send(&mut seen, resumed));
    }

    #[test]
    fn the_keyboard_mutes_the_pads_and_the_titles_zero_outlasts_it() {
        let enabled = Feedback::default();
        let muted = enabled.with_input_muted(true);
        assert!(!muted.enabled());
        assert_eq!(muted.with_input_muted(true), muted, "no change, no count");
        // A level asked before the keyboard is a stop at the pad, and the edge alone has the
        // rumble thread send one.
        let held = enabled.motors(0x4000, 0x8000);
        assert_eq!(held.at(muted), (0, 0));
        let mut seen = enabled;
        assert!(Motors::default().needs_send(&mut seen, muted));
        // Asked under the mute: no levels, and none played after it.
        assert_eq!(muted.motors(0x4000, 0x8000).0, 0);
        // The title's zero, set under the mute, outlasts the pad taken up again.
        assert!(!muted.with_strength(0).with_input_muted(false).enabled());
        // While the title still wants its effects, the pad brings them back at once.
        let back = muted.with_input_muted(false);
        assert!(back.enabled());
        assert_eq!(back.motors(1, 2).at(back), (1, 2));
        assert_eq!(held.at(back), (0, 0), "but nothing asked before the mute");
    }
}
