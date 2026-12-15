//! Whiskey's look: its marks (the glass and the wordmark, drawn in any colour from one-channel
//! pictures made from the brand's artwork, `res/*.a8`) and its colours: near-black and cream, as
//! the artwork is, with whiskey's amber for what can be pressed.

use crate::canvas::{Mask, Rgb};

/// The glass with its ice.
pub const MARK: Mask = Mask { w: 304, h: 256, data: include_bytes!("../res/mark.a8") };
/// The name, in the brand's letters.
pub const WORDMARK: Mask = Mask { w: 842, h: 200, data: include_bytes!("../res/wordmark.a8") };

const _: () = assert!(MARK.data.len() == MARK.w * MARK.h && WORDMARK.data.len() == WORDMARK.w * WORDMARK.h);

/// The page behind everything, top and bottom.
pub const INK: Rgb = Rgb(14, 12, 11);
pub const INK_HIGH: Rgb = Rgb(27, 22, 18);
/// Panels over the page.
pub const PANEL: Rgb = Rgb(24, 20, 17);
pub const RAISED: Rgb = Rgb(38, 32, 27);
/// Text: the brand's cream, then quieter.
pub const CREAM: Rgb = Rgb(242, 233, 218);
pub const SOFT: Rgb = Rgb(201, 190, 172);
pub const DIM: Rgb = Rgb(143, 133, 118);
pub const FAINT: Rgb = Rgb(96, 88, 78);
/// What can be pressed, and PLAY.
pub const AMBER: Rgb = Rgb(227, 164, 74);
pub const AMBER_HOT: Rgb = Rgb(244, 190, 108);
pub const COPPER: Rgb = Rgb(190, 118, 40);
/// Text on amber.
pub const ON_AMBER: Rgb = Rgb(30, 18, 6);
/// Something to do, and something wrong.
pub const WARN: Rgb = Rgb(236, 142, 84);
pub const BAD: Rgb = Rgb(232, 96, 86);
pub const GOOD: Rgb = Rgb(140, 200, 150);
pub const BLACK: Rgb = Rgb(0, 0, 0);
pub const WHITE: Rgb = Rgb(255, 255, 255);

/// Where the project lives.
pub const REPOSITORY: &str = "marquezinii/whiskey";
pub const WEBSITE: &str = "https://github.com/marquezinii/whiskey";
