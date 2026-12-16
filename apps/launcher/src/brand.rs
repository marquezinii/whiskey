//! Whiskey's look: its marks (the glass and the wordmark, drawn in any colour from one-channel
//! pictures made from the brand's artwork, `res/*.a8`) and its colours.
//!
//! The window is the glass. Its ink and cream are the artwork's own; the whiskey in it is amber,
//! lighter where light catches its surface and darker toward the foot, and amber is what can be
//! pressed. Everything else stays in the ink, so the one warm thing on a page is what matters.

use crate::canvas::{Mask, Rgb};

/// The glass with its ice.
pub const MARK: Mask = Mask { w: 304, h: 256, data: include_bytes!("../res/mark.a8") };
/// The name, in the brand's letters.
pub const WORDMARK: Mask = Mask { w: 842, h: 200, data: include_bytes!("../res/wordmark.a8") };

const _: () = assert!(MARK.data.len() == MARK.w * MARK.h && WORDMARK.data.len() == WORDMARK.w * WORDMARK.h);

/// The page behind everything, top and bottom.
pub const INK: Rgb = Rgb(14, 12, 11);
pub const INK_HIGH: Rgb = Rgb(26, 21, 17);
/// Surfaces over the page: a group of rows, and what stands on it.
pub const PANEL: Rgb = Rgb(23, 19, 15);
pub const RAISED: Rgb = Rgb(35, 29, 24);
/// Text: the brand's cream, then quieter. `DIM` still reads at 4.5:1 on the panel.
pub const CREAM: Rgb = Rgb(242, 233, 218);
pub const SOFT: Rgb = Rgb(201, 190, 172);
pub const DIM: Rgb = Rgb(150, 139, 123);
pub const FAINT: Rgb = Rgb(96, 88, 78);
/// What can be pressed, and the line where the whiskey meets the air.
pub const AMBER: Rgb = Rgb(227, 164, 74);
pub const AMBER_HOT: Rgb = Rgb(246, 196, 119);
pub const COPPER: Rgb = Rgb(184, 106, 34);
/// The whiskey on the home page, from its surface down to the foot of the glass: deep enough that
/// small cream text on it reads at 4.5:1.
pub const LIQUID_TOP: Rgb = Rgb(118, 66, 19);
pub const LIQUID_MID: Rgb = Rgb(88, 47, 14);
pub const LIQUID_FOOT: Rgb = Rgb(44, 24, 8);
/// Text on amber.
pub const ON_AMBER: Rgb = Rgb(42, 23, 6);
/// How a thing stands: fine, something to do, something wrong.
pub const GOOD: Rgb = Rgb(156, 203, 151);
pub const WARN: Rgb = Rgb(240, 160, 96);
pub const BAD: Rgb = Rgb(232, 104, 92);
pub const BLACK: Rgb = Rgb(0, 0, 0);
pub const WHITE: Rgb = Rgb(255, 255, 255);

/// Where the project lives.
pub const REPOSITORY: &str = "marquezinii/whiskey";
pub const WEBSITE: &str = "https://github.com/marquezinii/whiskey";
