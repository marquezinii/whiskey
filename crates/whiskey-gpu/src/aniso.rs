//! `WHISKEY_ANISO`: opt-in anisotropic filtering forced on the samplers the
//! title makes (`CreateSampler` and `CreateSamplerX`), so that textures seen
//! at a slant (roads, floors, walls along the view) keep their detail where
//! the title filters them trilinearly or with few samples. Unset, empty or
//! `0`: the title's own filters, the description untouched. `2`, `4`, `8` or
//! `16`: that many samples at most (`MaxAnisotropy`).
//!
//! - A trilinear sampler (linear minification, magnification and mip filter)
//!   becomes anisotropic with the level asked.
//! - A sampler the title made anisotropic keeps its filter and has its level
//!   raised to the one asked; one already above it keeps its own (the level
//!   is only raised, never lowered).
//!
//! Kept as the title made them: comparison samplers (shadows), minimum and
//! maximum reduction samplers, and every sampler with a point filter in it
//! (point, bilinear with a point mip filter, and the mixed ones). Anisotropic
//! filtering is linear in all three, so a sampler that asks for a point
//! filter somewhere would change in kind, not only in quality: the title
//! means the nearest texel, or the nearest level, where it says so.
//!
//! Known limits:
//!
//! - static samplers (those of shader code, in root signatures:
//!   `crate::pipeline`) are not touched: every field of a static sampler is
//!   part of its place in NVIDIA's table (`crate::pipeline::sampler_order`,
//!   `static-sampler-order.txt`) and of the root signature whose bytes name
//!   the pipelines' blobs on disk, so a level asked would make every
//!   pipeline again, and another level or none would make them all once
//!   more;
//! - the switch is read once, at the first sampler the title makes, and
//!   holds for the run: no sampler is made again for another level.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;

/// The environment variable's name.
pub(crate) const SWITCH: &str = "WHISKEY_ANISO";

/// The filter's bits (`D3D12_ENCODE_BASIC_FILTER`): a linear mip filter,
/// linear magnification, linear minification; anisotropic; and the two bits
/// of the reduction (plain 0, comparison 1, minimum 2, maximum 3).
const TRILINEAR: i32 = 0x15;
const ANISOTROPIC: i32 = 0x40;
const KIND: i32 = 0x7F;
const REDUCTION_SHIFT: u32 = 7;

/// The level a value names (`0`: none); `None` for one that names none.
pub(crate) fn parse(value: &str) -> Option<u32> {
    match value.trim() {
        "" | "0" => Some(0),
        "2" => Some(2),
        "4" => Some(4),
        "8" => Some(8),
        "16" => Some(16),
        _ => None,
    }
}

/// The level `WHISKEY_ANISO` names (`0`: none), read once; said when it is
/// on.
pub(crate) fn level() -> u32 {
    static LEVEL: OnceLock<u32> = OnceLock::new();
    *LEVEL.get_or_init(|| {
        let Ok(value) = std::env::var(SWITCH) else { return 0 };
        let Some(level) = parse(&value) else {
            tracing::warn!(value, "WHISKEY_ANISO: not 0, 2, 4, 8 or 16; taken as unset");
            return 0;
        };
        if level != 0 {
            tracing::info!(
                "WHISKEY_ANISO: {level}x anisotropic filtering on the samplers the title makes: its trilinear ones \
                 made anisotropic, its anisotropic ones raised to it (not those of shader code; not comparison, \
                 min/max, point or bilinear samplers)"
            );
        }
        level
    })
}

/// `desc` filtered anisotropically at `level` (2 to 16; `0`: as it was), or
/// as it was when it is one of the kinds kept (module comment).
fn apply(mut desc: D3D12_SAMPLER_DESC, level: u32) -> D3D12_SAMPLER_DESC {
    let filter = desc.Filter.0;
    // Comparison, minimum and maximum samplers, and any bit this does not
    // know: kept.
    if level == 0 || filter >> REDUCTION_SHIFT != 0 {
        return desc;
    }
    if filter & ANISOTROPIC != 0 {
        desc.MaxAnisotropy = desc.MaxAnisotropy.max(level);
    } else if filter & KIND == TRILINEAR {
        desc.Filter = D3D12_FILTER_ANISOTROPIC;
        desc.MaxAnisotropy = level;
    }
    desc
}

/// The sampler the title made, with the switch's level. Off (the default):
/// `desc` as it came, at the cost of one `OnceLock` read.
pub(crate) fn adjust(desc: D3D12_SAMPLER_DESC) -> D3D12_SAMPLER_DESC {
    match level() {
        0 => desc,
        level => apply(desc, level),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A console sampler: bilinear with linear mips unless `words` says
    /// otherwise.
    fn desc(words: impl FnOnce(&mut [u32; 27])) -> D3D12_SAMPLER_DESC {
        let mut w = [0u32; 27];
        w[1] = 1;
        w[2] = 1;
        w[3] = 2;
        w[10] = 1000.0f32.to_bits();
        words(&mut w);
        crate::sampler::console(&w)
    }

    /// A host sampler of `filter`, as a title gives one to `CreateSampler`.
    fn host(filter: i32, anisotropy: u32) -> D3D12_SAMPLER_DESC {
        D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(filter), MaxAnisotropy: anisotropy, ..desc(|_| ()) }
    }

    fn same(a: D3D12_SAMPLER_DESC, b: D3D12_SAMPLER_DESC) -> bool {
        format!("{a:?}") == format!("{b:?}")
    }

    #[test]
    fn aniso_switch_parses() {
        for off in ["", "  ", "0", " 0 "] {
            assert_eq!(parse(off), Some(0), "{off:?}");
        }
        for (value, level) in [("2", 2), ("4", 4), (" 8 ", 8), ("16", 16)] {
            assert_eq!(parse(value), Some(level), "{value:?}");
        }
        for bad in ["1", "3", "6", "12", "32", "-4", "16x", "x16", "on", "auto", "4.0"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn aniso_makes_trilinear_samplers_anisotropic() {
        let own = desc(|w| w[11] = (-0.5f32).to_bits());
        assert_eq!((own.Filter, own.MaxAnisotropy), (D3D12_FILTER_MIN_MAG_MIP_LINEAR, 1));
        for level in [2, 4, 8, 16] {
            let made = apply(own, level);
            assert_eq!((made.Filter, made.MaxAnisotropy), (D3D12_FILTER_ANISOTROPIC, level));
            // Everything else is as it was: addresses, bias, LOD range.
            let back = D3D12_SAMPLER_DESC { Filter: own.Filter, MaxAnisotropy: own.MaxAnisotropy, ..made };
            assert!(same(back, own));
        }
        let made = apply(host(D3D12_FILTER_MIN_MAG_MIP_LINEAR.0, 0), 8);
        assert_eq!((made.Filter, made.MaxAnisotropy), (D3D12_FILTER_ANISOTROPIC, 8));
    }

    #[test]
    fn aniso_raises_the_titles_level_and_never_lowers_it() {
        let four = desc(|w| (w[1], w[2], w[13]) = (3, 3, 4));
        assert_eq!((four.Filter, four.MaxAnisotropy), (D3D12_FILTER_ANISOTROPIC, 4));
        assert_eq!(apply(four, 16).MaxAnisotropy, 16);
        assert_eq!(apply(four, 8).MaxAnisotropy, 8);
        assert!(same(apply(four, 4), four));
        assert!(same(apply(four, 2), four));
        let sixteen = desc(|w| (w[1], w[2], w[13]) = (3, 3, 16));
        for level in [2, 4, 8, 16] {
            assert!(same(apply(sixteen, level), sixteen));
        }
        // Anisotropic with a point mip filter: raised, its filter kept.
        let made = apply(host(D3D12_FILTER_MIN_MAG_ANISOTROPIC_MIP_POINT.0, 2), 8);
        assert_eq!((made.Filter, made.MaxAnisotropy), (D3D12_FILTER_MIN_MAG_ANISOTROPIC_MIP_POINT, 8));
    }

    #[test]
    fn aniso_keeps_the_other_kinds_as_the_title_made_them() {
        let kept = |d: D3D12_SAMPLER_DESC| assert!(same(apply(d, 16), d), "{d:?}");
        // Comparison (a real test), minimum and maximum: trilinear and
        // anisotropic alike.
        kept(desc(|w| w[16] = 4));
        kept(desc(|w| w[5] = 1));
        kept(desc(|w| w[5] = 2));
        kept(desc(|w| (w[1], w[2], w[13], w[16]) = (3, 3, 4, 4)));
        kept(host(D3D12_FILTER_COMPARISON_MIN_MAG_MIP_LINEAR.0, 1));
        kept(host(D3D12_FILTER_COMPARISON_ANISOTROPIC.0, 4));
        kept(host(D3D12_FILTER_MINIMUM_MIN_MAG_MIP_LINEAR.0, 1));
        kept(host(D3D12_FILTER_MAXIMUM_ANISOTROPIC.0, 4));
        // A point filter anywhere: point, bilinear with point or no mips,
        // and the mixed ones.
        kept(desc(|w| (w[1], w[2]) = (0, 0)));
        kept(desc(|w| w[3] = 1));
        kept(desc(|w| w[3] = 0));
        for filter in [0x00, 0x01, 0x04, 0x05, 0x10, 0x11, 0x14] {
            kept(host(filter, 1));
        }
        // A plain sampler that names a function the host never uses is still
        // a plain sampler: the filter says what it is.
        let mut plain = desc(|_| ());
        plain.ComparisonFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        assert_eq!(apply(plain, 16).Filter, D3D12_FILTER_ANISOTROPIC);
        // No level: nothing, whatever the sampler.
        for d in [desc(|_| ()), desc(|w| (w[1], w[2], w[13]) = (3, 3, 4))] {
            assert!(same(apply(d, 0), d));
        }
    }

    /// Off (the default) hands the description back as it came.
    #[test]
    fn aniso_unset_leaves_the_description_alone() {
        if level() != 0 {
            return; // the environment sets it
        }
        for d in [desc(|_| ()), desc(|w| (w[1], w[2], w[13]) = (3, 3, 4)), desc(|w| w[16] = 4)] {
            assert!(same(adjust(d), d));
        }
    }
}
