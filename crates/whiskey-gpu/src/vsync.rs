//! The screen's refresh and the layer's presents: `WHISKEY_VSYNC`, the
//! refresh rate of the screen the window is on, and the line that says, where
//! the swap chain is made, how the presents stand to a screen of variable
//! refresh (G-SYNC, FreeSync).
//!
//! By default the layer presents on a flip-model swap chain at sync interval
//! 0 with tearing allowed where the system has it (`crate::host`'s
//! `TEARING`): each picture goes to the screen when it is presented. That is
//! what a screen of variable refresh follows, in a window as on the whole
//! screen; a screen of a fixed rate tears. Whether the screen does follow is
//! the driver's and the system's setting, which no interface tells: the line
//! says only that the presents are made the way it needs.
//!
//! `WHISKEY_VSYNC=1` (also `on`, `true`): every present waits for the
//! screen's refresh, at sync interval 1 and without the tearing flag (DXGI
//! refuses that flag with any interval but 0). No tearing on a screen of a
//! fixed rate, at the cost of up to a refresh of delay, and no more pictures
//! a second than the screen has refreshes. Unset, empty, `0`, `off` or
//! `false`: as before. The swap chain itself is made the same either way.
//!
//! Frame generation honours it in both of its ways of showing
//! (`crate::dlssfg`): FSR's pictures, which a thread of the layer's presents,
//! and DLSS's, where the title's one present is Streamline's to turn into
//! several. Streamline says whether DLSS-G can present waiting for the
//! refresh on this driver and screen (`is_vsync_support_available`); where it
//! says it cannot, the presents stay at interval 0, without the tearing flag,
//! while DLSS generates ([`params`]).
//!
//! The switch and its DLSS-G case are ported from VODKA (skuza-oss/vodka,
//! commit 9ce1d88), GPL-3.0-or-later: `crates/larp-gpu/src/host.rs`
//! (`vsync_requested`, `present_params`).

use std::sync::OnceLock;

use windows::Win32::Foundation::HWND;

/// The environment variable's name.
pub(crate) const SWITCH: &str = "WHISKEY_VSYNC";

/// Whether a value asks for presents that wait for the refresh; `None` for
/// one that says neither.
pub(crate) fn parse(value: &str) -> Option<bool> {
    let value = value.trim();
    if value.is_empty() || ["0", "off", "false"].iter().any(|v| value.eq_ignore_ascii_case(v)) {
        Some(false)
    } else if ["1", "on", "true"].iter().any(|v| value.eq_ignore_ascii_case(v)) {
        Some(true)
    } else {
        None
    }
}

/// Whether `WHISKEY_VSYNC` asks for presents that wait for the refresh, read
/// once; said when it does.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let Ok(value) = std::env::var(SWITCH) else { return false };
        let Some(on) = parse(&value) else {
            tracing::warn!(value, "WHISKEY_VSYNC: not 0 or 1; taken as unset");
            return false;
        };
        if on {
            tracing::info!(
                "WHISKEY_VSYNC: every present waits for the screen's refresh (sync interval 1, no tearing), \
                 frame generation's too"
            );
        }
        on
    })
}

/// A present's sync interval and whether it names the tearing flag.
///
/// - `vsync`: the switch ([`on`]);
/// - `refused`: DLSS generates frames and Streamline says it cannot present
///   them waiting for the refresh;
/// - `tearing`: the system presents with tearing allowed, and the swap chain
///   was made for it.
///
/// The flag is named at interval 0 alone, and never with the switch on.
pub(crate) fn params(vsync: bool, refused: bool, tearing: bool) -> (u32, bool) {
    match (vsync, refused) {
        (false, _) => (0, tearing),
        (true, false) => (1, false),
        (true, true) => (0, false),
    }
}

/// Whether presents made so are what a screen of variable refresh follows:
/// at interval 0 and with tearing allowed.
pub(crate) fn follows_variable_refresh(interval: u32, tearing: bool) -> bool {
    interval == 0 && tearing
}

/// The rate a display mode names, in refreshes a second; none where it names
/// the hardware's default (0 or 1) and not a rate.
pub(crate) fn rate(frequency: u32) -> Option<u32> {
    (frequency > 1).then_some(frequency)
}

/// The refresh rate, in whole refreshes a second, of the screen `hwnd` is on
/// (the nearest one, for a window on none), as the system's display mode
/// names it: 59 for a mode of 59.94.
pub(crate) fn refresh_rate(hwnd: HWND) -> Option<u32> {
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST,
        MONITORINFOEXW, MonitorFromWindow,
    };
    let mut monitor = MONITORINFOEXW::default();
    monitor.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: plain queries of a window of this process; both structures
    // name their sizes, and the device name is the one the first call wrote,
    // which ends in a zero.
    let read = unsafe {
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), (&raw mut monitor).cast()).as_bool()
            && EnumDisplaySettingsW(windows::core::PCWSTR(monitor.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode)
                .as_bool()
    };
    read.then(|| rate(mode.dmDisplayFrequency)).flatten()
}

/// Says, where the swap chain is made, how the presents stand to the screen
/// the window is on: whether the system presents with tearing allowed
/// (`DXGI_FEATURE_PRESENT_ALLOW_TEARING`), the screen's refresh rate, and
/// whether the presents are what a screen of variable refresh follows. The
/// rate, for `WHISKEY_FRAME_CAP=vrr` (`crate::frame`).
pub(crate) fn said(hwnd: HWND, tearing: bool, interval: u32) -> Option<u32> {
    let refresh = refresh_rate(hwnd);
    let follows = follows_variable_refresh(interval, tearing);
    tracing::info!(
        tearing_supported = tearing,
        refresh_hz = refresh.map_or("not read".to_owned(), |r| r.to_string()),
        sync_interval = interval,
        vrr_compatible = follows,
        "presentation: {}",
        match (follows, interval) {
            (true, _) =>
                "flip model, no wait for the refresh, tearing allowed: a screen of variable refresh (G-SYNC, \
                 FreeSync) follows the presents where the driver has it on",
            (false, 0) =>
                "flip model, no wait for the refresh, but the system has no presents with tearing allowed: held \
                 to the screen's fixed rate, variable refresh does not follow",
            (false, _) =>
                "every present waits for the screen's refresh (WHISKEY_VSYNC): the fixed rate, not what variable \
                 refresh follows",
        }
    );
    refresh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vsync_switch_parses() {
        for off in ["", "  ", "0", " 0 ", "off", "OFF", "false"] {
            assert_eq!(parse(off), Some(false), "{off:?}");
        }
        for on in ["1", " 1 ", "on", "On", "TRUE"] {
            assert_eq!(parse(on), Some(true), "{on:?}");
        }
        for bad in ["2", "-1", "yes", "vsync", "1x", "adaptive"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn vsync_off_presents_as_before() {
        // Interval 0, the tearing flag where the system has it: whatever
        // Streamline says of DLSS-G.
        for refused in [false, true] {
            assert_eq!(params(false, refused, true), (0, true));
            assert_eq!(params(false, refused, false), (0, false));
        }
    }

    #[test]
    fn vsync_on_waits_for_the_refresh_without_the_tearing_flag() {
        for tearing in [false, true] {
            assert_eq!(params(true, false, tearing), (1, false));
            // DLSS-G cannot wait for the refresh: interval 0, still no flag.
            assert_eq!(params(true, true, tearing), (0, false));
        }
    }

    /// DXGI refuses `DXGI_PRESENT_ALLOW_TEARING` with any interval but 0.
    #[test]
    fn vsync_never_names_the_tearing_flag_with_an_interval() {
        for vsync in [false, true] {
            for refused in [false, true] {
                for tearing in [false, true] {
                    let (interval, flag) = params(vsync, refused, tearing);
                    assert!(!flag || (interval == 0 && tearing), "{vsync} {refused} {tearing}");
                }
            }
        }
    }

    #[test]
    fn vsync_variable_refresh_follows_only_presents_at_once_with_tearing_allowed() {
        assert!(follows_variable_refresh(0, true));
        assert!(!follows_variable_refresh(0, false));
        assert!(!follows_variable_refresh(1, true));
        assert!(!follows_variable_refresh(1, false));
        // The default on a system that has tearing follows; the switch does
        // not.
        let (interval, flag) = params(false, false, true);
        assert!(follows_variable_refresh(interval, flag));
        let (interval, flag) = params(true, false, true);
        assert!(!follows_variable_refresh(interval, flag));
    }

    #[test]
    fn vsync_display_mode_rates_of_the_default_are_none() {
        assert_eq!(rate(0), None);
        assert_eq!(rate(1), None);
        assert_eq!(rate(59), Some(59));
        assert_eq!(rate(144), Some(144));
    }
}
