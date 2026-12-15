//! How the pads' sticks answer small moves (`WHISKEY_STICK_CURVE`, the
//! launcher's Controller page): as they are read, which is what the console
//! gives the game, or eased near their rest so that a small move turns or
//! walks more slowly, for aiming finely or for hands that shake. A full push
//! stays a full push. Off unless chosen.
//!
//! The curve works on how far a stick is pushed, not on each axis, so a
//! diagonal keeps its direction. Only play is shaped: while the title shows a
//! menu, its pause, a modal or the weapon wheel (`crate::mouselook::pad_chooses`),
//! or the menu over the game is open, the sticks go as read, so a small push
//! still moves a selection. The title's map is told apart only with mouse and
//! keyboard on (its hooks are theirs); with them off, the map's own stick is
//! eased as in play where the title's pause does not cover it. For a build
//! whose screens cannot be told apart, nothing is shaped. The keyboard's and
//! the mouse's stand-in sticks come later and are not shaped either.
//!
//! The idea and the shape of the curve are VODKA's open pull request #2812
//! (skuza-oss/vodka, GPL-3.0-or-later), written again here.

use std::sync::OnceLock;

use super::PadState;

/// Which sticks are eased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Curve {
    /// As read.
    Plain,
    /// Both sticks.
    Smooth,
    /// The right stick only: the aim.
    SmoothAim,
}

impl Curve {
    fn parse(value: &str) -> Curve {
        match value.trim().to_ascii_lowercase().as_str() {
            "smooth" => Curve::Smooth,
            "smooth_aim" => Curve::SmoothAim,
            _ => Curve::Plain,
        }
    }
}

/// The curve chosen (`WHISKEY_STICK_CURVE`), read once.
fn chosen() -> Curve {
    static CURVE: OnceLock<Curve> = OnceLock::new();
    *CURVE.get_or_init(|| {
        let curve = std::env::var("WHISKEY_STICK_CURVE").map_or(Curve::Plain, |v| Curve::parse(&v));
        if curve != Curve::Plain {
            tracing::info!(?curve, "pads: the sticks are eased near their rest in play (WHISKEY_STICK_CURVE)");
        }
        curve
    })
}

/// A stick at (`x`, `y`), eased: its push squared. Most pads reach past a
/// distance of 1 on the diagonals; that distance is then the full push, so a
/// full push is left as it is.
fn eased(x: f32, y: f32) -> (f32, f32) {
    let reach = x.hypot(y);
    if reach == 0.0 || !reach.is_finite() {
        return (x, y);
    }
    let pushed = reach / reach.max(1.0);
    (x * pushed, y * pushed)
}

/// The pad with its sticks as the player chose, or as read while they pick
/// something (`choosing`, asked only when a curve is chosen; `None`: the
/// screens cannot be told apart).
pub(super) fn shaped(pad: PadState, choosing: impl FnOnce() -> Option<bool>) -> PadState {
    with(pad, chosen(), choosing)
}

fn with(mut pad: PadState, curve: Curve, choosing: impl FnOnce() -> Option<bool>) -> PadState {
    if curve == Curve::Plain || choosing() != Some(false) {
        return pad;
    }
    if curve == Curve::Smooth {
        (pad.left_x, pad.left_y) = eased(pad.left_x, pad.left_y);
    }
    (pad.right_x, pad.right_y) = eased(pad.right_x, pad.right_y);
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32), b: (f32, f32)) {
        assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5, "{a:?} is not {b:?}");
    }

    #[test]
    fn the_curve_eases_small_moves_and_keeps_the_full_push_and_the_direction() {
        near(eased(0.5, 0.0), (0.25, 0.0));
        near(eased(0.0, -0.2), (0.0, -0.04));
        near(eased(1.0, 0.0), (1.0, 0.0));
        // A diagonal past the circle is a full push, left as it is.
        near(eased(0.9, 0.9), (0.9, 0.9));
        // A diagonal keeps its direction.
        let (x, y) = eased(0.3, 0.4);
        near((x / y, x.hypot(y)), (0.75, 0.25));
        near(eased(0.0, 0.0), (0.0, 0.0));
        let (x, _) = eased(f32::NAN, 0.0);
        assert!(x.is_nan(), "nothing made of a reading that is none");
    }

    #[test]
    fn only_the_sticks_in_play_are_eased_and_the_rest_of_the_pad_is_left_alone() {
        let pad = PadState { buttons: 0x4, left_trigger: 0.5, right_trigger: 0.5, left_x: 0.5, left_y: 0.0, right_x: 0.0, right_y: 0.5 };
        let both = with(pad, Curve::Smooth, || Some(false));
        near((both.left_x, both.right_y), (0.25, 0.25));
        assert_eq!((both.buttons, both.left_trigger, both.right_trigger), (0x4, 0.5, 0.5));
        let aim = with(pad, Curve::SmoothAim, || Some(false));
        near((aim.left_x, aim.right_y), (0.5, 0.25));
        assert_eq!(with(pad, Curve::Smooth, || Some(true)), pad, "a menu goes by the stick as read");
        assert_eq!(with(pad, Curve::Smooth, || None), pad, "so does a build whose menus are not known");
        assert_eq!(with(pad, Curve::Plain, || panic!("not asked when nothing is chosen")), pad);
    }

    #[test]
    fn the_curve_is_read_from_its_switch() {
        assert_eq!(Curve::parse("smooth"), Curve::Smooth);
        assert_eq!(Curve::parse(" Smooth_Aim "), Curve::SmoothAim);
        assert_eq!(Curve::parse("default"), Curve::Plain);
        assert_eq!(Curve::parse(""), Curve::Plain);
    }
}
