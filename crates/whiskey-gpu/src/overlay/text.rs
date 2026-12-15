//! The overlay's text in Windows' own font: Segoe UI (its Variable cut where Windows has it),
//! smoothed by GDI into a picture of the panel's size and laid over the panel's pixels in each
//! span's colour. Drawn once per change of a panel, on the processor, like the rest of it; where
//! GDI cannot be used the panel falls back to the hand-drawn font (`super::font`).

use std::sync::OnceLock;

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCWSTR, w};

/// A line of text: where it starts (or, with `right`, where it ends), its baseline, the font's
/// size (its em, in pixels), its weight and colour.
pub(super) struct Run<'a> {
    pub left: i32,
    pub right: Option<i32>,
    pub baseline: i32,
    pub em: i32,
    pub strong: bool,
    pub text: &'a str,
    pub colour: [u8; 3],
}

/// The face to ask for: Windows 11's Segoe UI Variable, else Segoe UI, which every Windows since
/// Vista has.
fn face(dc: HDC) -> PCWSTR {
    static VARIABLE: OnceLock<bool> = OnceLock::new();
    let variable = *VARIABLE.get_or_init(|| {
        // SAFETY: a font made, selected into the caller's DC for its name, and put back.
        unsafe {
            let font = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI Variable Text"));
            if font.is_invalid() {
                return false;
            }
            let old = SelectObject(dc, font.into());
            let mut name = [0u16; 64];
            let n = GetTextFaceW(dc, Some(&mut name)).max(0) as usize;
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            String::from_utf16_lossy(&name[..n.min(name.len())]).starts_with("Segoe UI Variable")
        }
    });
    if variable { w!("Segoe UI Variable Text") } else { w!("Segoe UI") }
}

/// Draws `runs` over `pixels` (`width` x `height`, rows top to bottom), none past `clip_right`.
/// False, with nothing drawn, if GDI could not be used.
pub(super) fn draw(pixels: &mut [[u8; 3]], width: u32, height: u32, clip_right: i32, runs: &[Run]) -> bool {
    let (w_px, h_px) = (width as i32, height as i32);
    // SAFETY: a memory DC and a DIB section of the picture's size, made, drawn into, read and
    // released here; the DIB's bits are read only after GdiFlush, as the DIB's own pixels.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return false;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w_px,
                // Negative: rows top to bottom, as the panel's.
                biHeight: -h_px,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return false;
        };
        let old = SelectObject(dc, bitmap.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        SetTextAlign(dc, TA_BASELINE);
        // A new DIB section is zeroed: black, no text.
        let cover = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (width * height) as usize);
        let face = face(dc);
        let mut fonts: Vec<((i32, bool), HFONT)> = Vec::new();
        for run in runs {
            let key = (run.em, run.strong);
            let font = match fonts.iter().find(|(k, _)| *k == key) {
                Some((_, f)) => *f,
                None => {
                    let weight = if run.strong { 600 } else { 400 };
                    let f = CreateFontW(-run.em, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, face);
                    if f.is_invalid() {
                        continue;
                    }
                    fonts.push((key, f));
                    f
                }
            };
            SelectObject(dc, font.into());
            let text: Vec<u16> = run.text.encode_utf16().collect();
            let mut size = SIZE::default();
            let mut metrics = TEXTMETRICW::default();
            if !GetTextExtentPoint32W(dc, &text, &mut size).as_bool() || !GetTextMetricsW(dc, &mut metrics).as_bool() {
                continue;
            }
            let x = run.right.map_or(run.left, |right| right - size.cx);
            let clip = RECT {
                left: x.max(0),
                top: (run.baseline - metrics.tmAscent).max(0),
                right: clip_right.min(w_px),
                bottom: (run.baseline + metrics.tmDescent).min(h_px),
            };
            if clip.left >= clip.right || clip.top >= clip.bottom {
                continue;
            }
            let _ = ExtTextOutW(dc, x, run.baseline, ETO_CLIPPED, Some(&clip), PCWSTR(text.as_ptr()), text.len() as u32, None);
            let _ = GdiFlush();
            // The run's coverage, in its colour, then cleared for the next run.
            for y in clip.top..clip.bottom {
                for x in clip.left..clip.right {
                    let at = (y * w_px + x) as usize;
                    let c = cover[at];
                    let a = c[0].max(c[1]).max(c[2]);
                    if a == 0 {
                        continue;
                    }
                    let k = f32::from(a) / 255.0;
                    let under = pixels[at];
                    pixels[at] = std::array::from_fn(|n| (f32::from(under[n]) + (f32::from(run.colour[n]) - f32::from(under[n])) * k).round() as u8);
                    cover[at] = [0; 4];
                }
            }
        }
        SelectObject(dc, old);
        for (_, f) in fonts {
            let _ = DeleteObject(f.into());
        }
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        true
    }
}
