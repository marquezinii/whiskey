//! `WHISKEY_MIP_BIAS`: an opt-in texture LOD bias added to the samplers the
//! title makes (`CreateSampler` and `CreateSamplerX`), so that textures keep
//! their detail while an upscaler renders below the output size (the title
//! picks its mip levels for the render size, which is a level or so too
//! coarse for the picture shown). Unset, empty, `0` or `off`: the title's own
//! bias, the description untouched.
//!
//! - `auto`: NVIDIA's advice for DLSS (Programming Guide 3.5, `DlssMipLevelBias
//!   = NativeBias + log2(render width / display width) - 1.0`): the title's
//!   bias plus `log2(ratio) - 1`, only while DLSS or FSR answers the title's
//!   upscaler (else nothing). At 720 to 1080, 1440, 2160: -1.585, -2.0, -2.585.
//! - `auto-soft`: `log2(ratio)` only (the guide's bound when `auto` flickers):
//!   -0.585, -1.0, -1.585.
//! - a number (`-1.5`, `0.5`): that offset, with or without an upscaler.
//!
//! The two automatic offsets are held to [`AUTO_LEAST`] ..= 0: never coarser
//! than the title asked, and no more than three levels finer whatever ratio
//! is told (VODKA holds them to the host's range alone; the two agree for
//! every ratio from a quarter to one). The offset is added to the bias the
//! title gave and the sum held to the host's range. Kept as the title made
//! them: comparison samplers, minimum and maximum reduction samplers,
//! samplers whose LOD range is flat (`MinLOD >= MaxLOD`, which is also what
//! `crate::sampler` makes of a console sampler without a mip filter), and
//! point samplers (point minification and magnification, not anisotropic).
//! A console sampler that carries the title's own upscaler bias (its
//! secondary bias, which `crate::sampler` reads) gets no automatic offset:
//! the title's is the same formula's, and both sampled about a level and a
//! half finer than the console; a named offset is still added.
//!
//! Known limits:
//!
//! - static samplers (those of shader code, in root signatures:
//!   `crate::pipeline`) are not touched, since they name the pipelines'
//!   blobs on disk (`crate::pipeline::sampler_order`); nor is their
//!   secondary bias read (`crate::sampler`'s module comment);
//! - `auto` and `auto-soft` take the ratio as it stands when the sampler is
//!   made ([`set_scale`], told by `crate::dlss` once the title's frame reset
//!   is hooked, at each frame reset, where the title sizes its targets, and
//!   at every upscaler dispatch); a sampler made before the ratio is known
//!   gets no offset;
//! - a sampler is not made again when the ratio or the upscaler changes: it
//!   keeps the offset of the moment it was made until the title makes it
//!   again.
//!
//! Ported from VODKA (skuza-oss/vodka, commit ad61e45), GPL-3.0-or-later:
//! `crates/larp-gpu/src/mip_bias.rs`, without its statistics.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// The environment variable's name.
pub(crate) const SWITCH: &str = "WHISKEY_MIP_BIAS";

/// The most a named offset can be (the host range's size).
const MAX_OFFSET: f32 = 16.0;
/// The least an automatic offset can be.
const AUTO_LEAST: f32 = -3.0;

/// The scene's width over the output's while DLSS or FSR answers, as an
/// `f32`'s bits (`0`: neither answers, or not known yet). [`set_scale`].
static RENDER_RATIO: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Off,
    Auto,
    AutoSoft,
    Offset(f32),
}

/// The mode a value names; `None` for one that names none.
pub(crate) fn parse(value: &str) -> Option<Mode> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("off") {
        return Some(Mode::Off);
    }
    if value.eq_ignore_ascii_case("auto") {
        return Some(Mode::Auto);
    }
    if value.eq_ignore_ascii_case("auto-soft") {
        return Some(Mode::AutoSoft);
    }
    match value.parse::<f32>() {
        Ok(0.0) => Some(Mode::Off),
        Ok(v) if v.is_finite() => Some(Mode::Offset(v.clamp(-MAX_OFFSET, MAX_OFFSET))),
        _ => None,
    }
}

/// The mode `WHISKEY_MIP_BIAS` names, read once; said when it is on.
pub(crate) fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let Ok(value) = std::env::var(SWITCH) else { return Mode::Off };
        let Some(mode) = parse(&value) else {
            tracing::warn!(
                value,
                "WHISKEY_MIP_BIAS: not off, auto, auto-soft or a number; taken as unset"
            );
            return Mode::Off;
        };
        if mode != Mode::Off {
            tracing::info!(
                "WHISKEY_MIP_BIAS: {}, added to the LOD bias of the samplers the title makes \
                 (not those of shader code; not comparison, min/max or point samplers)",
                describe(mode)
            );
        }
        mode
    })
}

fn describe(mode: Mode) -> String {
    match mode {
        Mode::Off => "off, the title's own bias".into(),
        Mode::Auto => "auto, log2(render/output) - 1 while DLSS or FSR answers, else 0".into(),
        Mode::AutoSoft => "auto-soft, log2(render/output) while DLSS or FSR answers, else 0".into(),
        Mode::Offset(v) => format!("offset {v:+.3}"),
    }
}

/// Tells the scene's width over the output's for `auto` and `auto-soft`:
/// `Some(render width / output width)` while DLSS or FSR answers the title's
/// upscaler, `None` while the title's own does. The offset it gives is said
/// when it changes.
pub(crate) fn set_scale(ratio: Option<f32>) {
    let bits = ratio.filter(|r| r.is_finite() && *r > 0.0).map_or(0, f32::to_bits);
    if RENDER_RATIO.swap(bits, Relaxed) == bits {
        return;
    }
    let mode = mode();
    if !matches!(mode, Mode::Auto | Mode::AutoSoft) {
        return;
    }
    // Said where the offset moves by more than a hundredth of a level: the
    // ratio asked for, the one the title's grid gives and the one a dispatch
    // names differ by less.
    static SAID: AtomicU32 = AtomicU32::new(0);
    let now = offset(mode, render_ratio());
    if (f32::from_bits(SAID.swap(now.to_bits(), Relaxed)) - now).abs() > 0.01 {
        tracing::info!(
            offset = format_args!("{now:+.3}"),
            ratio = render_ratio().map_or("none, the title's own upscaler".to_owned(), |r| format!("{r:.3}")),
            "WHISKEY_MIP_BIAS: the offset of the samplers made from here on"
        );
    }
}

fn render_ratio() -> Option<f32> {
    let bits = RENDER_RATIO.load(Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

/// The offset to add for `mode`, given the scene's width over the output's
/// (`None`: no upscaler of the layer's). Always finite.
pub(crate) fn offset(mode: Mode, ratio: Option<f32>) -> f32 {
    let log = |ratio: Option<f32>| ratio.filter(|r| r.is_finite() && *r > 0.0).map(f32::log2);
    let auto = |v: f32| if v.is_finite() { v.clamp(AUTO_LEAST, 0.0) } else { 0.0 };
    match mode {
        Mode::Off => 0.0,
        Mode::Auto => log(ratio).map_or(0.0, |l| auto(l - 1.0)),
        Mode::AutoSoft => log(ratio).map_or(0.0, auto),
        Mode::Offset(v) if v.is_finite() => v.clamp(-MAX_OFFSET, MAX_OFFSET),
        Mode::Offset(_) => 0.0,
    }
}

/// What became of one sampler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Changed,
    /// The offset was 0 or the sum, held to the range, is the same bias.
    Same,
    Comparison,
    Reduction,
    FlatLod,
    Point,
}

/// `desc` with `offset` added to its bias, or as it was when it is one of the
/// kinds kept. The kind is read from the filter alone: the host compares
/// only where the filter says so, whatever function the description names
/// beside it (VODKA also keeps every sampler that names a function).
fn apply(mut desc: D3D12_SAMPLER_DESC, offset: f32) -> (D3D12_SAMPLER_DESC, Verdict) {
    let filter = desc.Filter.0;
    let reduction = (filter >> 7) & 3;
    let verdict = if reduction == 1 {
        Verdict::Comparison
    } else if reduction != 0 {
        Verdict::Reduction
    } else if desc.MinLOD >= desc.MaxLOD {
        Verdict::FlatLod
    } else if filter & 0x40 == 0 && filter & 0x14 == 0 {
        Verdict::Point
    } else if offset == 0.0 {
        Verdict::Same
    } else {
        let bias = if desc.MipLODBias.is_nan() { 0.0 } else { desc.MipLODBias };
        let new = (bias + offset).clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX);
        if new == desc.MipLODBias {
            Verdict::Same
        } else {
            desc.MipLODBias = new;
            Verdict::Changed
        }
    };
    (desc, verdict)
}

/// The sampler the title made, with the switch's offset on its bias. Off (the
/// default): `desc` as it came, at the cost of one `OnceLock` read.
/// `upscaler_bias`: the title's description carries its upscaler's own bias
/// already (`crate::sampler::upscaler_bias`), and `auto` or `auto-soft`
/// leave it as it is ([`adjusted`]).
pub(crate) fn adjust(desc: D3D12_SAMPLER_DESC, upscaler_bias: bool) -> D3D12_SAMPLER_DESC {
    let mode = mode();
    if mode == Mode::Off {
        return desc;
    }
    if upscaler_bias && matches!(mode, Mode::Auto | Mode::AutoSoft) {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::info!("WHISKEY_MIP_BIAS: samplers that carry the title's own upscaler bias keep it, the layer's not added");
        });
    }
    adjusted(desc, mode, render_ratio(), upscaler_bias)
}

/// `desc` with `mode`'s offset for the scene's width over the output's
/// (`ratio`) on its bias. A sampler that carries the title's upscaler bias
/// (`upscaler_bias`) gets no automatic offset: the title's is the same
/// formula's, and the two together sampled every texture about a level and
/// a half finer than the console, which shimmered under the upscaler
/// (seen in a sibling layer's releases). A named offset is the player's own, and added.
fn adjusted(desc: D3D12_SAMPLER_DESC, mode: Mode, ratio: Option<f32>, upscaler_bias: bool) -> D3D12_SAMPLER_DESC {
    if upscaler_bias && matches!(mode, Mode::Auto | Mode::AutoSoft) {
        return desc;
    }
    apply(desc, offset(mode, ratio)).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desc(words: impl FnOnce(&mut [u32; 27])) -> D3D12_SAMPLER_DESC {
        let mut w = [0u32; 27];
        w[1] = 1; // bilinear
        w[2] = 1;
        w[3] = 2; // linear mips
        w[10] = 1000.0f32.to_bits();
        words(&mut w);
        crate::sampler::console(&w)
    }

    #[test]
    fn mip_bias_switch_parses() {
        for off in ["", "  ", "off", "OFF", "0", "0.0", "-0"] {
            assert_eq!(parse(off), Some(Mode::Off), "{off:?}");
        }
        for bad in ["nonsense", "NaN", "inf", "-inf", "auto soft", "1x"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        assert_eq!(parse(" auto "), Some(Mode::Auto));
        assert_eq!(parse("AUTO-SOFT"), Some(Mode::AutoSoft));
        assert_eq!(parse("-1.5"), Some(Mode::Offset(-1.5)));
        assert_eq!(parse("0.5"), Some(Mode::Offset(0.5)));
        assert_eq!(parse("-99"), Some(Mode::Offset(-MAX_OFFSET)));
    }

    #[test]
    fn mip_bias_offsets_follow_the_guide() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        let r = |render: f32, display: f32| Some(render / display);
        assert!(close(offset(Mode::Auto, r(720.0, 1080.0)), -1.585));
        assert!(close(offset(Mode::Auto, r(720.0, 1440.0)), -2.0));
        assert!(close(offset(Mode::Auto, r(720.0, 2160.0)), -2.585));
        assert!(close(offset(Mode::AutoSoft, r(720.0, 1080.0)), -0.585));
        assert!(close(offset(Mode::AutoSoft, r(720.0, 1440.0)), -1.0));
        assert!(close(offset(Mode::AutoSoft, r(720.0, 2160.0)), -1.585));
        // At the output's own size (DLAA): the guide's -1, and nothing.
        assert_eq!(offset(Mode::Auto, Some(1.0)), -1.0);
        assert_eq!(offset(Mode::AutoSoft, Some(1.0)), 0.0);
        // Without upscaler, or an unusable ratio: nothing.
        for ratio in [None, Some(0.0), Some(-1.0), Some(f32::NAN), Some(f32::INFINITY)] {
            assert_eq!(offset(Mode::Auto, ratio), 0.0, "{ratio:?}");
            assert_eq!(offset(Mode::AutoSoft, ratio), 0.0, "{ratio:?}");
        }
        assert_eq!(offset(Mode::Offset(0.5), None), 0.5);
        assert_eq!(offset(Mode::Offset(f32::NAN), None), 0.0);
        assert_eq!(offset(Mode::Off, r(720.0, 1080.0)), 0.0);
    }

    #[test]
    fn mip_bias_automatic_offsets_stay_between_three_levels_finer_and_none() {
        // A tiny scene: three levels and no more.
        assert_eq!(offset(Mode::Auto, Some(0.01)), AUTO_LEAST);
        assert_eq!(offset(Mode::AutoSoft, Some(0.01)), AUTO_LEAST);
        // A scene larger than the output: never coarser than the title asked.
        assert_eq!(offset(Mode::Auto, Some(4.0)), 0.0);
        assert_eq!(offset(Mode::AutoSoft, Some(2.0)), 0.0);
        // A named offset is the user's own, either way.
        assert_eq!(offset(Mode::Offset(-5.0), Some(0.5)), -5.0);
        assert_eq!(offset(Mode::Offset(1.5), None), 1.5);
    }

    #[test]
    fn mip_bias_offset_adds_to_the_titles_bias_and_clamps() {
        let own = desc(|w| w[11] = (-0.5f32).to_bits());
        let (d, v) = apply(own, -1.5);
        assert_eq!((d.MipLODBias, v), (-2.0, Verdict::Changed));
        // Everything else is as it was.
        let mut back = d;
        back.MipLODBias = own.MipLODBias;
        assert_eq!(format!("{back:?}"), format!("{own:?}"));
        let (d, _) = apply(own, -100.0);
        assert_eq!(d.MipLODBias, D3D12_MIP_LOD_BIAS_MIN);
        let (d, _) = apply(own, 100.0);
        assert_eq!(d.MipLODBias, D3D12_MIP_LOD_BIAS_MAX);
        let (d, v) = apply(own, 0.0);
        assert_eq!((d.MipLODBias, v), (-0.5, Verdict::Same));
        // A bias already at the end the offset pushes towards stays.
        let at_min = desc(|w| w[11] = (-16.0f32).to_bits());
        assert_eq!(apply(at_min, -1.0).1, Verdict::Same);
    }

    #[test]
    fn mip_bias_kinds_kept_keep_the_titles_bias() {
        let bias = 0.25f32.to_bits();
        let kept = |d: D3D12_SAMPLER_DESC, why: Verdict| {
            let (out, v) = apply(d, -2.0);
            assert_eq!(v, why);
            assert_eq!(out.MipLODBias, 0.25);
        };
        kept(desc(|w| (w[11], w[16]) = (bias, 4)), Verdict::Comparison);
        kept(desc(|w| (w[11], w[5]) = (bias, 1)), Verdict::Reduction);
        kept(desc(|w| (w[11], w[5]) = (bias, 2)), Verdict::Reduction);
        kept(desc(|w| (w[11], w[3]) = (bias, 0)), Verdict::FlatLod);
        kept(
            desc(|w| (w[11], w[9], w[10]) = (bias, 3.0f32.to_bits(), 3.0f32.to_bits())),
            Verdict::FlatLod,
        );
        kept(desc(|w| (w[11], w[1], w[2]) = (bias, 0, 0)), Verdict::Point);
        // Point magnification alone, a point mip filter (it still picks a
        // level), or anisotropic, are biased.
        assert_eq!(apply(desc(|w| (w[11], w[3]) = (bias, 1)), -2.0).1, Verdict::Changed);
        assert_eq!(apply(desc(|w| (w[11], w[1], w[2]) = (bias, 0, 1)), -2.0).1, Verdict::Changed);
        assert_eq!(
            apply(desc(|w| (w[11], w[1], w[2], w[13]) = (bias, 3, 3, 8)), -2.0).1,
            Verdict::Changed
        );
        // A plain sampler that names a function the host never uses is biased:
        // the filter says what it is.
        let mut plain = desc(|w| w[11] = bias);
        plain.ComparisonFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        assert_eq!(apply(plain, -2.0).1, Verdict::Changed);
    }

    /// Off (the default) hands the description back as it came.
    #[test]
    fn mip_bias_unset_leaves_the_description_alone() {
        if mode() != Mode::Off {
            return; // the environment sets it
        }
        for d in [
            desc(|w| w[11] = (-0.75f32).to_bits()),
            desc(|w| w[16] = 4),
            desc(|w| w[3] = 0),
        ] {
            assert_eq!(format!("{:?}", adjust(d, false)), format!("{d:?}"));
        }
    }

    #[test]
    fn mip_bias_auto_adds_nothing_to_a_sampler_with_the_titles_upscaler_bias() {
        let half = Some(0.5);
        let own = desc(|w| (w[11], w[12]) = (0.0f32.to_bits(), (-2.0f32).to_bits()));
        let none = desc(|w| w[11] = 0.0f32.to_bits());
        for mode in [Mode::Auto, Mode::AutoSoft] {
            assert_eq!(format!("{:?}", adjusted(own, mode, half, true)), format!("{own:?}"));
            // One without it still gets the automatic offset.
            assert!(adjusted(none, mode, half, false).MipLODBias < 0.0);
        }
        // A named offset is the player's own: added either way.
        assert_eq!(adjusted(own, Mode::Offset(-0.5), half, true).MipLODBias, own.MipLODBias - 0.5);
    }

    #[test]
    fn mip_bias_set_scale_keeps_only_a_usable_ratio() {
        set_scale(Some(0.6667));
        assert_eq!(render_ratio(), Some(0.6667));
        set_scale(Some(0.0));
        assert_eq!(render_ratio(), None);
        set_scale(Some(-0.5));
        assert_eq!(render_ratio(), None);
        set_scale(Some(f32::NAN));
        assert_eq!(render_ratio(), None);
        set_scale(Some(0.5));
        assert_eq!(render_ratio(), Some(0.5));
        set_scale(None);
        assert_eq!(render_ratio(), None);
    }
}
