//! The pads' switches: what `options.ini` says of the button symbols, a DualSense's adaptive
//! triggers and haptics, a PlayStation pad's touchpad, the vibration that follows the device in
//! use and the accessibility options (face buttons swapped, the sticks' curve), as the layer takes
//! them.

use crate::options::{Options, PadSymbols, StickCurve, Touchpad};
use std::ffi::OsString;

/// The layer's switches for the pads. A feature left on is left to the layer (on while a
/// PlayStation pad is connected); one turned off is told so.
pub fn env(o: &Options) -> Vec<(&'static str, OsString)> {
    let mut env: Vec<(&'static str, OsString)> = vec![(
        "WHISKEY_PROMPTS",
        match o.pad_symbols {
            PadSymbols::Auto => "auto",
            PadSymbols::Xbox => "xbox",
            PadSymbols::PlayStation => "playstation",
        }
        .into(),
    )];
    if !o.adaptive_triggers {
        env.push(("WHISKEY_DS_TRIGGERS", "0".into()));
    } else if o.trigger_strength > 0 {
        env.push(("WHISKEY_DS_TRIGGER_STRENGTH", if o.trigger_strength == 1 { "medium" } else { "weak" }.into()));
    }
    if !o.haptics {
        env.push(("WHISKEY_DS_HAPTICS", "0".into()));
    }
    env.push((
        "WHISKEY_DS_TOUCHPAD",
        match o.touchpad {
            Touchpad::On => "on",
            Touchpad::Map => "map",
            Touchpad::Split => "split",
            Touchpad::Off => "off",
        }
        .into(),
    ));
    if !o.vibration_follows_input {
        env.push(("WHISKEY_VIBRATION_FOLLOWS_INPUT", "0".into()));
    }
    if o.swap_face_buttons {
        env.push(("WHISKEY_SWAP_FACE_BUTTONS", "1".into()));
    }
    match o.stick_curve {
        StickCurve::Default => {}
        StickCurve::Smooth => env.push(("WHISKEY_STICK_CURVE", "smooth".into())),
        StickCurve::SmoothAim => env.push(("WHISKEY_STICK_CURVE", "smooth_aim".into())),
    }
    env
}

/// A pad by the maker's and the product's numbers its device path holds.
fn known(vendor: u32, product: u32) -> Option<&'static str> {
    Some(match (vendor, product) {
        (0x054C, 0x0CE6) => "DualSense (PS5)",
        (0x054C, 0x0DF2) => "DualSense Edge (PS5)",
        (0x054C, 0x05C4 | 0x09CC | 0x0BA0) => "DualShock 4 (PS4)",
        (0x057E, 0x2009) => "Nintendo Switch Pro Controller",
        (0x045E, _) => "Xbox controller",
        _ => return None,
    })
}

/// The number after `key` in a device path (`VID_054C`, or by Bluetooth `VID&0002054c`): its
/// last four hexadecimal digits.
fn number_after(path: &str, key: &str) -> Option<u32> {
    let rest = &path[path.find(key)? + key.len()..];
    let rest = rest.trim_start_matches(['_', '&']);
    let digits: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
    u32::from_str_radix(&digits[digits.len().saturating_sub(4)..], 16).ok()
}

/// The pad a device path names: its name and how it is connected, if it is a game pad's.
pub fn named(path: &str) -> Option<String> {
    let upper = path.to_ascii_uppercase();
    let (vendor, product) = (number_after(&upper, "VID")?, number_after(&upper, "PID")?);
    // `IG_` marks a device XInput lists: an Xbox pad, or one a remapper presents as one.
    let name = known(vendor, product).or(upper.contains("IG_").then_some("Xbox controller"))?;
    let bluetooth = upper.contains("00001124-0000-1000-8000-00805F9B34FB") || upper.contains("BTHENUM") || upper.contains("BTHLE");
    Some(format!("{name} \u{b7} {}", if bluetooth { "Bluetooth" } else { "USB" }))
}

/// The pads connected now, each named once.
pub fn connected() -> Vec<String> {
    use windows_sys::Win32::UI::Input::{GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME, RIM_TYPEHID};
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: the first call only counts; the second fills a list of that many.
    let devices = unsafe {
        if GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size) != 0 || count == 0 {
            return Vec::new();
        }
        let mut devices = vec![std::mem::zeroed::<RAWINPUTDEVICELIST>(); count as usize];
        let filled = GetRawInputDeviceList(devices.as_mut_ptr(), &mut count, size);
        if filled == u32::MAX {
            return Vec::new();
        }
        devices.truncate(filled as usize);
        devices
    };
    let mut pads: Vec<String> = Vec::new();
    for device in devices.iter().filter(|d| d.dwType == RIM_TYPEHID) {
        let mut path = [0u16; 512];
        let mut len = path.len() as u32;
        // SAFETY: a buffer of `len` characters for the device's path.
        let read = unsafe { GetRawInputDeviceInfoW(device.hDevice, RIDI_DEVICENAME, path.as_mut_ptr().cast(), &mut len) };
        if read == 0 || read == u32::MAX {
            continue;
        }
        let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        if let Some(pad) = named(&String::from_utf16_lossy(&path[..end]))
            && !pads.contains(&pad)
        {
            pads.push(pad);
        }
    }
    pads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_is_named_from_its_device_path() {
        let usb = "\\\\?\\HID#VID_054C&PID_0CE6&MI_03#8&1a2b3c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(named(usb).as_deref(), Some("DualSense (PS5) \u{b7} USB"));
        let bluetooth = "\\\\?\\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&09cc#9&abc&0&0000#{4d1e55b2}";
        assert_eq!(named(bluetooth).as_deref(), Some("DualShock 4 (PS4) \u{b7} Bluetooth"));
        let xbox = "\\\\?\\HID#VID_045E&PID_0B12&IG_00#7&123&0&0000#{4d1e55b2}";
        assert_eq!(named(xbox).as_deref(), Some("Xbox controller \u{b7} USB"));
        let remapped = "\\\\?\\HID#VID_2DC8&PID_3106&IG_00#7&123&0&0000#{4d1e55b2}";
        assert_eq!(named(remapped).as_deref(), Some("Xbox controller \u{b7} USB"));
        assert_eq!(named("\\\\?\\HID#VID_046D&PID_C52B&MI_00#mouse"), None, "a mouse is no pad");
        assert_eq!(named("nothing"), None);
    }

    #[test]
    fn a_feature_left_on_is_left_to_the_layer() {
        let read = |o: &Options| env(o).into_iter().map(|(k, v)| (k, v.to_string_lossy().into_owned())).collect::<Vec<_>>();
        let plain = read(&Options::default());
        assert_eq!(plain, [("WHISKEY_PROMPTS", "auto".to_owned()), ("WHISKEY_DS_TOUCHPAD", "on".to_owned())]);
        let o = Options {
            adaptive_triggers: false,
            haptics: false,
            pad_symbols: PadSymbols::PlayStation,
            trigger_strength: 2,
            vibration_follows_input: false,
            swap_face_buttons: true,
            stick_curve: StickCurve::Smooth,
            ..Options::default()
        };
        let set = read(&o);
        let get = |k: &str| set.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("WHISKEY_PROMPTS"), Some("playstation"));
        assert_eq!((get("WHISKEY_DS_TRIGGERS"), get("WHISKEY_DS_HAPTICS")), (Some("0"), Some("0")));
        assert_eq!(get("WHISKEY_VIBRATION_FOLLOWS_INPUT"), Some("0"));
        assert_eq!((get("WHISKEY_SWAP_FACE_BUTTONS"), get("WHISKEY_STICK_CURVE")), (Some("1"), Some("smooth")));
        assert_eq!(get("WHISKEY_DS_TRIGGER_STRENGTH"), None, "no strength for triggers that are off");
        let weak = read(&Options { trigger_strength: 1, ..Options::default() });
        assert!(weak.contains(&("WHISKEY_DS_TRIGGER_STRENGTH", "medium".to_owned())));
    }
}
