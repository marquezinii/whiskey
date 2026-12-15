//! Which pads a poll joins when PlayStation pads are read over HID beside
//! the host's (`playstation`), and which of them get the motor levels.
//!
//! A remapper (Steam Input, DS4Windows) shows a PlayStation pad to the host
//! as a virtual Xbox pad while the HID reader still reads the pad itself: in
//! `Auto` the host's translation of a press wins over the pad's own report
//! of it ([`AutoHid`]), and the motors go to whichever of the two the player
//! used last. `Both` joins everything, `Native` drops the host's pads while
//! a HID pad reports, `Off` reads none over HID.
//!
//! Ported from VODKA (skuza-oss/vodka, commit 926b76c), GPL-3.0-or-later:
//! its `gameinput.rs`, unchanged but for the motor targets while no HID pad
//! reports (every host slot, as before this reader) and what its settings
//! menu and scripted pad add to the routing, which are not here.

use super::{LastInput, Motors, PADS, PadState, merged, playstation, with_keys};
#[cfg(test)]
use super::{A, B, Feedback, X, Y};

/// A virtual Xbox pad may translate A to B or to a trigger (#309). Keep
/// recent host edges even before the first HID report. A steady pedal or
/// stick is not evidence of a remap.
#[derive(Default)]
struct HostOverlap {
    previous: Option<PadState>,
    rest: [f32; 2],
    recent: u8,
}

impl HostOverlap {
    fn sample(&mut self, pad: PadState) -> bool {
        let previous = self.previous.replace(pad);
        // The first reading establishes the resting level (some pedals
        // report 1.0 at rest). Ignore jitter below the activity threshold.
        if previous.is_none() {
            self.rest = [pad.left_trigger, pad.right_trigger];
        }
        let trigger = |old: f32, new: f32| (new - old).abs() > 0.25 || (old <= 0.25 && new > 0.25);
        let pressed = pad.buttons & !previous.unwrap_or_default().buttons != 0
            || previous.is_some_and(|old| {
                trigger(old.left_trigger, pad.left_trigger) || trigger(old.right_trigger, pad.right_trigger)
            });
        self.recent = if pressed { 2 } else { self.recent.saturating_sub(1) };
        pressed
    }

    fn held(&self, pad: PadState) -> bool {
        pad.buttons != 0
            || pad.left_trigger - self.rest[0] > 0.25
            || pad.right_trigger - self.rest[1] > 0.25
    }
}

/// Wait two polls (normally 16 ms) for a host translation of a new
/// button or trigger press. A rejected edge cannot reappear until release.
/// Accepted holds track the live value. Sticks never enter this filter.
#[derive(Default)]
struct HidPresses {
    down: u32,
    held: u32,
    pending: [u32; 2],
    tap: u32,
    peaks: [f32; 2],
    output: [f32; 2],
}

impl HidPresses {
    // The two bits above the GameInput buttons track trigger edges.
    const L2: u32 = 1 << 14;
    const R2: u32 = 1 << 15;

    fn host_owns_trigger(&self) -> bool {
        let accepted_or_pending = self.held | self.pending[0] | self.pending[1];
        self.down & (Self::L2 | Self::R2) & !accepted_or_pending != 0
    }

    fn sample(&mut self, pad: &mut PadState, host: bool, overlap: bool) {
        let down = pad.buttons
            | if pad.left_trigger > 0.0 { Self::L2 } else { 0 }
            | if pad.right_trigger > 0.0 { Self::R2 } else { 0 };
        let previous = std::mem::replace(&mut self.down, down);
        let rising = down & !previous;
        // Slow squeezes can spend several polls below the activity threshold
        // before a remapper fires. Start the same two-poll check at the first
        // active sample. Never revive a press already claimed by the host.
        let mut activated = 0;
        if host {
            for (i, (bit, level)) in [(Self::L2, pad.left_trigger), (Self::R2, pad.right_trigger)].into_iter().enumerate() {
                if level > 0.25 && self.peaks[i] <= 0.25 {
                    activated |= bit;
                }
            }
            activated &= previous & (self.held | self.pending[0] | self.pending[1]);
            self.held &= !activated;
            self.pending[0] &= !activated;
            self.pending[1] &= !activated;
        }
        if overlap {
            self.pending = [0; 2];
        }
        let [mut ready, waiting] = self.pending;
        self.pending = [waiting, if overlap { 0 } else { rising | activated }];
        self.held = (self.held | (ready & previous)) & down;
        if !host {
            // Flush on disconnect, except where a second press needs
            // an intervening up poll after a released tap.
            let flush = !(self.tap | (ready & rising));
            self.held |= down & flush;
            ready |= waiting & flush;
            self.pending[0] &= !flush;
            self.pending[1] &= !flush;
        }
        self.tap = ready & !self.held;
        pad.buttons = (self.held | self.tap) & !(Self::L2 | Self::R2);
        let triggers = [(Self::L2, &mut pad.left_trigger), (Self::R2, &mut pad.right_trigger)];
        for (i, (bit, level)) in triggers.into_iter().enumerate() {
            let last = self.peaks[i];
            self.peaks[i] = if rising & bit != 0 { *level } else { last.max(*level) };
            // Publish the pending peak once even if a fast release is
            // still partway down. Subsequent held samples stay live.
            if ready & self.held & bit != 0 {
                *level = self.peaks[i];
            } else if self.held & bit == 0 {
                *level = if self.tap & bit != 0 {
                    last
                } else if previous & down & (self.pending[0] | self.pending[1]) & bit != 0 {
                    // Do not insert a false release while checking a slow squeeze.
                    self.output[i]
                } else {
                    0.0
                };
            }
            self.output[i] = if self.tap & bit == 0 { *level } else { 0.0 };
        }
    }
}

#[derive(Default)]
pub(super) struct AutoHid {
    id: Option<u64>,
    presses: HidPresses,
    slots: [HostOverlap; PADS],
    /// Last active host for rumble, or None for the reporting HID pad.
    host: Option<usize>,
}

impl AutoHid {
    #[cfg(test)]
    pub(super) fn sample(
        &mut self,
        mode: playstation::Mode,
        pads: &[Option<PadState>; PADS],
        ps_slots: &[bool; PADS],
        read: impl FnOnce(&mut Vec<(u64, PadState)>),
    ) -> Vec<(u64, PadState)> {
        let mut reports = Vec::new();
        self.sample_into(mode, pads, ps_slots, &mut reports, read);
        reports
    }

    /// Keep sampling beside idle hosts (#862). Never sample a second
    /// copy of a PlayStation pad opened by SDL.
    pub(super) fn sample_into(
        &mut self,
        mode: playstation::Mode,
        pads: &[Option<PadState>; PADS],
        ps_slots: &[bool; PADS],
        reports: &mut Vec<(u64, PadState)>,
        read: impl FnOnce(&mut Vec<(u64, PadState)>),
    ) {
        reports.clear();
        if mode != playstation::Mode::Off && !ps_slots.contains(&true) {
            read(reports);
        }
        if mode == playstation::Mode::Auto {
            self.route(pads, reports.first_mut());
        } else {
            *self = Self::default();
        }
    }

    fn route(&mut self, pads: &[Option<PadState>; PADS], report: Option<&mut (u64, PadState)>) {
        let id = report.as_ref().map(|r| r.0);
        let changed = self.id != id;
        if changed {
            self.id = id;
            self.presses = HidPresses::default();
        }
        let mut overlap = false;
        let mut pressed = None;
        let mut moved = None;
        for (index, (slot, pad)) in self.slots.iter_mut().zip(pads).enumerate() {
            let Some(pad) = *pad else {
                *slot = HostOverlap::default();
                if self.host == Some(index) {
                    self.host = None;
                }
                continue;
            };
            if pad.pressed() && !slot.previous.is_some_and(|old| old.pressed()) {
                moved = Some(index);
            }
            overlap |= slot.recent != 0;
            // Discovery and recovery can miss the host edge entirely.
            // Only disqualify controls already down on that first report.
            if slot.sample(pad) || (changed && id.is_some() && slot.held(pad)) {
                overlap = true;
                pressed = Some(index);
            }
        }
        self.host = pressed.or(moved).or(self.host);
        if let Some((_, hid)) = report {
            self.presses.sample(hid, pads.iter().any(Option::is_some), overlap);
            if pressed.is_none()
                && !self.presses.host_owns_trigger()
                && (hid.buttons != 0 || (!overlap && hid.pressed()))
            {
                self.host = None;
            }
        }
    }
}

pub(super) fn joined_input(mode: playstation::Mode, pads: &[Option<PadState>; PADS], hid: Option<PadState>) -> PadState {
    let physical = merged(pads);
    match (mode, hid) {
        (_, None) => physical,
        (playstation::Mode::Auto, Some(ps)) => merged(&[Some(physical), Some(ps)]),
        (_, Some(ps)) => with_keys(physical, &ps),
    }
}

pub(super) fn host_activity(pads: &[Option<PadState>; PADS], ps_slots: &[bool; PADS]) -> Option<LastInput> {
    let mut activity = None;
    for (pad, &is_ps) in pads.iter().zip(ps_slots) {
        if pad.is_some_and(|p| p.pressed()) {
            if is_ps {
                return Some(LastInput::PlayStationPad);
            }
            activity = Some(LastInput::Pad);
        }
    }
    activity
}

// Select both state and activity. An idle HID pad still owns input in
// Native mode, so a virtual counterpart cannot take over the menu cursor.
pub(super) fn select_host_pads(
    mode: playstation::Mode,
    pads: &mut [Option<PadState>; PADS],
    mut activity: Option<LastInput>,
    hid: Option<PadState>,
) -> Option<LastInput> {
    if mode == playstation::Mode::Native && hid.is_some() {
        pads.fill(None);
        activity = None;
    }
    if hid.is_some_and(|pad| pad.pressed()) {
        return Some(LastInput::PlayStationPad);
    }
    activity
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MotorTarget {
    Host(usize),
    Hid(u64),
}

impl AutoHid {
    pub(super) fn motor_targets(
        &self,
        mode: playstation::Mode,
        pads: &[Option<PadState>; PADS],
        reports: &[(u64, PadState)],
        targets: &mut Vec<MotorTarget>,
    ) {
        use playstation::Mode;
        targets.clear();
        // Whiskey: while no PlayStation pad reports, every host slot gets
        // the motor levels, as before this reader (VODKA picks one host).
        if mode == Mode::Auto && reports.is_empty() {
            targets.extend((0..PADS).map(MotorTarget::Host));
            return;
        }
        if mode == Mode::Auto {
            // The first HID report supplies input. Do not also vibrate
            // a second HID pad, an idle host or the virtual counterpart.
            if let Some(slot) = self.host {
                targets.push(MotorTarget::Host(slot));
            } else if let Some(&(id, _)) = reports.first() {
                targets.push(MotorTarget::Hid(id));
            } else if let Some(slot) = pads.iter().position(Option::is_some) {
                targets.push(MotorTarget::Host(slot));
            }
            return;
        }
        if mode != Mode::Native || reports.is_empty() {
            targets.extend((0..PADS).map(MotorTarget::Host));
        }
        targets.extend(reports.iter().map(|&(id, _)| MotorTarget::Hid(id)));
    }
}

/// The output thread stops every departed target before starting any
/// replacement, even when the title has not submitted a new request.
pub(super) fn motor_updates(
    previous: &[MotorTarget],
    current: &[MotorTarget],
    request: Option<Motors>,
    mut send: impl FnMut(MotorTarget, Motors),
) {
    for &target in previous {
        if !current.contains(&target) {
            send(target, Motors::default());
        }
    }
    if let Some(wanted) = request {
        for &target in current {
            send(target, wanted);
        }
    }
}

#[test]
fn native_hid_respects_remappers_and_sdl_playstation_devices() {
    use playstation::Mode;
    let mut auto = AutoHid::default();
    let mut pads = [None; PADS];
    pads[PADS - 1] = Some(PadState::default());
    let mut sampled = |mode, ps_slots| {
        let mut read = false;
        auto.sample(mode, &pads, &ps_slots, |_| read = true);
        read
    };
    let mut ps_slots = [false; PADS];
    assert!(!sampled(Mode::Off, ps_slots));
    for mode in [Mode::Auto, Mode::Both, Mode::Native] {
        assert!(sampled(mode, ps_slots));
    }
    ps_slots[PADS - 1] = true;
    for mode in [Mode::Off, Mode::Auto, Mode::Both, Mode::Native] {
        assert!(!sampled(mode, ps_slots));
    }
}

#[cfg(test)]
mod auto_hid_tests {
    use super::playstation::Mode;
    use super::*;

    fn pad(buttons: u32) -> PadState {
        PadState { buttons, ..Default::default() }
    }

    fn poll(auto: &mut AutoHid, host: Option<PadState>, hid: Option<(u64, PadState)>) -> Option<PadState> {
        let mut pads = [None; PADS];
        pads[PADS - 1] = host;
        let reports = auto.sample(Mode::Auto, &pads, &[false; PADS], |out| out.extend(hid));
        reports.first().map(|&(_, state)| state)
    }

    #[test]
    fn late_host_translation_cancels_a_released_tap() {
        let mut auto = AutoHid::default();
        let mut seen = Vec::new();
        for (host, hid) in [(0, A), (0, 0), (B, 0), (0, 0)] {
            let routed = poll(&mut auto, Some(pad(host)), Some((1, pad(hid))));
            seen.push(host | routed.unwrap_or_default().buttons);
        }
        assert_eq!(seen, [0, 0, B, 0]);
    }

    #[test]
    fn host_press_before_the_first_report_still_counts() {
        for gap in 0..=1 {
            let mut auto = AutoHid::default();
            poll(&mut auto, Some(pad(B)), None);
            for _ in 0..gap {
                poll(&mut auto, Some(pad(0)), None);
            }
            for hid in [A, 0, 0, 0] {
                let routed = poll(&mut auto, Some(pad(0)), Some((1, pad(hid))));
                assert_eq!(routed.unwrap_or_default().buttons, 0);
            }
        }
    }

    #[test]
    fn host_trigger_press_can_be_a_remap() {
        let mut auto = AutoHid::default();
        for (rt, hid) in [(0.0, 0), (0.0, A), (1.0, A), (1.0, A), (0.0, A), (0.0, 0)] {
            let host = PadState { right_trigger: rt, ..pad(0) };
            let routed = poll(&mut auto, Some(host), Some((1, pad(hid))));
            assert_eq!(routed.unwrap_or_default().buttons, 0);
        }
    }

    #[test]
    fn remapped_trigger_stays_with_host_until_physical_release() {
        for skew in -2..=2 {
            let mut auto = AutoHid::default();
            let mut pads = [None; PADS];
            let mut targets = Vec::new();
            let mut reports = Vec::new();
            for tick in 0..12 {
                let host = if (3 + skew..9).contains(&tick) { B } else { 0 };
                pads[2] = Some(pad(host));
                let rt = if (3..10).contains(&tick) { 0.8 } else { 0.0 };
                let hid = PadState { right_trigger: rt, ..pad(0) };
                auto.sample_into(Mode::Auto, &pads, &[false; PADS], &mut reports, |out| {
                    out.push((1, hid));
                });
                assert_eq!(reports.len(), 1);
                let input = joined_input(Mode::Auto, &pads, Some(reports[0].1));
                assert_eq!(input, pad(host), "skew {skew}, tick {tick}");
                auto.motor_targets(Mode::Auto, &pads, &reports, &mut targets);
                if host == B {
                    assert_eq!(targets, [MotorTarget::Host(2)], "skew {skew}, tick {tick}");
                }
            }
        }
    }

    #[test]
    fn held_remap_keeps_rumble_past_the_overlap_window() {
        let mut auto = AutoHid::default();
        let stick = PadState { right_x: 0.7, ..pad(0) };
        let hid = PadState { right_trigger: 1.0, ..stick };
        for tick in 0..6 {
            assert_eq!(poll(&mut auto, Some(pad(B)), Some((1, hid))), Some(stick));
            assert_eq!(auto.host, Some(PADS - 1), "tick {tick}");
        }
        assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, stick))), Some(stick));
        assert_eq!(auto.host, None);
    }

    #[test]
    fn gradual_squeeze_yields_to_a_remap_near_the_activity_threshold() {
        for delay in 0..=2 {
            let mut auto = AutoHid::default();
            for (tick, rt) in [0.05, 0.15, 0.30, 0.60, 0.90, 1.0, 0.50, 0.0].into_iter().enumerate() {
                let host = if (2 + delay..6).contains(&tick) { B } else { 0 };
                let hid = PadState { right_trigger: rt, ..pad(0) };
                let routed = poll(&mut auto, Some(pad(host)), Some((1, hid))).unwrap();
                assert_eq!(routed.right_trigger, 0.0, "delay {delay}, tick {tick}");
                if tick >= 2 + delay {
                    assert_eq!(auto.host, Some(PADS - 1));
                }
            }
        }
    }

    #[test]
    fn accepted_trigger_keeps_a_peak_even_before_full_release() {
        for lead in 0..=5 {
            for fall in [0.0, 0.05, 0.3, 0.75] {
                let mut auto = AutoHid::default();
                let host = Some(pad(0));
                let mut sample = |rt| {
                    let hid = PadState { right_trigger: rt, ..pad(0) };
                    poll(&mut auto, host, Some((1, hid))).unwrap().right_trigger
                };
                for _ in 0..lead {
                    sample(0.05);
                }
                let seen = [1.0, fall, fall, fall, 0.0].map(sample);
                assert_eq!(seen[2..], [1.0, fall, 0.0], "lead {lead}, fall {fall}");
            }
        }
    }

    #[test]
    fn rapid_trigger_taps_keep_the_release_between_distinct_peaks() {
        let mut auto = AutoHid::default();
        let seen = [0.9, 0.0, 0.4, 0.35, 0.0].map(|rt| {
            let hid = PadState { right_trigger: rt, ..pad(0) };
            poll(&mut auto, Some(pad(0)), Some((1, hid))).unwrap().right_trigger
        });
        assert_eq!(seen, [0.0, 0.0, 0.9, 0.0, 0.4]);
    }

    #[test]
    fn independent_squeeze_rearms_once_and_tracks_the_live_hold() {
        let mut auto = AutoHid::default();
        let seen = [0.1, 0.2, 0.2, 0.4, 0.6, 0.8, 0.1, 0.9, 0.0].map(|rt| {
            let hid = PadState { right_trigger: rt, ..pad(0) };
            poll(&mut auto, Some(pad(0)), Some((1, hid))).unwrap().right_trigger
        });
        assert_eq!(seen, [0.0, 0.0, 0.2, 0.2, 0.2, 0.8, 0.1, 0.9, 0.0]);
    }

    #[test]
    fn quick_trigger_release_replays_peak_without_carrying_it_into_the_next_tap() {
        let mut auto = AutoHid::default();
        let seen = [1.0, 0.05, 0.0, 0.3, 0.0, 0.0].map(|lt| {
            let hid = PadState { left_trigger: lt, ..pad(0) };
            poll(&mut auto, Some(pad(0)), Some((1, hid))).unwrap().left_trigger
        });
        assert_eq!(seen, [0.0, 0.0, 1.0, 0.0, 0.0, 0.3]);
    }

    #[test]
    fn independent_triggers_keep_live_levels_and_short_taps() {
        let mut auto = AutoHid::default();
        let wheel = Some(PadState { left_trigger: 1.0, ..pad(0) });
        for (lt, rt, expected_lt, expected_rt) in [
            (0.1, 0.6, 0.0, 0.0),
            (0.4, 0.0, 0.0, 0.0),
            (0.7, 0.2, 0.0, 0.6), // LT crossed the activity threshold last poll.
            (0.3, 0.0, 0.7, 0.0), // First accepted LT sample retains its peak.
            (0.0, 0.0, 0.0, 0.2),
        ] {
            let hid = PadState { left_trigger: lt, right_trigger: rt, ..pad(0) };
            let routed = poll(&mut auto, wheel, Some((1, hid))).unwrap();
            assert_eq!((routed.left_trigger, routed.right_trigger), (expected_lt, expected_rt));
        }
        let lone = PadState { left_trigger: 0.1, right_trigger: 0.9, ..pad(A) };
        assert_eq!(poll(&mut auto, None, Some((2, lone))), Some(lone));
    }

    #[test]
    fn already_held_host_owns_first_report_after_discovery_or_silence() {
        for recovering in [true, false] {
            let mut auto = AutoHid::default();
            if recovering {
                poll(&mut auto, Some(pad(0)), Some((1, pad(0))));
            }
            for _ in 0..3 {
                poll(&mut auto, Some(pad(B)), None);
            }
            let seen = [B, B, B, 0, 0, 0].map(|host| {
                poll(&mut auto, Some(pad(host)), Some((1, pad(A)))).unwrap().buttons
            });
            assert_eq!(seen, [0; 6], "recovering {recovering}");
            poll(&mut auto, Some(pad(0)), Some((1, pad(0))));
            for buttons in [0, 0, A] {
                assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, pad(A)))), Some(pad(buttons)));
            }
        }
    }

    #[test]
    fn known_host_trigger_hold_only_blocks_controls_down_at_discovery() {
        let mut auto = AutoHid::default();
        let host = Some(PadState { right_trigger: 0.8, ..pad(0) });
        poll(&mut auto, Some(pad(0)), None);
        for _ in 0..3 {
            poll(&mut auto, host, None);
        }
        let seen = [A, A | X, A | X, A | X].map(|buttons| {
            poll(&mut auto, host, Some((1, pad(buttons)))).unwrap().buttons
        });
        assert_eq!(seen, [0, 0, 0, X]);
    }

    #[test]
    fn unplugging_host_between_two_taps_keeps_the_release() {
        let mut auto = AutoHid::default();
        let seen = [(true, A), (true, 0), (false, A), (false, 0), (false, 0), (false, 0)]
            .map(|(connected, hid)| {
                poll(&mut auto, connected.then(|| pad(0)), Some((1, pad(hid)))).unwrap().buttons
            });
        assert_eq!(seen, [0, 0, A, 0, A, 0]);
    }

    #[test]
    fn auto_keeps_the_stronger_stick_pair() {
        let center = 1.0 / 255.0;
        let mut auto = AutoHid::default();
        for (lx, buttons) in [(0.6, A), (0.2, 0)] {
            let host = PadState { left_x: lx, ..pad(0) };
            let hid = PadState { left_x: center, left_y: -center, ..pad(buttons) };
            for _ in 0..3 {
                let routed = poll(&mut auto, Some(host), Some((1, hid)));
                let input = joined_input(Mode::Auto, &[Some(host); PADS], routed);
                assert_eq!((input.left_x, input.left_y), (lx, 0.0));
            }
        }
    }

    #[test]
    fn unplugging_host_flushes_a_short_tap_once() {
        let mut auto = AutoHid::default();
        let seen = [(Some(pad(0)), A), (None, 0), (None, 0), (None, 0)].map(|(host, hid)| {
            poll(&mut auto, host, Some((1, pad(hid)))).unwrap_or_default().buttons
        });
        assert_eq!(seen, [0, A, 0, 0]);
    }

    fn updates(old: &[MotorTarget], new: &[MotorTarget], request: Option<Motors>) -> Vec<(MotorTarget, Motors)> {
        let mut out = Vec::new();
        motor_updates(old, new, request, |target, command| out.push((target, command)));
        out
    }

    #[test]
    fn auto_hid_takeover_stops_host_instead_of_duplicating_rumble() {
        use MotorTarget::{Hid, Host};
        let running = Feedback::default().motors(12, 34);
        let stop = Motors::default();
        assert_eq!(updates(&[Host(2)], &[Hid(5)], Some(running)), [(Host(2), stop), (Hid(5), running)]);
        assert_eq!(updates(&[Hid(5)], &[Host(2)], Some(running)), [(Hid(5), stop), (Host(2), running)]);
        assert_eq!(updates(&[Hid(5)], &[Hid(7)], None), [(Hid(5), stop)]);
        assert!(updates(&[Hid(7)], &[Hid(7)], None).is_empty());
    }

    #[test]
    fn idle_host_allows_hid_taps_and_axes() {
        let mut auto = AutoHid::default();
        let idle = Some(pad(0));
        let moved = PadState { left_x: 0.8, ..pad(A) };
        let first = poll(&mut auto, idle, Some((1, moved))).unwrap();
        assert_eq!((first.left_x, first.buttons), (0.8, 0));
        assert_eq!(poll(&mut auto, idle, Some((1, pad(0)))), idle);
        assert_eq!(poll(&mut auto, idle, Some((1, pad(0)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, idle, Some((1, pad(0)))), idle);
        let wheel = Some(PadState { left_trigger: 1.0, left_x: 0.4, ..pad(0) });
        let mut auto = AutoHid::default();
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, wheel, Some((1, pad(A)))), idle);
        }
        assert_eq!(poll(&mut auto, wheel, Some((1, pad(A)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, wheel, Some((1, pad(0)))), idle);
        assert_eq!(auto.host, None); // A steady pedal cannot take rumble back.
    }

    #[test]
    fn two_quick_presses_stay_separate_beside_a_held_host_button() {
        let mut auto = AutoHid::default();
        let host = Some(pad(B));
        for _ in 0..3 {
            poll(&mut auto, host, Some((1, pad(0))));
        }
        let seen = [A, 0, A, 0, 0, 0].map(|buttons| {
            poll(&mut auto, host, Some((1, pad(buttons)))).unwrap().buttons
        });
        assert_eq!(seen, [0, 0, A, 0, A, 0]);
    }

    #[test]
    fn remapped_press_wins_even_one_poll_apart_and_never_leaks_on_release() {
        for (host, hid) in [
            ([B, B, 0, 0, 0], [A, A, A, 0, 0]),
            ([0, B, B, 0, 0], [A, A, 0, 0, 0]),
            ([B, 0, 0, 0, 0], [0, A, 0, 0, 0]),
            ([0, B, 0, 0, 0], [A, 0, 0, 0, 0]),
        ] {
            let mut auto = AutoHid::default();
            for (host, hid) in host.into_iter().zip(hid) {
                let routed = poll(&mut auto, Some(pad(host)), Some((1, pad(hid))));
                assert_eq!(routed.unwrap_or_default().buttons, 0);
                if host != 0 {
                    assert_eq!(auto.host, Some(PADS - 1));
                }
            }
        }
    }

    #[test]
    fn unrelated_overlap_rearms_without_disconnect_or_releasing_other_buttons() {
        let mut auto = AutoHid::default();
        let idle = Some(pad(0));
        assert_eq!(poll(&mut auto, Some(pad(B)), Some((1, pad(A)))), idle);
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, idle, Some((1, pad(A)))), idle);
        }
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, idle, Some((1, pad(A | X)))), idle);
        }
        assert_eq!(poll(&mut auto, idle, Some((1, pad(A | X)))), Some(pad(X)));
        poll(&mut auto, idle, Some((1, pad(0))));
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, idle, Some((1, pad(A)))), idle);
        }
        assert_eq!(poll(&mut auto, idle, Some((1, pad(A)))), Some(pad(A)));
    }

    #[test]
    fn a_later_host_press_does_not_interrupt_an_accepted_hold() {
        let mut auto = AutoHid::default();
        for host in [0, 0, 0, B, B, 0] {
            let hid = poll(&mut auto, Some(pad(host)), Some((1, pad(A))));
            if host == B {
                assert_eq!(hid, Some(pad(A)));
            }
        }
        assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, pad(0)))), Some(pad(0)));
    }

    #[test]
    fn reconnect_silence_and_slot_reuse_discard_stale_buttons() {
        let mut auto = AutoHid::default();
        let idle = Some(pad(0));
        poll(&mut auto, idle, Some((1, pad(A))));
        for _ in 0..3 {
            assert_eq!(poll(&mut auto, idle, Some((2, pad(0)))), idle);
        }
        poll(&mut auto, idle, Some((2, pad(A))));
        assert_eq!(poll(&mut auto, idle, None), None);
        for _ in 0..3 {
            assert_eq!(poll(&mut auto, idle, Some((2, pad(0)))), idle);
        }
        assert_eq!(poll(&mut auto, Some(pad(B)), Some((2, pad(A)))), idle);
        assert_eq!(poll(&mut auto, None, Some((2, pad(A)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, idle, Some((2, pad(A)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, idle, Some((2, pad(A)))), Some(pad(A)));
    }

    #[test]
    fn host_keeps_rumble_at_rest_until_independent_hid_activity() {
        let mut auto = AutoHid::default();
        let mut pads = [None; PADS];
        pads[0] = Some(pad(0));
        pads[2] = Some(pad(B));
        use MotorTarget::{Hid, Host};
        let mut sample = |pads: &[_; PADS], state| {
            let reports = auto.sample(Mode::Auto, pads, &[false; PADS], |out| out.extend([(1, state), (2, pad(0))]));
            let mut targets = Vec::new();
            auto.motor_targets(Mode::Auto, pads, &reports, &mut targets);
            targets
        };
        assert_eq!(sample(&pads, pad(A)), [Host(2)]);
        pads[2] = Some(pad(0));
        assert_eq!(sample(&pads, pad(0)), [Host(2)]);
        assert_eq!(sample(&pads, pad(0)), [Host(2)]);
        assert_eq!(sample(&pads, PadState { right_x: 0.8, ..pad(0) }), [Hid(1)]);
        assert_eq!(sample(&pads, pad(0)), [Hid(1)]);
        pads[2] = Some(pad(B));
        assert_eq!(sample(&pads, pad(A)), [Host(2)]);
        pads[2] = None; // A different idle slot remains.
        assert_eq!(sample(&pads, pad(0)), [Hid(1)]);
    }

    #[test]
    fn explicit_modes_and_sdl_do_not_replay_auto_buttons() {
        let mut auto = AutoHid::default();
        let pads = [Some(pad(0)); PADS];
        for mode in [Mode::Native, Mode::Both, Mode::Off, Mode::Auto] {
            poll(&mut auto, Some(pad(0)), Some((1, pad(A))));
            let reports = auto.sample(mode, &pads, &[mode == Mode::Auto; PADS], |out| {
                out.extend([(1, pad(X)), (2, pad(Y))]);
            });
            if matches!(mode, Mode::Native | Mode::Both) {
                assert_eq!(reports, [(1, pad(X)), (2, pad(Y))]);
            } else {
                assert!(reports.is_empty());
            }
            for _ in 0..3 {
                assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, pad(0)))), Some(pad(0)));
            }
        }
    }

    #[test]
    fn native_takeover_stops_host_motors_once_and_respects_mute_on_fallback() {
        use MotorTarget::{Hid, Host};
        let auto = AutoHid::default();
        let mut targets = Vec::new();
        let hosts = [Host(0), Host(1), Host(2), Host(3)];
        let pads = [Some(pad(0)); PADS];
        auto.motor_targets(Mode::Off, &pads, &[], &mut targets);
        assert_eq!(targets, hosts);
        auto.motor_targets(Mode::Native, &pads, &[(1, pad(0))], &mut targets);
        assert_eq!(targets, [Hid(1)]);
        let stop = Motors::default();
        assert_eq!(updates(&hosts, &targets, None), hosts.map(|host| (host, stop)));
        assert!(updates(&targets, &targets, None).is_empty());
        auto.motor_targets(Mode::Native, &pads, &[], &mut targets);
        assert_eq!(targets, hosts);
        let mut expected = vec![(Hid(1), stop)];
        expected.extend(hosts.map(|host| (host, stop)));
        assert_eq!(updates(&[Hid(1)], &targets, Some(stop)), expected);
        auto.motor_targets(Mode::Both, &pads, &[(1, pad(0)), (2, pad(0))], &mut targets);
        assert_eq!(targets, [Host(0), Host(1), Host(2), Host(3), Hid(1), Hid(2)]);
    }
}

#[test]
fn without_a_hid_report_every_host_slot_gets_the_motors_in_every_mode() {
    use MotorTarget::Host;
    use playstation::Mode;
    let mut auto = AutoHid::default();
    let mut pads = [None; PADS];
    pads[1] = Some(PadState { buttons: A, ..Default::default() });
    let mut targets = Vec::new();
    for mode in [Mode::Off, Mode::Auto, Mode::Both, Mode::Native] {
        // The host pad presses: in Auto it is the active host, and still
        // not the only slot told.
        let reports = auto.sample(mode, &pads, &[false; PADS], |_| {});
        auto.motor_targets(mode, &pads, &reports, &mut targets);
        assert_eq!(targets, [Host(0), Host(1), Host(2), Host(3)], "{mode:?}");
    }
}

#[test]
fn native_preference_waits_for_reports_then_excludes_the_virtual_pad_even_at_rest() {
    use playstation::Mode;
    let mut host = [None; PADS];
    host[2] = Some(PadState { buttons: B, ..Default::default() });
    let read = |mode, hid| {
        let mut pads = host;
        let activity = host_activity(&pads, &[false; PADS]);
        let selected = select_host_pads(mode, &mut pads, activity, hid);
        let input = joined_input(mode, &pads, hid);
        (input.buttons, selected)
    };
    let idle = Some(PadState::default());
    let pressed = Some(PadState { buttons: A, ..Default::default() });
    assert_eq!(read(Mode::Native, None), (B, Some(LastInput::Pad)));
    assert_eq!(read(Mode::Native, pressed), (A, Some(LastInput::PlayStationPad)));
    assert_eq!(read(Mode::Native, idle), (0, None));
    assert_eq!(read(Mode::Native, None), (B, Some(LastInput::Pad)));
    assert_eq!(read(Mode::Native, pressed), (A, Some(LastInput::PlayStationPad)));
    assert_eq!(read(Mode::Both, idle), (B, Some(LastInput::Pad)));
    assert_eq!(read(Mode::Both, pressed), (A | B, Some(LastInput::PlayStationPad)));
    assert_eq!(host_activity(&host, &[false, false, true, false]), Some(LastInput::PlayStationPad));
}
