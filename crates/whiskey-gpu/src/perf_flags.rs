//! Switches for the layer's CPU-side work, each read from the environment
//! once, when the code it switches first asks.
//!
//! Ported from larp (larpcity/larp, commits 79a3a467 and 7404959e),
//! GPL-3.0-or-later: [`opt_record_priority`] and its tests. larp reads it
//! through a parser its core crate shares; this crate has none, so the
//! words are matched here ([`switch_on`] for the plain on-or-off ones).

use std::sync::OnceLock;

/// Whether a switch's value turns it on: anything but `0`, `off`, `false`
/// or blanks, whatever the case and with the blanks around it left out
/// (`set WHISKEY_X=0 ` in a `.cmd` keeps the blank).
pub(crate) fn switch_on(value: &str) -> bool {
    !matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "")
}

/// [`switch_on`] for the environment variable `name`; `unset` where it is
/// not set.
pub(crate) fn switch(name: &str, unset: bool) -> bool {
    std::env::var_os(name).map_or(unset, |v| switch_on(&v.to_string_lossy()))
}

/// The once-a-second look at the card's memory (`crate::hostmem::second`)
/// is made by a thread of its own (`WHISKEY_MEMORY_LOOK_ASIDE`, on unless
/// `0` or `off`). It asks the system for the memory's budget and use, and
/// on the presenting thread, right behind a present, that took 3.5 to 4 ms
/// in about half of the seconds and once 16.5 ms (larp-amd's measurement,
/// not this tree's). Off: the presenting thread asks, as before.
pub(crate) fn memory_look_aside() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switch("WHISKEY_MEMORY_LOOK_ASIDE", true);
        if !on {
            tracing::info!("card memory: looked at once a second by the presenting thread (WHISKEY_MEMORY_LOOK_ASIDE)");
        }
        on
    })
}

/// Whether host objects that a table of the layer's hands out are made with
/// that table's lock let go and put in under it afterwards
/// (`WHISKEY_MAKE_OUTSIDE_LOCKS`, on unless `0`, `off`, `false` or blank):
/// the windows of title memory outside buffers (`crate::shadow`, a 4 MiB
/// buffer made and mapped by the driver), and the heap pieces of reserved
/// buffers' chunks (`crate::sparse`, where a take may make a heap). With the
/// lock held, every recording thread that asks for a window, made or not,
/// waits for the driver's call; and every thread that takes or drops a span
/// of a reserved buffer, and the submission, which collects the chunks to
/// map from that table, wait for the heap. What is handed out is the same
/// either way; off holds the lock throughout, as before.
pub(crate) fn make_outside_locks() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switch("WHISKEY_MAKE_OUTSIDE_LOCKS", true);
        if !on {
            tracing::info!("host objects are made with their tables locked (WHISKEY_MAKE_OUTSIDE_LOCKS)");
        }
        on
    })
}

/// Whether the card's memory figures the layer's bounds go by
/// (`crate::cardmem`, once a frame) are asked of the system by a thread of
/// their own (`WHISKEY_CARD_LOOK_ASIDE`, on unless `0`, `off`, `false` or
/// blank). The first caller of a frame, a title thread making a copy or
/// placing a texture, asked before, with every other such thread waiting
/// on it (larp-amd measured 3.5 to 16.5 ms for its once-a-second look, which
/// asks the system the same and more, on its tree's presenting thread; this
/// one's look is not measured). Aside, the callers go by the look
/// before until the new one is in: figures up to a frame older. Off: the
/// first caller of a frame asks, as before.
pub(crate) fn card_look_aside() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switch("WHISKEY_CARD_LOOK_ASIDE", true);
        if !on {
            tracing::info!("card memory: the first thread of a frame that needs the figures asks for them (WHISKEY_CARD_LOOK_ASIDE)");
        }
        on
    })
}

/// `WHISKEY_RECORD_PRIORITY` (opt-in): 1 (`1`, `on` or `highest`) raises
/// the title's recording threads to `THREAD_PRIORITY_HIGHEST`
/// (`crate::list`'s `recording_priority`); 2 (`ab`) switches that at every
/// frame-rate line of the log, for a measurement in one run; 0 (unset, `0`
/// or `off`) leaves them as the title made them, which is what a run
/// without the setting does. A value that is none of these is said once
/// and read as unset.
pub(crate) fn opt_record_priority() -> u8 {
    *RECORD_PRIORITY.get_or_init(|| {
        let value = std::env::var_os("WHISKEY_RECORD_PRIORITY");
        let mode = record_priority_mode(value.as_deref()).unwrap_or_else(|| {
            tracing::warn!(
                "recording threads: WHISKEY_RECORD_PRIORITY={} is none of 0, off, 1, on, highest and ab; \
                 they keep the priority the title gave them",
                value.as_deref().unwrap_or_default().to_string_lossy()
            );
            0
        });
        if let Some(what) = record_priority_text(mode) {
            tracing::info!(mode, "recording threads: {what} (WHISKEY_RECORD_PRIORITY)");
        }
        mode
    })
}

/// [`opt_record_priority`]'s mode, read once.
static RECORD_PRIORITY: OnceLock<u8> = OnceLock::new();

/// [`opt_record_priority`]'s mode if it has been read (at the first reset
/// of a title list), else 0, without reading it: a report line asks this
/// and says nothing of the setting before the title has recorded anything.
pub(crate) fn record_priority_if_read() -> u8 {
    RECORD_PRIORITY.get().copied().unwrap_or(0)
}

/// The mode a value of `WHISKEY_RECORD_PRIORITY` asks for
/// ([`opt_record_priority`]): unset or empty is 0, the listed words map to
/// 0/0/1/1/1/2 whatever their case and with the blanks around them left out
/// (`set WHISKEY_RECORD_PRIORITY=1 ` in a `.cmd` keeps the blank), and any
/// other spelling is none, for the caller to say.
fn record_priority_mode(value: Option<&std::ffi::OsStr>) -> Option<u8> {
    let Some(value) = value else { return Some(0) };
    match value.to_str()?.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => Some(0),
        "1" | "on" | "highest" => Some(1),
        "ab" => Some(2),
        _ => None,
    }
}

/// What a [`record_priority_mode`] does, for its line at the first read:
/// none for 0, which leaves the threads as the title made them, so a run
/// without the setting says nothing of a priority it never set.
fn record_priority_text(mode: u8) -> Option<&'static str> {
    match mode {
        1 => Some("the title's threads that record its lists run at HIGHEST priority"),
        2 => Some(
            "the title's threads that record its lists run at HIGHEST priority, switched off and on again at \
             every frame-rate line of the log (ab)",
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::{record_priority_mode, record_priority_text, switch_on};

    #[test]
    fn a_switch_is_off_for_zero_off_false_and_blanks_and_on_otherwise() {
        for off in ["0", "off", "OFF", "false", "", " 0 ", "0 ", "Off\r\n"] {
            assert!(!switch_on(off), "{off:?}");
        }
        for on in ["1", "on", "true", "yes", " 1", "2"] {
            assert!(switch_on(on), "{on:?}");
        }
    }

    #[test]
    fn record_priority_is_opt_in() {
        for (v, mode) in [
            (None, Some(0)),
            (Some(""), Some(0)),
            (Some("  "), Some(0)),
            (Some("0"), Some(0)),
            (Some("off"), Some(0)),
            (Some("1"), Some(1)),
            (Some(" on "), Some(1)),
            (Some("ON"), Some(1)),
            (Some("highest"), Some(1)),
            (Some("Highest\r\n"), Some(1)),
            (Some("ab"), Some(2)),
            (Some("AB\r\n"), Some(2)),
            // Not a word of the setting: said by the caller, read as unset.
            (Some("yes"), None),
            (Some("2"), None),
            (Some("high"), None),
        ] {
            assert_eq!(record_priority_mode(v.map(OsStr::new)), mode, "{v:?}");
        }
    }

    #[test]
    fn record_priority_says_what_each_mode_does() {
        let text = |v: &str| record_priority_text(record_priority_mode(Some(OsStr::new(v))).unwrap_or(0));
        // Off, or not a word of the setting: the threads keep the title's
        // priority, so no line claims one.
        for v in ["0", "off", "", "yes"] {
            assert_eq!(text(v), None, "{v:?} sets no priority and says none");
        }
        assert_eq!(record_priority_text(0), None);
        let on = text("highest").expect("mode 1 says what it sets");
        assert!(on.contains("HIGHEST"), "mode 1 names the priority: {on:?}");
        let ab = text("ab").expect("mode 2 says what it does");
        assert!(ab.contains("every frame-rate line"), "mode 2 says it switches: {ab:?}");
        assert_ne!(on, ab, "the two modes say different things");
    }
}
