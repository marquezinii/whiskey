//! The launcher's drawing: a 32-bit picture of the window's client area that the page is painted
//! into and then copied to the screen, so nothing flickers. Shapes are drawn here, pixel by pixel,
//! with smoothed edges (rounded panels, outlines, soft shadows, gradients, the brand's marks);
//! text is drawn by Windows (GDI, ClearType) into the same picture.
//!
//! Places are given at 96 dots an inch, `[left, top, right, bottom]`, and scaled to the screen's
//! pixels here ([`Canvas::scale`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, DrawTextW, GdiFlush, GetTextExtentPoint32W, HALFTONE, HBITMAP, HDC, HFONT, HGDIOBJ, IntersectClipRect, RestoreDC,
    SRCCOPY, SaveDC, SelectObject, SetBkMode, SetBrushOrgEx, SetStretchBltMode, SetTextColor, StretchDIBits,
};

/// A colour: red, green, blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// As GDI takes it (`0x00BBGGRR`).
    pub const fn colorref(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }

    /// As the picture's pixels hold it (`0x00RRGGBB`).
    pub const fn pixel(self) -> u32 {
        (self.0 as u32) << 16 | (self.1 as u32) << 8 | self.2 as u32
    }

    /// This colour moved toward `to` by `k` (0 to 1).
    pub fn mix(self, to: Rgb, k: f32) -> Rgb {
        let k = k.clamp(0.0, 1.0);
        let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * k).round() as u8;
        Rgb(channel(self.0, to.0), channel(self.1, to.1), channel(self.2, to.2))
    }
}

/// What a shape is filled with: one colour, or two blended from its top to its bottom.
#[derive(Clone, Copy, Debug)]
pub enum Paint {
    Solid(Rgb),
    Down(Rgb, Rgb),
}

impl From<Rgb> for Paint {
    fn from(colour: Rgb) -> Paint {
        Paint::Solid(colour)
    }
}

impl Paint {
    /// The colour at `t` of the way down the shape (0 to 1).
    fn at(self, t: f32) -> Rgb {
        match self {
            Paint::Solid(c) => c,
            Paint::Down(top, bottom) => top.mix(bottom, t),
        }
    }
}

/// A picture of one channel (how much of the colour each pixel takes), `w` x `h`, rows top to
/// bottom: the brand's marks (`crate::brand`).
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub data: &'static [u8],
}

pub const DT_LEFT: u32 = 0x0;
pub const DT_CENTER: u32 = 0x1;
pub const DT_RIGHT: u32 = 0x2;
pub const DT_VCENTER: u32 = 0x4;
pub const DT_WORDBREAK: u32 = 0x10;
pub const DT_SINGLELINE: u32 = 0x20;
pub const DT_CALCRECT: u32 = 0x400;
pub const DT_NOPREFIX: u32 = 0x800;
pub const DT_PATH_ELLIPSIS: u32 = 0x4000;
pub const DT_END_ELLIPSIS: u32 = 0x8000;

/// The fonts text is drawn with, all of them Windows' own so nothing is carried: the interface's
/// (Segoe UI), the display face for titles, values and PLAY (Bahnschrift, semi-condensed and
/// semi-bold, cut like the letters stencilled on a cask), and Windows' symbols (Segoe MDL2
/// Assets) for the icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Text,
    Display,
    Icons,
}

thread_local! {
    /// The fonts made so far, by face, height in pixels and weight: kept for the program's life.
    static FONTS: RefCell<HashMap<(Face, i32, i32), usize>> = RefCell::new(HashMap::new());
    /// The marks scaled so far, by their data's address and the size drawn at.
    static MASKS: RefCell<HashMap<(usize, usize, usize), Rc<Vec<u8>>>> = RefCell::new(HashMap::new());
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Whether Windows has Segoe UI Variable (Windows 11 does; Windows 10 has Segoe UI alone).
fn variable_face() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *THERE.get_or_init(|| {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        std::path::Path::new(&root).join("Fonts").join("SegUIVar.ttf").is_file()
    })
}

/// Whether Windows has Bahnschrift (Windows 10 has had it since 1709).
fn display_face() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *THERE.get_or_init(|| {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        std::path::Path::new(&root).join("Fonts").join("bahnschrift.ttf").is_file()
    })
}

fn font(face: Face, px: i32, weight: i32) -> HFONT {
    // Bahnschrift's cut is chosen by its name, so its weight is the face's own; without it the
    // interface's face stands in, bold.
    let (face, weight) = match face {
        Face::Display if display_face() => (Face::Display, 400),
        Face::Display => (Face::Text, 700),
        other => (other, weight),
    };
    FONTS.with(|fonts| {
        *fonts.borrow_mut().entry((face, px, weight)).or_insert_with(|| {
            let name = wide(match face {
                Face::Display => "Bahnschrift SemiBold SemiConden",
                // Windows 11's own face, cut for text and for display sizes, where it is there.
                Face::Text if variable_face() && px >= 26 => "Segoe UI Variable Display",
                Face::Text if variable_face() => "Segoe UI Variable Text",
                Face::Text => "Segoe UI",
                Face::Icons => "Segoe MDL2 Assets",
            });
            // SAFETY: a NUL-terminated face name that outlives the call. Default character set,
            // ClearType quality.
            unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, name.as_ptr()) as usize }
        }) as HFONT
    })
}

/// A picture `w` x `h` pixels with a device context of its own, for GDI's text.
pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Option<Surface> {
        let (w, h) = (w.max(1), h.max(1));
        // SAFETY: a memory context and a top-down 32-bit section of our own, both deleted when
        // the surface is dropped; the section's bits are `w * h` pixels for as long as it lives.
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                },
                ..std::mem::zeroed()
            };
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, 1);
            Some(Surface { dc, bitmap, old, bits: bits.cast(), w, h })
        }
    }

    /// The picture to draw into, at `scale` screen pixels to a unit.
    pub fn canvas(&mut self, scale: f32) -> Canvas<'_> {
        // SAFETY: the section's bits, `w * h` pixels, ours alone while the canvas borrows us.
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) };
        Canvas { dc: self.dc, px, w: self.w, h: self.h, scale, clip: [0, 0, self.w, self.h], gdi_drew: false }
    }

    /// Copies the picture to `to` (the window's context).
    pub fn show(&self, to: HDC) {
        // SAFETY: two live contexts; the copy is within both.
        unsafe {
            GdiFlush();
            BitBlt(to, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        }
    }

    /// The picture as a `.bmp` file's bytes (24 bits a pixel, rows bottom to top).
    pub fn bmp(&self) -> Vec<u8> {
        // SAFETY: as in `canvas`, read only.
        let px = unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize)
        };
        let (w, h) = (self.w as usize, self.h as usize);
        let row = (w * 3).div_ceil(4) * 4;
        let mut out = Vec::with_capacity(54 + row * h);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&((54 + row * h) as u32).to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(h as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&[0; 24]);
        for y in (0..h).rev() {
            for x in 0..w {
                let p = px[y * w + x];
                out.extend_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8]);
            }
            out.resize(out.len() + row - w * 3, 0);
        }
        out
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: ours, made in `new`; the section is no longer selected once the old one is back.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// A surface being drawn into.
pub struct Canvas<'a> {
    dc: HDC,
    px: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    /// Screen pixels to a unit (the screen's dots an inch over 96).
    pub scale: f32,
    /// Nothing is drawn outside it: left, top, right, bottom, in pixels.
    clip: [i32; 4],
    /// Whether GDI drew since the pixels were last touched here (its drawing is flushed first).
    gdi_drew: bool,
}

/// How far `(px, py)` is outside a rounded rectangle (negative inside): the rectangle's middle
/// `(cx, cy)`, half its width and height, and its corners' radius.
fn distance(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let (qx, qy) = ((px - cx).abs() - hw + r, (py - cy).abs() - hh + r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

impl Canvas<'_> {
    /// A length in units, in pixels.
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    fn rect(&self, at: [i32; 4]) -> [i32; 4] {
        at.map(|v| self.px(v))
    }

    /// Draws only inside `at` from now on, until [`Canvas::unclip`].
    pub fn clip(&mut self, at: [i32; 4]) {
        let r = self.rect(at);
        self.clip = [r[0].max(0), r[1].max(0), r[2].min(self.w), r[3].min(self.h)];
    }

    pub fn unclip(&mut self) {
        self.clip = [0, 0, self.w, self.h];
    }

    fn touch(&mut self) {
        if self.gdi_drew {
            // SAFETY: a plain call; GDI's pending drawing reaches the pixels before ours.
            unsafe { GdiFlush() };
            self.gdi_drew = false;
        }
    }

    /// Lays `colour` over the pixels of row `y` from `x0` to `x1`, at `alpha` of 255.
    fn span(&mut self, y: i32, x0: i32, x1: i32, colour: Rgb, alpha: u32) {
        if y < self.clip[1] || y >= self.clip[3] || alpha == 0 {
            return;
        }
        let (x0, x1) = (x0.max(self.clip[0]), x1.min(self.clip[2]));
        if x0 >= x1 {
            return;
        }
        let row = &mut self.px[(y * self.w + x0) as usize..(y * self.w + x1) as usize];
        if alpha >= 255 {
            row.fill(colour.pixel());
            return;
        }
        let (r, g, b) = (u32::from(colour.0) * alpha, u32::from(colour.1) * alpha, u32::from(colour.2) * alpha);
        let keep = 255 - alpha;
        for p in row {
            let (dr, dg, db) = (*p >> 16 & 0xFF, *p >> 8 & 0xFF, *p & 0xFF);
            *p = ((r + dr * keep + 127) / 255) << 16 | ((g + dg * keep + 127) / 255) << 8 | ((b + db * keep + 127) / 255);
        }
    }

    /// Lays `colour` over one pixel at `cover` (0 to 1) of `alpha`.
    fn dot(&mut self, x: i32, y: i32, colour: Rgb, alpha: u32, cover: f32) {
        let a = (alpha as f32 * cover.clamp(0.0, 1.0)).round() as u32;
        self.span(y, x, x + 1, colour, a);
    }

    /// A rectangle with its corners rounded by `round`, filled with `paint` at `alpha` of 255.
    pub fn fill(&mut self, at: [i32; 4], round: i32, paint: impl Into<Paint>, alpha: u8) {
        self.touch();
        let paint = paint.into();
        let [x0, y0, x1, y1] = self.rect(at);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let r = (round as f32 * self.scale).min((x1 - x0) as f32 / 2.0).min((y1 - y0) as f32 / 2.0);
        let alpha = u32::from(alpha);
        let corner = r.ceil() as i32;
        for y in y0.max(self.clip[1])..y1.min(self.clip[3]) {
            let colour = paint.at((y - y0) as f32 / (y1 - y0 - 1).max(1) as f32);
            let cy = y as f32 + 0.5;
            let dy = (y0 as f32 + r - cy).max(cy - (y1 as f32 - r));
            if r <= 0.0 || dy <= 0.0 {
                self.span(y, x0, x1, colour, alpha);
                continue;
            }
            for i in 0..corner {
                let dx = r - (i as f32 + 0.5);
                let cover = if dx <= 0.0 { 1.0 } else { r - (dx * dx + dy * dy).sqrt() + 0.5 };
                self.dot(x0 + i, y, colour, alpha, cover);
                self.dot(x1 - 1 - i, y, colour, alpha, cover);
            }
            self.span(y, x0 + corner, x1 - corner, colour, alpha);
        }
    }

    /// The outline of a rounded rectangle, `width` thick inside its edge.
    pub fn outline(&mut self, at: [i32; 4], round: i32, width: f32, colour: Rgb, alpha: u8) {
        self.touch();
        let [x0, y0, x1, y1] = self.rect(at);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let width = (width * self.scale).max(1.0);
        let (hw, hh) = ((x1 - x0) as f32 / 2.0, (y1 - y0) as f32 / 2.0);
        let (cx, cy) = (x0 as f32 + hw, y0 as f32 + hh);
        let r = (round as f32 * self.scale).min(hw).min(hh);
        let band = (r + width).ceil() as i32 + 1;
        let alpha = u32::from(alpha);
        for y in y0.max(self.clip[1])..y1.min(self.clip[3]) {
            let whole = y < y0 + band || y >= y1 - band;
            let ring = |canvas: &mut Self, x: i32| {
                let d = distance(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, r);
                // Inside the edge and not deeper than the width.
                let cover = (0.5 - d).clamp(0.0, 1.0) - (0.5 - d - width).clamp(0.0, 1.0);
                canvas.dot(x, y, colour, alpha, cover);
            };
            if whole {
                for x in x0..x1 {
                    ring(self, x);
                }
            } else {
                for x in (x0..(x0 + band).min(x1)).chain((x1 - band).max(x0 + band)..x1) {
                    ring(self, x);
                }
            }
        }
    }

    /// A soft shadow (or, in a bright colour, a glow) around a rounded rectangle: `alpha` at its
    /// edge, gone `blur` away, the whole moved down by `drop`.
    pub fn shadow(&mut self, at: [i32; 4], round: i32, blur: i32, drop: i32, colour: Rgb, alpha: u8) {
        self.touch();
        let [x0, y0, x1, y1] = self.rect([at[0], at[1] + drop, at[2], at[3] + drop]);
        let blur = (blur as f32 * self.scale).max(1.0);
        let (hw, hh) = ((x1 - x0) as f32 / 2.0, (y1 - y0) as f32 / 2.0);
        let (cx, cy) = (x0 as f32 + hw, y0 as f32 + hh);
        let r = (round as f32 * self.scale).min(hw).min(hh);
        let reach = blur.ceil() as i32;
        let alpha = u32::from(alpha);
        for y in (y0 - reach).max(self.clip[1])..(y1 + reach).min(self.clip[3]) {
            for x in (x0 - reach).max(self.clip[0])..(x1 + reach).min(self.clip[2]) {
                let d = distance(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, r);
                if d >= blur {
                    continue;
                }
                let t = 1.0 - (d / blur).max(0.0);
                self.dot(x, y, colour, alpha, t * t);
            }
        }
    }

    /// Black over the rectangle `at`, from `from` of 255 at one side to `to` at the other: top to
    /// bottom (`down`) or left to right.
    pub fn fade(&mut self, at: [i32; 4], colour: Rgb, from: u8, to: u8, down: bool) {
        self.touch();
        let [x0, y0, x1, y1] = self.rect(at);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let blend = |i: i32, n: i32| {
            let t = i as f32 / (n - 1).max(1) as f32;
            (f32::from(from) + (f32::from(to) - f32::from(from)) * t).round() as u32
        };
        if down {
            for y in y0..y1 {
                self.span(y, x0, x1, colour, blend(y - y0, y1 - y0));
            }
        } else {
            for x in x0.max(self.clip[0])..x1.min(self.clip[2]) {
                let alpha = blend(x - x0, x1 - x0);
                for y in y0.max(self.clip[1])..y1.min(self.clip[3]) {
                    self.span(y, x, x + 1, colour, alpha);
                }
            }
        }
    }

    /// A light whose middle is at `(cx, cy)`, `alpha` there and gone `radius` away.
    pub fn light(&mut self, cx: i32, cy: i32, radius: i32, colour: Rgb, alpha: u8) {
        self.touch();
        let (cx, cy, radius) = (self.px(cx) as f32, self.px(cy) as f32, self.px(radius).max(1) as f32);
        let reach = radius.ceil() as i32;
        let alpha = u32::from(alpha);
        for y in (cy as i32 - reach).max(self.clip[1])..(cy as i32 + reach).min(self.clip[3]) {
            for x in (cx as i32 - reach).max(self.clip[0])..(cx as i32 + reach).min(self.clip[2]) {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / radius;
                if d < 1.0 {
                    let t = 1.0 - d;
                    self.dot(x, y, colour, alpha, t * t);
                }
            }
        }
    }

    /// Fine grain over the picture (within the clip), so its wide gradients show no bands: each
    /// pixel a little lighter or darker, the same at every paint.
    pub fn grain(&mut self, strength: i32) {
        self.touch();
        let w = self.w as usize;
        let [x0, y0, x1, y1] = self.clip.map(|v| v as usize);
        for (i, p) in self.px.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            if x < x0 || x >= x1 || y < y0 || y >= y1 {
                continue;
            }
            // A hash of the pixel's place.
            let mut n = ((i % w) as u32).wrapping_mul(0x9E37_79B1) ^ ((i / w) as u32).wrapping_mul(0x85EB_CA6B);
            n ^= n >> 15;
            n = n.wrapping_mul(0x2C1B_3C6D);
            n ^= n >> 12;
            let by = (n % (2 * strength as u32 + 1)) as i32 - strength;
            let channel = |shift: u32| (((*p >> shift & 0xFF) as i32 + by).clamp(0, 255) as u32) << shift;
            *p = channel(16) | channel(8) | channel(0);
        }
    }

    /// The mark `mask` in `colour`, `height` units tall with its left top corner at `(x, y)`: the
    /// width it took, in units.
    pub fn mark(&mut self, mask: &Mask, x: i32, y: i32, height: i32, colour: Rgb, alpha: u8) -> i32 {
        self.touch();
        let dh = self.px(height).max(1) as usize;
        let dw = (mask.w * dh).div_ceil(mask.h).max(1);
        let scaled = MASKS.with(|masks| {
            masks.borrow_mut().entry((mask.data.as_ptr() as usize, dw, dh)).or_insert_with(|| Rc::new(resample(mask, dw, dh))).clone()
        });
        let (left, top) = (self.px(x), self.px(y));
        let alpha = u32::from(alpha);
        for row in 0..dh {
            for col in 0..dw {
                let cover = scaled[row * dw + col];
                if cover != 0 {
                    self.span(top + row as i32, left + col as i32, left + col as i32 + 1, colour, alpha * u32::from(cover) / 255);
                }
            }
        }
        (dw as f32 / self.scale).round() as i32
    }

    /// The width in units a mark `height` units tall takes.
    pub fn mark_width(mask: &Mask, height: i32) -> i32 {
        (mask.w as i32 * height + mask.h as i32 - 1) / mask.h as i32
    }

    /// Lays `from`, a picture as large as this one, over the rectangle `at` at `alpha` of 255: how
    /// a page comes in, the background showing through it less and less.
    pub fn veil(&mut self, from: &[u32], at: [i32; 4], alpha: u8) {
        self.touch();
        if from.len() != self.px.len() || alpha == 0 {
            return;
        }
        let r = self.rect(at);
        let (x0, x1) = (r[0].max(self.clip[0]), r[2].min(self.clip[2]));
        let alpha = u32::from(alpha);
        let keep = 255 - alpha;
        for y in r[1].max(self.clip[1])..r[3].min(self.clip[3]) {
            let row = (y * self.w) as usize;
            for x in x0..x1 {
                let (p, q) = (self.px[row + x as usize], from[row + x as usize]);
                let channel = |shift: u32| ((q >> shift & 0xFF) * alpha + (p >> shift & 0xFF) * keep + 127) / 255 << shift;
                self.px[row + x as usize] = channel(16) | channel(8) | channel(0);
            }
        }
    }

    /// Copies `from`, a picture as large as this one, over it.
    pub fn copy(&mut self, from: &[u32]) {
        self.touch();
        if from.len() == self.px.len() {
            self.px.copy_from_slice(from);
        }
    }

    /// The pixels as they are.
    pub fn pixels(&mut self) -> &[u32] {
        self.touch();
        self.px
    }

    /// A picture of `width` x `height` pixels (blue, green, red, alpha) over the whole canvas, the
    /// part `(x, y, w, h)` of it, scaled by Windows.
    pub fn stretch(&mut self, bgra: &[u8], width: u32, height: u32, part: (u32, u32, u32, u32)) {
        self.touch();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                // SAFETY: a plain structure, its other fields zero.
                ..unsafe { std::mem::zeroed() }
            },
            // SAFETY: as above.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `bgra` holds `width * height` pixels, as the header says; the context is ours.
        unsafe {
            SetStretchBltMode(self.dc, HALFTONE);
            SetBrushOrgEx(self.dc, 0, 0, std::ptr::null_mut());
            StretchDIBits(
                self.dc,
                0,
                0,
                self.w,
                self.h,
                part.0 as i32,
                part.1 as i32,
                part.2 as i32,
                part.3 as i32,
                bgra.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        self.gdi_drew = true;
    }

    /// Text in the box `at`, `size` units tall, on one line unless `format` breaks words.
    #[allow(clippy::too_many_arguments)]
    pub fn write(&mut self, face: Face, what: &str, at: [i32; 4], size: i32, weight: i32, colour: Rgb, format: u32) {
        if what.is_empty() {
            return;
        }
        let r = self.rect(at);
        let mut r = RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] };
        let text = wide(what);
        let lines = if format & DT_WORDBREAK != 0 { 0 } else { DT_SINGLELINE | DT_VCENTER };
        // SAFETY: our context; the font is kept for the program's life; the clip is put back.
        unsafe {
            let saved = SaveDC(self.dc);
            IntersectClipRect(self.dc, self.clip[0], self.clip[1], self.clip[2], self.clip[3]);
            let old = SelectObject(self.dc, font(face, self.px(size), weight));
            SetTextColor(self.dc, colour.colorref());
            DrawTextW(self.dc, text.as_ptr(), -1, &mut r, format | lines | DT_NOPREFIX);
            SelectObject(self.dc, old);
            RestoreDC(self.dc, saved);
        }
        self.gdi_drew = true;
    }

    /// A line of text ([`Canvas::write`] in the interface's font).
    pub fn text(&mut self, what: &str, at: [i32; 4], size: i32, weight: i32, colour: Rgb, format: u32) {
        self.write(Face::Text, what, at, size, weight, colour, format);
    }

    /// A line in the display face: a title, a value read at a glance, PLAY.
    pub fn display(&mut self, what: &str, at: [i32; 4], size: i32, colour: Rgb, format: u32) {
        self.write(Face::Display, what, at, size, 400, colour, format);
    }

    /// One of Windows' symbols, in the middle of `at`.
    pub fn icon(&mut self, symbol: char, at: [i32; 4], size: i32, colour: Rgb) {
        let mut buffer = [0u8; 4];
        self.write(Face::Icons, symbol.encode_utf8(&mut buffer), at, size, 400, colour, DT_CENTER);
    }

    /// The width in units of `what` on one line.
    pub fn text_width(&self, what: &str, size: i32, weight: i32) -> i32 {
        self.width_in(Face::Text, what, size, weight)
    }

    /// The width in units of `what` on one line in the display face.
    pub fn display_width(&self, what: &str, size: i32) -> i32 {
        self.width_in(Face::Display, what, size, 400)
    }

    fn width_in(&self, face: Face, what: &str, size: i32, weight: i32) -> i32 {
        let text: Vec<u16> = what.encode_utf16().collect();
        let mut extent = SIZE { cx: 0, cy: 0 };
        // SAFETY: our context; the string's length is given.
        unsafe {
            let old = SelectObject(self.dc, font(face, self.px(size), weight));
            GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut extent);
            SelectObject(self.dc, old);
        }
        (extent.cx as f32 / self.scale).ceil() as i32
    }

    /// The height in units `what` takes in a column `width` units wide, its words broken.
    pub fn text_height(&self, what: &str, width: i32, size: i32, weight: i32) -> i32 {
        let text = wide(what);
        let mut r = RECT { left: 0, top: 0, right: self.px(width), bottom: 0 };
        // SAFETY: our context; nothing is drawn (`DT_CALCRECT`).
        unsafe {
            let old = SelectObject(self.dc, font(Face::Text, self.px(size), weight));
            DrawTextW(self.dc, text.as_ptr(), -1, &mut r, DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
        (r.bottom as f32 / self.scale).ceil() as i32
    }
}

/// `mask` at `dw` x `dh`: each pixel the mean of the part of the mask it covers (smaller), or
/// blended from the four nearest (larger).
fn resample(mask: &Mask, dw: usize, dh: usize) -> Vec<u8> {
    let mut out = vec![0u8; dw * dh];
    let at = |x: usize, y: usize| u32::from(mask.data[y.min(mask.h - 1) * mask.w + x.min(mask.w - 1)]);
    for y in 0..dh {
        for x in 0..dw {
            out[y * dw + x] = if dw < mask.w {
                let (x0, y0) = (x * mask.w / dw, y * mask.h / dh);
                let (x1, y1) = (((x + 1) * mask.w / dw).max(x0 + 1), ((y + 1) * mask.h / dh).max(y0 + 1));
                let mut sum = 0;
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        sum += at(sx, sy);
                    }
                }
                (sum / ((x1 - x0) * (y1 - y0)) as u32) as u8
            } else {
                let fx = ((x as f32 + 0.5) * mask.w as f32 / dw as f32 - 0.5).max(0.0);
                let fy = ((y as f32 + 0.5) * mask.h as f32 / dh as f32 - 0.5).max(0.0);
                let (x0, y0, tx, ty) = (fx as usize, fy as usize, fx.fract(), fy.fract());
                let top = at(x0, y0) as f32 * (1.0 - tx) + at(x0 + 1, y0) as f32 * tx;
                let bottom = at(x0, y0 + 1) as f32 * (1.0 - tx) + at(x0 + 1, y0 + 1) as f32 * tx;
                (top * (1.0 - ty) + bottom * ty).round() as u8
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_blended_by_channel() {
        assert_eq!(Rgb(0, 0, 0).mix(Rgb(255, 255, 255), 0.0), Rgb(0, 0, 0));
        assert_eq!(Rgb(0, 0, 0).mix(Rgb(255, 255, 255), 1.0), Rgb(255, 255, 255));
        assert_eq!(Rgb(255, 0, 0).mix(Rgb(0, 0, 255), 0.5), Rgb(128, 0, 128));
        assert_eq!(Rgb(1, 2, 3).colorref(), 0x03_02_01);
        assert_eq!(Rgb(1, 2, 3).pixel(), 0x01_02_03);
    }

    #[test]
    fn a_rounded_rectangle_is_full_inside_and_empty_at_its_corners() {
        let mut surface = Surface::new(40, 40).unwrap();
        let mut c = surface.canvas(1.0);
        c.fill([0, 0, 40, 40], 0, Rgb(0, 0, 0), 255);
        c.fill([4, 4, 36, 36], 10, Rgb(255, 255, 255), 255);
        let at = |c: &mut Canvas, x: usize, y: usize| c.pixels()[y * 40 + x] & 0xFF;
        assert_eq!(at(&mut c, 20, 20), 255, "the middle");
        assert_eq!(at(&mut c, 20, 4), 255, "the top edge's middle");
        assert_eq!(at(&mut c, 4, 4), 0, "the corner itself is outside the round");
        assert_eq!(at(&mut c, 2, 20), 0, "outside");
        let edge = at(&mut c, 6, 6);
        assert!(edge < 255, "a corner pixel is smoothed or empty: {edge}");
        // Nothing is drawn outside the clip.
        c.clip([0, 0, 20, 40]);
        c.fill([0, 0, 40, 40], 0, Rgb(9, 9, 9), 255);
        assert_eq!((at(&mut c, 10, 10), at(&mut c, 30, 30)), (9, 255));
    }

    #[test]
    fn a_veil_lays_the_background_over_its_part_only() {
        let mut surface = Surface::new(4, 1).unwrap();
        let mut c = surface.canvas(1.0);
        c.fill([0, 0, 4, 1], 0, Rgb(0, 0, 0), 255);
        let white = vec![0x00FF_FFFF; 4];
        c.veil(&white, [2, 0, 4, 1], 255);
        assert_eq!(c.pixels(), [0, 0, 0x00FF_FFFF, 0x00FF_FFFF]);
        c.veil(&white, [0, 0, 1, 1], 128);
        assert_eq!(c.pixels()[0] & 0xFF, 128, "half of the background over the page");
        c.veil(&white[..2], [0, 0, 4, 1], 255);
        assert_eq!(c.pixels()[1], 0, "a background of another size is not laid");
    }

    #[test]
    fn a_mark_is_scaled_to_its_height() {
        static DATA: [u8; 16] = [255; 16];
        let mask = Mask { w: 4, h: 4, data: &DATA };
        assert_eq!(resample(&mask, 2, 2), [255; 4]);
        assert_eq!(resample(&mask, 8, 8), [255; 64]);
        assert_eq!(Canvas::mark_width(&mask, 10), 10);
        let wide = Mask { w: 4, h: 2, data: &DATA[..8] };
        assert_eq!(Canvas::mark_width(&wide, 10), 20);
    }
}
