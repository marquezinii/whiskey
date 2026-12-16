//! How every crate of the layer reads a switch: a `WHISKEY_*` variable that
//! turns something on or off. One reading for all of them, so that `=0`,
//! `=off` and `=false` say the same to each, and a launcher or a `.cmd` that
//! writes one of those words is not read as asking for the opposite.
//!
//! A switch is off for `0`, `off`, `false` or `no`, whatever the case and
//! with the blanks around it left out (`set WHISKEY_X=0 ` in a `.cmd` keeps
//! the blank), and on for any other word. Unset, or set to blanks alone, it
//! says nothing: the layer does what it does without it.

/// Whether a switch's value turns it on: anything but `0`, `off`, `false`,
/// `no` or blanks, whatever the case and with the blanks around it left out.
pub fn switch_on(value: &str) -> bool {
    !matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no" | "")
}

/// What a switch's value says (`None`: not set): `unset` for none or for
/// blanks alone, else [`switch_on`].
pub fn switch_value(value: Option<&str>, unset: bool) -> bool {
    match value.map(str::trim) {
        None | Some("") => unset,
        Some(v) => switch_on(v),
    }
}

/// [`switch_value`] for the environment variable `name`.
pub fn switch(name: &str, unset: bool) -> bool {
    switch_value(std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()).as_deref(), unset)
}

/// What the value of a switch the layer otherwise decides by itself says
/// (`None`: not set): on for `1`, `on`, `true` or `yes`, off for the words
/// [`switch_on`] reads as off, and nothing, for the layer to decide, where
/// it is unset, blank or any other word (`auto`).
pub fn switch_said(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "1" | "on" | "true" | "yes" => Some(true),
        v if !switch_on(v) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{switch_on, switch_said, switch_value};

    #[test]
    fn a_switch_is_off_for_zero_off_false_no_and_blanks_and_on_otherwise() {
        for off in ["0", "off", "OFF", "false", "False", "no", "NO", "", " 0 ", "0 ", "Off\r\n"] {
            assert!(!switch_on(off), "{off:?}");
        }
        for on in ["1", "on", "true", "yes", " 1", "2", "clear"] {
            assert!(switch_on(on), "{on:?}");
        }
    }

    #[test]
    fn an_unset_or_blank_switch_is_what_the_layer_does_without_it() {
        for unset in [false, true] {
            assert_eq!(switch_value(None, unset), unset);
            assert_eq!(switch_value(Some(""), unset), unset);
            assert_eq!(switch_value(Some("  \r\n"), unset), unset);
            assert!(!switch_value(Some(" off "), unset));
            assert!(!switch_value(Some("0"), unset));
            assert!(switch_value(Some("1"), unset));
            assert!(switch_value(Some("True"), unset));
        }
    }

    #[test]
    fn a_switch_the_layer_decides_says_on_off_or_nothing() {
        for (v, said) in [
            (None, None),
            (Some(""), None),
            (Some(" "), None),
            (Some("auto"), None),
            (Some("2"), None),
            (Some("1"), Some(true)),
            (Some(" On "), Some(true)),
            (Some("TRUE"), Some(true)),
            (Some("yes"), Some(true)),
            (Some("0"), Some(false)),
            (Some(" off"), Some(false)),
            (Some("False"), Some(false)),
            (Some("no"), Some(false)),
        ] {
            assert_eq!(switch_said(v), said, "{v:?}");
        }
    }
}
