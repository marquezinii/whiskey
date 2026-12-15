//! The launcher's two languages, English and Brazilian Portuguese: every text is written in both
//! where it is used ([`tr`]), and the one shown is Windows' own unless `options.ini` names one.

use crate::options::Language;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    English,
    Portuguese,
}

static NOW: AtomicU8 = AtomicU8::new(0);

/// The language shown.
pub fn now() -> Lang {
    if NOW.load(Ordering::Relaxed) == 1 { Lang::Portuguese } else { Lang::English }
}

/// Shows the language `chosen` names; Windows' own for [`Language::Auto`].
pub fn set(chosen: Language) {
    let lang = match chosen {
        Language::English => Lang::English,
        Language::Portuguese => Lang::Portuguese,
        Language::Auto => windows(),
    };
    NOW.store(u8::from(lang == Lang::Portuguese), Ordering::Relaxed);
}

/// Windows' language for this user: Portuguese if its primary language is (`LANG_PORTUGUESE`).
fn windows() -> Lang {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: a plain query.
    let id = unsafe { GetUserDefaultUILanguage() };
    if id & 0x3FF == 0x16 { Lang::Portuguese } else { Lang::English }
}

/// `en` or `pt`, as the language shown is.
pub fn tr<'a>(en: &'a str, pt: &'a str) -> &'a str {
    match now() {
        Lang::English => en,
        Lang::Portuguese => pt,
    }
}
