//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)
//!
//! The level bias is the sum of the description's two ([`level_bias`]): the
//! second is where the title puts its upscaler's. Known limit: the
//! immediate samplers of shader code (`whiskey_shader` `emit::sampler`) read
//! the first alone, their secondary bias (bits 14 to 19 of their third word)
//! left out; reading it would change every pipeline's key
//! (`crate::pipeline::sampler_order`) and make the cache's pipelines again,
//! for samplers it is not known the title gives one.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    fn host(&self) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        let aniso = self.mag >= 2 || self.min >= 2;
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            0x55
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        // A level that is no number is the lowest one (0 for the first), an
        // infinite one the largest finite, the highest no lower than the
        // lowest. Without a mip filter the console samples mip 0 only.
        let min_lod = finite_lod(self.min_lod, 0.0);
        let max_lod = if self.mip == 0 {
            min_lod
        } else {
            finite_lod(self.max_lod, min_lod).max(min_lod)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: address_mode(self.address[0]),
            AddressV: address_mode(self.address[1]),
            AddressW: address_mode(self.address[2]),
            MipLODBias: self.bias,
            MaxAnisotropy: if aniso {
                self.anisotropy.clamp(1, 16)
            } else {
                1
            },
            ComparisonFunc: comparison_func(self.compare),
            BorderColor: self.border.map(border_component),
            MinLOD: min_lod,
            MaxLOD: max_lod,
        }
    }
}

// The fields of a description go to the host as they are where they are
// valid; others become the nearest valid ones: the host removed the device
// for a sampler of an invalid field. From larp-amd (iceboerg00/larp-amd,
// GPL-3.0-or-later) pull request 1365.

/// A host address mode (wrap 1 ... mirror once 5); any other clamps.
fn address_mode(mode: u32) -> D3D12_TEXTURE_ADDRESS_MODE {
    match mode {
        1..=5 => D3D12_TEXTURE_ADDRESS_MODE(mode as i32),
        _ => D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
    }
}

/// A host comparison function (never 1 ... always 8); 0 and any other are
/// never.
fn comparison_func(func: u32) -> D3D12_COMPARISON_FUNC {
    match func {
        1..=8 => D3D12_COMPARISON_FUNC(func as i32),
        _ => D3D12_COMPARISON_FUNC_NEVER,
    }
}

/// A level the host takes: `fallback` for one that is no number, an
/// infinite one the largest finite.
fn finite_lod(value: f32, fallback: f32) -> f32 {
    if value.is_nan() { fallback } else { value.clamp(-D3D12_FLOAT32_MAX, D3D12_FLOAT32_MAX) }
}

/// A border colour component within [0, 1], as the host takes it; one that
/// is no number is 0. (Less than the console where the title asks a border
/// past 1 of a float texture.)
fn border_component(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value.clamp(D3D12_MIN_BORDER_COLOR_COMPONENT, D3D12_MAX_BORDER_COLOR_COMPONENT) }
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
pub(crate) fn console(words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: level_bias(f(11), if secondary_bias_on() { f(12) } else { 0.0 }),
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host()
}

/// Whether the console description `words` carries a secondary level bias
/// the host takes ([`level_bias`]): the title's upscaler's, which
/// `WHISKEY_MIP_BIAS=auto` must not add again (`crate::mip_bias`).
pub(crate) fn upscaler_bias(words: &[u32; 27]) -> bool {
    let second = f32::from_bits(words[12]);
    secondary_bias_on() && second.is_finite() && second != 0.0
}

/// The host's level bias for the console description's two: its LOD bias
/// (word 11) and its secondary LOD bias (word 12), summed, within what the
/// host takes.
///
/// The console's sampler adds both to the level it computes: `LOD_BIAS`
/// (signed, 5.8) and `LOD_BIAS_SEC` (signed, 1.4, so -2 to 1.9375: a larger
/// one stops there, as the field does). The second is where the title puts
/// its upscaler's bias (-1 at the full size, -1.58 at two thirds, -2 at
/// half): left out, every texture was sampled as the render size would
/// sample it, not the output's, a level or two blurrier than the console
/// under an upscaler. A word that is no number is no bias. From larp-amd
/// (iceboerg00/larp-amd, GPL-3.0-or-later) and VODKA (skuza-oss/vodka,
/// GPL-3.0-or-later) pull request 1099.
fn level_bias(first: f32, second: f32) -> f32 {
    /// `LOD_BIAS_SEC`'s range: six bits, four of them fraction.
    const SECOND: (f32, f32) = (-2.0, 31.0 / 16.0);
    let number = |v: f32| if v.is_finite() { v } else { 0.0 };
    let second = number(second).clamp(SECOND.0, SECOND.1);
    // (A lone first bias goes through as it came.)
    let sum = if second == 0.0 { number(first) } else { number(first) + second };
    sum.clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
}

/// Whether the title's secondary level bias is read: unless
/// `WHISKEY_SECONDARY_BIAS=0`, which leaves it out as before.
fn secondary_bias_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("WHISKEY_SECONDARY_BIAS").map_or(true, |v| v.trim() != "0");
        if !on {
            tracing::info!("samplers: the title's secondary level bias is left out (WHISKEY_SECONDARY_BIAS=0)");
        }
        on
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A console description with these two bias words, linear filters and
    /// levels, and nothing else.
    fn described(first: f32, second: f32) -> [u32; 27] {
        let mut words = [0u32; 27];
        (words[1], words[2], words[3]) = (1, 1, 2);
        words[10] = 13.0f32.to_bits();
        words[11] = first.to_bits();
        words[12] = second.to_bits();
        words
    }

    #[test]
    fn the_secondary_bias_reaches_the_host_sampler() {
        if !secondary_bias_on() {
            return; // the environment leaves it out
        }
        // As the title writes its upscaler's bias: the second word alone.
        assert_eq!(console(&described(0.0, -2.0)).MipLODBias, -2.0);
        assert_eq!(console(&described(0.0, -1.5)).MipLODBias, -1.5);
        assert!(upscaler_bias(&described(0.0, -1.5)));
        // None has none; the first alone as before; the two summed.
        assert_eq!(console(&described(0.0, 0.0)).MipLODBias, 0.0);
        assert!(!upscaler_bias(&described(0.5, 0.0)));
        assert_eq!(console(&described(0.5, 0.0)).MipLODBias, 0.5);
        assert_eq!(console(&described(-0.25, -2.0)).MipLODBias, -2.25);
        assert!(!upscaler_bias(&described(0.0, f32::NAN)));
    }

    #[test]
    fn a_bias_stays_within_what_the_hardware_and_the_host_take() {
        // The second stops at its field's ends.
        assert_eq!(level_bias(0.0, -2.585), -2.0);
        assert_eq!(level_bias(1.0, 3.0), 2.9375);
        // The sum stops at the host's.
        assert_eq!(level_bias(-15.0, -2.0), D3D12_MIP_LOD_BIAS_MIN);
        assert_eq!(level_bias(15.0, 1.0), D3D12_MIP_LOD_BIAS_MAX);
        // A word that is no number is none.
        assert_eq!(level_bias(f32::NAN, -4.0), -2.0);
        assert_eq!(level_bias(0.5, f32::INFINITY), 0.5);
        // A lone first bias goes through bit for bit.
        assert_eq!(level_bias(-0.0, 0.0).to_bits(), (-0.0f32).to_bits());
    }

    /// A bilinear sampler with linear mips that wraps.
    fn plain() -> Fields {
        Fields {
            mag: 1,
            min: 1,
            mip: 2,
            mode: 0,
            address: [1; 3],
            anisotropy: 8,
            compare: 1,
            min_lod: 0.0,
            max_lod: 8.0,
            bias: 0.5,
            border: [0.0; 4],
        }
    }

    #[test]
    fn valid_fields_reach_the_host_as_they_are() {
        for address in 1..=5u32 {
            for compare in 0..=8u32 {
                for (min_lod, max_lod) in [(0.0, 0.0), (0.0, 8.0), (-2.5, 13.0), (1.0, f32::MAX), (-f32::MAX, f32::MAX)] {
                    for border in [[0.0; 4], [1.0; 4], [0.25, 0.5, 0.75, 1.0], [-0.0, 0.0, 1.0, 0.0]] {
                        for mip in 0..=2 {
                            let other = address % 5 + 1;
                            let f = Fields { address: [address, other, 3], compare, min_lod, max_lod, border, mip, ..plain() };
                            let d = f.host();
                            let at = format!("{f:?}");
                            assert_eq!([d.AddressU.0, d.AddressV.0, d.AddressW.0], [address as i32, other as i32, 3], "{at}");
                            assert_eq!(d.ComparisonFunc.0, compare.max(1) as i32, "{at}");
                            assert_eq!(d.BorderColor.map(f32::to_bits), border.map(f32::to_bits), "{at}");
                            assert_eq!(d.MinLOD, min_lod, "{at}");
                            assert_eq!(d.MaxLOD, if mip == 0 { min_lod } else { max_lod }, "{at}");
                            assert_eq!(d.MipLODBias, 0.5, "{at}");
                        }
                    }
                }
            }
        }
        for anisotropy in 1..=16 {
            let d = Fields { mag: 3, min: 3, anisotropy, ..plain() }.host();
            assert_eq!((d.MaxAnisotropy, d.Filter.0), (anisotropy, 0x55));
            assert_eq!(Fields { anisotropy, ..plain() }.host().MaxAnisotropy, 1);
        }
    }

    #[test]
    fn invalid_fields_become_ones_the_host_takes() {
        let d = Fields { address: [0, 6, u32::MAX], ..plain() }.host();
        assert_eq!([d.AddressU, d.AddressV, d.AddressW], [D3D12_TEXTURE_ADDRESS_MODE_CLAMP; 3]);
        for compare in [9, 10, 99, u32::MAX] {
            let d = Fields { compare, ..plain() }.host();
            assert_eq!(d.ComparisonFunc, D3D12_COMPARISON_FUNC_NEVER, "{compare}");
            assert_eq!(d.Filter.0 >> 7, 0, "{compare}: no comparison sampler");
        }
        let max = D3D12_FLOAT32_MAX;
        for (mip, min_lod, max_lod, want) in [
            (2, f32::NAN, 8.0, (0.0, 8.0)),
            (2, f32::INFINITY, 8.0, (max, max)),
            (2, 4.0, 1.0, (4.0, 4.0)),
            (2, f32::NAN, f32::INFINITY, (0.0, max)),
            (2, 2.5, f32::NAN, (2.5, 2.5)),
            (2, f32::NEG_INFINITY, f32::NEG_INFINITY, (-max, -max)),
            (1, 3.0, f32::NAN, (3.0, 3.0)),
            (0, f32::NAN, 8.0, (0.0, 0.0)),
            (0, f32::INFINITY, 8.0, (max, max)),
        ] {
            let d = Fields { mip, min_lod, max_lod, ..plain() }.host();
            assert_eq!((d.MinLOD, d.MaxLOD), want, "mip {mip}, levels {min_lod} to {max_lod}");
        }
        let d = Fields { border: [f32::NAN, f32::NEG_INFINITY, f32::INFINITY, 2.5], ..plain() }.host();
        assert_eq!(d.BorderColor, [0.0, 0.0, 1.0, 1.0]);
        let d = Fields { border: [-0.25, 0.0, 0.5, 1.0], ..plain() }.host();
        assert_eq!(d.BorderColor, [0.0, 0.0, 0.5, 1.0]);
        for (anisotropy, want) in [(0, 1), (17, 16), (u32::MAX, 16)] {
            assert_eq!(Fields { mag: 3, min: 3, anisotropy, ..plain() }.host().MaxAnisotropy, want, "{anisotropy}");
        }
    }
}
