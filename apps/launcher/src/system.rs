//! What the launcher learns of this PC and sets up in it: the graphics card and the memory (which
//! pick the preset), the game's own settings a preset starts with, and NVIDIA's driver setting the
//! layer needs (the layer's `nvprofile` command, as the package's `configure.ps1` ran it).

use crate::options::{Options, RayTracing};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// No console window for the layer's commands (`CREATE_NO_WINDOW`).
const NO_WINDOW: u32 = 0x0800_0000;

/// This PC as the preset sees it.
#[derive(Clone, Debug, Default)]
pub struct Pc {
    /// The graphics card with the most memory of its own.
    pub card: String,
    pub vram_mb: u64,
    pub ram_mb: u64,
    pub nvidia: bool,
    /// Whether the card is AMD's: its shaders are then made as for NVIDIA's
    /// (`crate::play::env`, `amd_compatibility`).
    pub amd: bool,
    /// The graphics driver's version as its maker writes it (NVIDIA's `566.36`), else as
    /// Windows does (`32.0.15.6636`); empty if not read.
    pub driver: String,
}

/// The PCI vendor ids of NVIDIA's and AMD's cards.
const NVIDIA: u32 = 0x10DE;
const AMD: u32 = 0x1002;

pub fn pc() -> Pc {
    let (card, vram_mb, vendor, version) = card().unwrap_or_default();
    Pc { card, vram_mb, ram_mb: ram_mb(), nvidia: vendor == NVIDIA, amd: vendor == AMD, driver: driver_version(vendor, version) }
}

/// A driver's version from Windows' four numbers (`a.b.c.d`, 16 bits each in `packed`):
/// NVIDIA's own is the last five digits of the last two (`32.0.15.6636` is `566.36`).
pub fn driver_version(vendor: u32, packed: i64) -> String {
    if packed == 0 {
        return String::new();
    }
    let part = |shift: u32| (packed >> shift) & 0xFFFF;
    if vendor == NVIDIA {
        let digits = format!("{}{:04}", part(16) % 10, part(0));
        return format!("{}.{}", &digits[..3], &digits[3..]);
    }
    format!("{}.{}.{}.{}", part(48), part(32), part(16), part(0))
}

/// The hardware adapter with the most memory of its own: its name, that memory in MB, its
/// maker's PCI vendor id and its driver's version (Windows' four numbers in one).
fn card() -> Option<(String, u64, u32, i64)> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1};
    use windows::core::Interface;
    // SAFETY: a factory of our own, released when dropped.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<(String, u64, u32, i64)> = None;
    for i in 0u32.. {
        // SAFETY: an index past the last adapter is an error, which ends the loop.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        // SAFETY: a live adapter.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let mb = desc.DedicatedVideoMemory as u64 >> 20;
        if best.as_ref().is_none_or(|b| mb > b.1) {
            let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_owned();
            // SAFETY: a live adapter; the question is the one every driver answers with its version.
            let version = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }.unwrap_or(0);
            best = Some((name, mb, desc.VendorId, version));
        }
    }
    best
}

fn ram_mb() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a plain structure whose size is set before the call.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return 0;
        }
        m.ullTotalPhys >> 20
    }
}

/// The quality a start is set up for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Under 8 GB of video memory or 16 GB of RAM: BALANCED at a smaller picture, the upscaler
    /// at its fastest and the cheaper arithmetic in the shaders.
    Light,
    /// 8 GB of video memory (or a card not read) with 16 GB of RAM or more: the game sees a Series
    /// S, at 1920x1080 and 30 frames a second, with [`BALANCED_SETTINGS`].
    Balanced,
    /// More than 8 GB of video memory with 16 GB of RAM: the game sees a Series S at its own
    /// output, 1920x1080, and draws it as that console does ([`SERIES_S_SETTINGS`]). The RAM keeps
    /// it a Series S: a Series X gives the game 13.5 GB of memory where a Series S gives it 7.6,
    /// the same Balanced gives it on a PC of 16 GB. The textures, shadows and mirrors Balanced
    /// lowers for an 8 GB card are expected to fit a larger one at the console's own: the game's
    /// memory is the console's whatever they are set to, and a Series S holds them in 8 GB with
    /// its program. Not measured in the game.
    SeriesS,
    /// More of both: the game sees a Series X, with its own size and settings.
    Quality,
}

pub const PRESETS: [Preset; 4] = [Preset::Light, Preset::Balanced, Preset::SeriesS, Preset::Quality];

/// The game's settings BALANCED starts with, in the layer's settings file for the title: what held
/// 30 frames a second with no texture faults on an RTX 4060 8 GB with 15 GB of RAM (2026-12-05,
/// Series S, 1920x1080).
const BALANCED_SETTINGS: &str = "\
; Written by the launcher for a PC with 8 GB of video memory or 16 GB of RAM. The menu in the
; game (F10) changes any of it and adds the other options here.
[picture]
frame_rate = 30

[untested]
directional_shadow_quality = low
mirror_quality = low
texture_quality = low
";

/// The game's settings QUALITY starts with: the render size the game itself uses on both consoles,
/// two thirds of the output's each way, which DLSS and FSR call Quality. The layer's own default is
/// half (Performance), which renders some 56% of the console's pixels and picks texture levels for
/// that smaller size; a PC with room to spare gets the console's picture.
const QUALITY_SETTINGS: &str = "\
; Written by the launcher for a PC with more than 8 GB of video memory and 16 GB of RAM. The menu
; in the game (F10) changes any of it and adds the other options here.
[picture]
frame_rate = 60
upscaler_mode = quality
";

/// The game's settings SERIES S starts with: the console's render size, two thirds of the output's
/// each way (as for QUALITY), and the console's own textures, shadows and mirrors.
const SERIES_S_SETTINGS: &str = "\
; Written by the launcher for a PC with more than 8 GB of video memory and 16 GB of RAM. The menu
; in the game (F10) changes any of it and adds the other options here.
[picture]
frame_rate = 30
upscaler_mode = quality
";

/// The game's settings a preset holds, as section, key and value: `default` is the game's own.
/// The frame rate is the one [`Preset::apply`] sets, which the game's settings hold (the menu in
/// the game, F10, changes it there).
const BALANCED_KEYS: [(&str, &str, &str); 5] = [
    ("picture", "frame_rate", "30"),
    ("untested", "directional_shadow_quality", "low"),
    ("untested", "mirror_quality", "low"),
    ("untested", "texture_quality", "low"),
    ("picture", "upscaler_mode", "default"),
];
const LIGHT_KEYS: [(&str, &str, &str); 5] = [
    ("picture", "frame_rate", "30"),
    ("untested", "directional_shadow_quality", "low"),
    ("untested", "mirror_quality", "low"),
    ("untested", "texture_quality", "low"),
    ("picture", "upscaler_mode", "performance"),
];
const SERIES_S_KEYS: [(&str, &str, &str); 5] = [
    ("picture", "frame_rate", "30"),
    ("untested", "directional_shadow_quality", "default"),
    ("untested", "mirror_quality", "default"),
    ("untested", "texture_quality", "default"),
    ("picture", "upscaler_mode", "quality"),
];
const QUALITY_KEYS: [(&str, &str, &str); 5] = [
    ("picture", "frame_rate", "60"),
    ("untested", "directional_shadow_quality", "default"),
    ("untested", "mirror_quality", "default"),
    ("untested", "texture_quality", "default"),
    ("picture", "upscaler_mode", "quality"),
];

/// The game's ray-tracing settings, keys of the layer's table (`crate::game_settings`), which the
/// Graphics page's "Game's minimum" sets at their least (`crate::options::RayTracing`). The idea,
/// and these five fields, are victory-bogdy's (V2.3: `scripts/ENV_AMD.ps1`, `RT_PRESET_FIELDS` in
/// `crates/bogdy-hle/src/settings.rs`, tag v2.4.0, d38b4ba; GPL-3.0-or-later), where ray tracing
/// "off" became the title's lowest ray-tracing settings with the card still tracing; no code of
/// theirs is here.
pub const RAY_TRACING_FIELDS: [&str; 5] =
    ["bvh_quality", "rt_directional_shadows", "rt_local_shadows", "rt_lod_light_shadows", "rt_dynamic_shadows"];

/// The value of the game's setting `key` that the settings file's `value` gives, as the layer
/// reads it there (a choice's text in any case, or its number), written as the file writes it:
/// `default`, or the choice's text. `None` for a value the layer does not take.
pub fn title_choice(key: &str, value: &str) -> Option<&'static str> {
    let s = crate::game_settings::SETTINGS.iter().find(|s| s.key == key)?;
    let value = value.trim();
    if value.eq_ignore_ascii_case("default") {
        return Some("default");
    }
    let by_text = s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(value));
    by_text
        .or_else(|| {
            let n = value.parse::<f64>().ok()?;
            s.choices.iter().find(|c| (c.value - n).abs() < 1e-4)
        })
        .map(|c| c.text)
}

/// The least value of the game's setting `key`, as its settings file writes it: its first choice
/// in the layer's table, the number 0 (low, or off for a switch).
pub fn least(key: &str) -> Option<&'static str> {
    crate::game_settings::SETTINGS.iter().find(|s| s.key == key)?.choices.first().map(|c| c.text)
}

/// The section of the game's settings file `key` is in, as the menu in the game (F10) writes it:
/// a key written under another section would be a second line beside the menu's.
fn section_of(key: &str) -> &'static str {
    match crate::game_settings::SETTINGS.iter().find(|s| s.key == key).map(|s| s.page) {
        Some(crate::game_settings::Page::Untested) => "untested",
        _ => "picture",
    }
}

/// The value `title` (key and value, as [`title_value`] reads them) holds for `key`; `default`
/// where it holds none.
fn held<'a>(title: &'a [(&str, String)], key: &str) -> &'a str {
    title.iter().rev().find(|(k, _)| *k == key).map_or("default", |(_, v)| v.as_str())
}

/// Whether the game's five ray-tracing settings, as `title` holds them, are all at their least:
/// the game's minimum, whoever set them so.
pub fn ray_tracing_at_least(title: &[(&str, String)]) -> bool {
    RAY_TRACING_FIELDS.iter().all(|k| least(k).is_some() && title_choice(k, held(title, k)) == least(k))
}

/// The game's settings the Ray tracing row writes as it goes from `before` to `after`, as section,
/// key and value, and what the launcher keeps after it to put back (`Options::ray_tracing_kept`),
/// where `title` holds the game's settings as they are and `kept` what is kept now:
///
/// - Into the game's minimum: the five at their least, and kept what they were (what was kept
///   already, where they are at their least and something is: a minimum an earlier launcher left).
/// - Out of it, or with something still kept: what was kept put back, the game's own for a key
///   kept with none, so that on is as the player had it and off is the off of before. Only where
///   the five are still at their least: one the menu in the game (F10) changed since is the last
///   change, and is not written over. Nothing is kept after.
/// - Between on and off otherwise: nothing. The card's own ray tracing is the launcher's switch
///   (`WHISKEY_RAY_TRACING`), not the game's settings.
pub fn ray_tracing_change(
    before: RayTracing,
    after: RayTracing,
    title: &[(&str, String)],
    kept: &[(&'static str, &'static str)],
) -> (Vec<(&'static str, &'static str, &'static str)>, Vec<(&'static str, &'static str)>) {
    let at_least = ray_tracing_at_least(title);
    if after == RayTracing::GameMinimum {
        if before == RayTracing::GameMinimum {
            return (Vec::new(), kept.to_vec());
        }
        let keep = if at_least && !kept.is_empty() {
            kept.to_vec()
        } else {
            // A value the layer does not take is the game's own there: kept as `default`.
            RAY_TRACING_FIELDS.iter().map(|k| (*k, title_choice(k, held(title, k)).unwrap_or("default"))).collect()
        };
        let writes = RAY_TRACING_FIELDS.iter().filter_map(|k| Some((section_of(k), *k, least(k)?))).collect();
        return (writes, keep);
    }
    if (before != RayTracing::GameMinimum && kept.is_empty()) || !at_least {
        return (Vec::new(), Vec::new());
    }
    let back = |k: &str| kept.iter().rev().find(|(key, _)| *key == k).map_or("default", |(_, v)| *v);
    (RAY_TRACING_FIELDS.iter().map(|k| (section_of(k), *k, back(k))).collect(), Vec::new())
}

impl Preset {
    /// QUALITY with more than 8 GB of video memory and more than 16 GB of RAM: a card sold as 8 GB
    /// shows about 8,000 MB of its own, a PC sold with 16 GB about 15,500 MB. LIGHT under either.
    /// SERIES S with more than 8 GB of video memory and 16 GB of RAM.
    pub fn for_pc(vram_mb: u64, ram_mb: u64) -> Preset {
        if vram_mb > 9 * 1024 && ram_mb > 20 * 1024 {
            Preset::Quality
        } else if (vram_mb > 0 && vram_mb < 7 * 1024) || (ram_mb > 0 && ram_mb < 15 * 1024) {
            Preset::Light
        } else if vram_mb > 9 * 1024 {
            Preset::SeriesS
        } else {
            Preset::Balanced
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Preset::Light => crate::lang::tr("Light", "Leve"),
            Preset::Balanced => crate::lang::tr("Balanced", "Equilibrado"),
            Preset::SeriesS => crate::lang::tr("Like the Series S", "Como o Series S"),
            Preset::Quality => crate::lang::tr("Quality", "Qualidade"),
        }
    }

    /// The preset's console, frame rate, output size and shader arithmetic, in `o`.
    pub fn apply(self, o: &mut Options) {
        match self {
            Preset::Light => {
                o.series_s = true;
                o.frame_rate = 30;
                o.resolution = Some("1664x936".to_owned());
                o.fast_math = 1;
            }
            Preset::Balanced => {
                o.series_s = true;
                o.frame_rate = 30;
                o.resolution = Some("1920x1080".to_owned());
                o.fast_math = 0;
            }
            // The size is set, as Balanced's: left to the game, it would keep a 4K a Series X run
            // saved. The two are told apart by the game's settings ([`Preset::of`]).
            Preset::SeriesS => {
                o.series_s = true;
                o.frame_rate = 30;
                o.resolution = Some("1920x1080".to_owned());
                o.fast_math = 0;
            }
            Preset::Quality => {
                o.series_s = false;
                o.frame_rate = 60;
                o.resolution = None;
                o.fast_math = 0;
            }
        }
    }

    /// The preset as the launcher sets it by itself, at a first start: as [`Preset::apply`], but
    /// with fast math off. Light's fast math can turn a pixel black where the console's would not,
    /// detail traded for speed, which only the player chooses (by choosing Light, or the row).
    pub fn suggest(self, o: &mut Options) {
        self.apply(o);
        o.fast_math = 0;
    }

    /// The preset `o` is set as, if it is one's as it stands: as chosen, or as a first start set
    /// it ([`Preset::suggest`]). Balanced and Series S set the same options and differ in the
    /// game's settings: of those that fit, the one whose game's settings `title` (key and value,
    /// as [`title_value`] reads them) holds most of, the first where none or both.
    pub fn of(o: &Options, title: &[(&str, String)]) -> Option<Preset> {
        let fits = |p: &Preset| {
            let mut chosen = o.clone();
            p.apply(&mut chosen);
            let mut suggested = o.clone();
            p.suggest(&mut suggested);
            chosen == *o || suggested == *o
        };
        let held = |p: Preset| {
            p.title_keys().iter().filter(|(_, key, value)| title.iter().any(|(k, now)| k == key && now == value)).count()
        };
        PRESETS.into_iter().filter(fits).fold(None, |best, p| match best {
            Some(b) if held(b) >= held(p) => Some(b),
            _ => Some(p),
        })
    }

    /// The keys of the game's settings the presets set, but the frame rate (the options hold it).
    pub fn title_keys_read() -> impl Iterator<Item = &'static str> {
        QUALITY_KEYS.iter().map(|(_, key, _)| *key).filter(|key| *key != "frame_rate")
    }

    /// The layer's settings file for the title to start with, where it has none.
    pub fn title_settings(self) -> Option<&'static str> {
        match self {
            Preset::Light | Preset::Balanced => Some(BALANCED_SETTINGS),
            Preset::SeriesS => Some(SERIES_S_SETTINGS),
            Preset::Quality => Some(QUALITY_SETTINGS),
        }
    }

    /// The game's settings the preset holds, to write over the file's own when the preset is
    /// chosen by hand.
    pub fn title_keys(self) -> &'static [(&'static str, &'static str, &'static str)] {
        match self {
            Preset::Light => &LIGHT_KEYS,
            Preset::Balanced => &BALANCED_KEYS,
            Preset::SeriesS => &SERIES_S_KEYS,
            Preset::Quality => &QUALITY_KEYS,
        }
    }
}

/// The title's id, from the manifest beside its program (`MicrosoftGame.config`, `<TitleId>`,
/// hexadecimal), as the layer names its data folder.
pub fn title_id(game_dir: &Path) -> Option<u32> {
    manifest_title_id(&std::fs::read_to_string(game_dir.join("MicrosoftGame.config")).ok()?)
}

fn manifest_title_id(manifest: &str) -> Option<u32> {
    let start = manifest.find("<TitleId>")? + "<TitleId>".len();
    let end = start + manifest[start..].find("</TitleId>")?;
    u32::from_str_radix(manifest[start..end].trim(), 16).ok()
}

/// Writes the layer's settings file for the title of `game_dir` (`settings.ini` in its folder of
/// `data`) with `seed`, if it has none: a file the player or the menu in the game (F10) made is
/// kept. Whether it wrote one.
pub fn seed_title_settings(data: &Path, game_dir: &Path, seed: &str) -> Result<bool, String> {
    let Some(id) = title_id(game_dir) else { return Ok(false) };
    let title = data.join(format!("{id:08X}"));
    let file = title.join("settings.ini");
    if file.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(&title).map_err(|e| format!("{} could not be made: {e}", title.display()))?;
    std::fs::write(&file, seed).map_err(|e| format!("{} could not be written: {e}", file.display()))?;
    Ok(true)
}

/// The layer's settings file for the title of `game_dir`: `settings.ini` in its folder of `data`.
fn title_settings_file(data: &Path, game_dir: &Path) -> Option<std::path::PathBuf> {
    Some(title_file(data, title_id(game_dir)?))
}

/// The layer's settings file for the title `id`.
pub fn title_file(data: &Path, id: u32) -> std::path::PathBuf {
    data.join(format!("{id:08X}")).join("settings.ini")
}

/// The value of `key` in the settings file of the title `id`; `default` where it holds none.
pub fn title_value(data: &Path, id: u32, key: &str) -> String {
    std::fs::read_to_string(title_file(data, id))
        .ok()
        .and_then(|text| setting_in(&text, key))
        .filter(|v| !v.is_empty())
        .map_or_else(|| "default".to_owned(), |v| v.to_ascii_lowercase())
}

/// Sets `key` to `value` in `[section]` of the settings file of the title `id`, the rest kept.
pub fn set_title_value(data: &Path, id: u32, section: &str, key: &str, value: &str) -> Result<(), String> {
    let file = title_file(data, id);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let new = with_setting(&text, section, key, value);
    if new == text {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    }
    std::fs::write(&file, new).map_err(|e| format!("{} could not be written: {e}", file.display()))
}

/// The value of `key` in the title's settings file, if it holds one.
pub fn title_setting(data: &Path, game_dir: &Path, key: &str) -> Option<String> {
    setting_in(&std::fs::read_to_string(title_settings_file(data, game_dir)?).ok()?, key)
}

/// Sets `key` to `value` in the section `[section]` of the title's settings file, as the menu in
/// the game (F10) would: the rest of the file is kept, and the menu changes it again while the
/// game runs.
pub fn set_title_setting(data: &Path, game_dir: &Path, section: &str, key: &str, value: &str) -> Result<(), String> {
    let file = title_settings_file(data, game_dir).ok_or("the game's title id could not be read")?;
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let new = with_setting(&text, section, key, value);
    if new == text {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    }
    std::fs::write(&file, new).map_err(|e| format!("{} could not be written: {e}", file.display()))
}

/// What an `options.ini` of an earlier version carries into the game's settings file `text`, as
/// keys of `[picture]` and their values, so a player's game stays as it was:
///
/// - Frame generation on at the start (`frame_generation = on`), which wrote 2x at every start:
///   2x once, where the file has it off or at the layer's default (off). A 3x or 4x the menu in
///   the game (F10) chose is kept.
/// - The frame-rate cap, which the launcher passed at every start (`WHISKEY_FRAME_RATE`, which
///   fixed it in F10): the game's step of `o`'s, where the file holds none, so the cap stays the
///   one the player had and F10 can change it from there.
pub fn carried_over(o: &Options, text: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if setting_in(text, "frame_rate").is_none_or(|v| v.is_empty() || v.eq_ignore_ascii_case("default")) {
        out.push(("frame_rate", crate::options::game_frame_rate(o.frame_rate).to_string()));
    }
    let is_off = |v: Option<String>| v.is_none_or(|v| matches!(v.to_ascii_lowercase().as_str(), "" | "off" | "default" | "0"));
    if o.frame_generation && is_off(setting_in(text, "frame_generation")) {
        out.push(("frame_generation", "2x".to_owned()));
    }
    out
}

/// Writes in the title's settings file what `o` carries over from an earlier version
/// ([`carried_over`]), and leaves `o` with nothing more to carry. Whether `o` changed (to be
/// saved).
pub fn carry_over(o: &mut Options, data: &Path) -> Result<bool, String> {
    let game_dir = Path::new(&o.game_dir).to_path_buf();
    let text = title_settings_file(data, &game_dir).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    for (key, value) in carried_over(o, &text) {
        set_title_setting(data, &game_dir, "picture", key, &value)?;
    }
    let changed = o.frame_generation;
    o.frame_generation = false;
    Ok(changed)
}

/// The value of `key` in a settings file's `text` (the last line with it; any section).
fn setting_in(text: &str, key: &str) -> Option<String> {
    text.lines()
        .rev()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.split([';', '#']).next().unwrap_or("").trim().to_owned())
        .next()
}

/// `text` with `key = value` in `[section]`: the key's line there replaced, else added after the
/// section's last setting, the section added at the end if the text has none. Its line ends are
/// the text's own.
fn with_setting(text: &str, section: &str, key: &str, value: &str) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = format!("{key} = {value}");
    let header = format!("[{section}]");
    match lines.iter().position(|l| l.trim().eq_ignore_ascii_case(&header)) {
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(header);
            lines.push(line);
        }
        Some(start) => {
            let after = lines[start + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |i| start + 1 + i);
            match (start + 1..after).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
                Some(i) => lines[i] = line,
                None => {
                    let last = (start + 1..after).rev().find(|&i| !lines[i].trim().is_empty()).unwrap_or(start);
                    lines.insert(last + 1, line);
                }
            }
        }
    }
    let mut out = lines.join(end);
    out.push_str(end);
    out
}

/// NVIDIA's shader heap setting in the driver's profile for the layer's program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Set,
    /// Not there, and only an administrator can write it.
    NeedsAdmin,
    Failed,
    NotNvidia,
}

impl Driver {
    /// The layer's `nvprofile` exit code: 0 set, 1 failed, 2 needs administrator rights, 3 not an
    /// NVIDIA driver.
    fn from_exit(code: Option<i32>) -> Driver {
        match code {
            Some(0) => Driver::Set,
            Some(2) => Driver::NeedsAdmin,
            Some(3) => Driver::NotNvidia,
            _ => Driver::Failed,
        }
    }
}

/// Writes the setting where the user's rights allow and says where it stands (`nvprofile`).
pub fn driver_setting(layer: &Path) -> Driver {
    let status = Command::new(layer)
        .arg("nvprofile")
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Driver::from_exit(status.ok().and_then(|s| s.code()))
}

/// Runs `nvprofile` as administrator (Windows asks the user), then says where it stands.
pub fn set_driver_setting_as_admin(layer: &Path) -> Result<Driver, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let (verb, file, args) = (wide("runas"), wide(&layer.to_string_lossy()), wide("nvprofile"));
    // SAFETY: NUL-terminated strings that outlive the call; the process handle is closed once.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = 0;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(format!("not written: {}", std::io::Error::last_os_error()));
        }
        if !info.hProcess.is_null() {
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 1u32;
            GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
        }
    }
    Ok(driver_setting(layer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_written_in_its_section_and_the_rest_kept() {
        let file = "; the launcher's\r\n[untested]\r\nmirror_quality = low\r\n\r\n[picture]\r\nframe_generation = default\r\n";
        let on = with_setting(file, "picture", "frame_generation", "2x");
        assert_eq!(on, "; the launcher's\r\n[untested]\r\nmirror_quality = low\r\n\r\n[picture]\r\nframe_generation = 2x\r\n");
        assert_eq!(setting_in(&on, "frame_generation").as_deref(), Some("2x"));
        // A key the section lacks goes after its last setting; a section the file lacks at its end.
        let added = with_setting("[picture]\nupscaler = dlss\n\n[untested]\na = 1\n", "picture", "frame_generation", "2x");
        assert_eq!(added, "[picture]\nupscaler = dlss\nframe_generation = 2x\n\n[untested]\na = 1\n");
        let made = with_setting("[untested]\na = 1\n", "picture", "frame_generation", "2x");
        assert_eq!(made, "[untested]\na = 1\n\n[picture]\nframe_generation = 2x\n");
        assert_eq!(with_setting("", "picture", "frame_generation", "2x"), "[picture]\nframe_generation = 2x\n");
        assert_eq!(setting_in("[picture]\nframe_generation = 2x ; on\n", "frame_generation").as_deref(), Some("2x"));
        assert_eq!(setting_in("[picture]\n", "frame_generation"), None);
    }

    /// An earlier version's frame generation "on at the start" becomes 2x in the game's settings
    /// once, where they have it off; a 3x the menu in the game chose is kept, and off asks
    /// nothing.
    #[test]
    fn frame_generation_on_at_the_start_is_carried_over_once() {
        let on = Options { frame_generation: true, ..Options::default() };
        let fg = |o: &Options, text: &str| carried_over(o, &format!("[picture]\nframe_rate = 60\n{text}"));
        let two = vec![("frame_generation", "2x".to_owned())];
        assert_eq!(fg(&on, ""), two);
        assert_eq!(fg(&on, "frame_generation = default\n"), two);
        assert_eq!(fg(&on, "frame_generation = off\n"), two);
        assert!(fg(&on, "frame_generation = 3x\n").is_empty(), "the menu's 3x kept");
        assert!(fg(&Options::default(), "").is_empty());
        let dir = std::env::temp_dir().join(format!("launcher-carry-{}", std::process::id()));
        let (game, data) = (dir.join("game"), dir.join("data"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("MicrosoftGame.config"), "<Game><TitleId>1234ABCD</TitleId></Game>").unwrap();
        let mut o = Options { game_dir: game.to_string_lossy().into_owned(), ..on };
        assert_eq!(carry_over(&mut o, &data), Ok(true));
        assert!(!o.frame_generation, "carried over once");
        assert_eq!(title_value(&data, 0x1234_ABCD, "frame_generation"), "2x");
        set_title_value(&data, 0x1234_ABCD, "picture", "frame_generation", "off").unwrap();
        assert_eq!(carry_over(&mut o, &data), Ok(false));
        assert_eq!(title_value(&data, 0x1234_ABCD, "frame_generation"), "off", "the next start leaves F10's off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The cap the launcher passed at every start goes into the game's settings once, where they
    /// hold none (or the game's own), so a player's cap stays as it was; one F10 chose is kept.
    #[test]
    fn the_cap_is_carried_over_to_the_games_settings() {
        let thirty = Options { frame_rate: 30, ..Options::default() };
        assert_eq!(carried_over(&thirty, ""), [("frame_rate", "30".to_owned())]);
        assert_eq!(carried_over(&thirty, "[picture]\nframe_rate = default\n"), [("frame_rate", "30".to_owned())]);
        let fifty = Options { frame_rate: 50, ..Options::default() };
        assert_eq!(carried_over(&fifty, ""), [("frame_rate", "60".to_owned())], "50 is the game at 60");
        assert!(carried_over(&thirty, "[picture]\nframe_rate = 40\n").is_empty(), "F10's 40 kept");
    }

    /// QUALITY needs more of both; a card sold as 8 GB gets BALANCED, a larger one with a PC sold
    /// with 16 GB SERIES S, less than either LIGHT.
    #[test]
    fn the_pc_picks_the_preset() {
        assert_eq!(Preset::for_pc(8_000, 15_500), Preset::Balanced);
        assert_eq!(Preset::for_pc(12_000, 15_500), Preset::SeriesS);
        assert_eq!(Preset::for_pc(16_000, 15_500), Preset::SeriesS);
        assert_eq!(Preset::for_pc(8_000, 32_000), Preset::Balanced);
        assert_eq!(Preset::for_pc(12_000, 32_000), Preset::Quality);
        assert_eq!(Preset::for_pc(6_000, 32_000), Preset::Light);
        assert_eq!(Preset::for_pc(8_000, 8_000), Preset::Light);
        assert_eq!(Preset::for_pc(0, 0), Preset::Balanced, "a PC not read is taken as an average one");
    }

    #[test]
    fn a_preset_sets_the_console_rate_and_size() {
        let mut o = Options::default();
        Preset::Balanced.apply(&mut o);
        assert!(o.series_s);
        assert_eq!((o.frame_rate, o.resolution.as_deref()), (30, Some("1920x1080")));
        assert_eq!(Preset::of(&o, &[]), Some(Preset::Balanced));
        Preset::Quality.apply(&mut o);
        assert!(!o.series_s);
        assert_eq!((o.frame_rate, o.resolution.clone()), (60, None));
        assert_eq!(Preset::of(&o, &[]), Some(Preset::Quality));
        o.frame_rate = 40;
        assert_eq!(Preset::of(&o, &[]), None, "changed by hand: no preset's");
        Preset::Light.apply(&mut o);
        assert_eq!((o.resolution.as_deref(), o.fast_math), (Some("1664x936"), 1));
        assert!(Preset::Balanced.title_settings().unwrap().contains("\ntexture_quality = low\n"));
        assert!(Preset::Quality.title_settings().unwrap().contains("\n[picture]\nframe_rate = 60\nupscaler_mode = quality\n"));
        // Series S: the console's size, set (a 4K a Series X run saved is not kept), and its own
        // textures; told from Balanced, whose options are the same, by the game's settings.
        Preset::SeriesS.apply(&mut o);
        assert!(o.series_s);
        assert_eq!((o.frame_rate, o.resolution.as_deref(), o.fast_math), (30, Some("1920x1080"), 0));
        assert!(!Preset::SeriesS.title_settings().unwrap().contains("low"));
        assert!(Preset::SeriesS.title_keys().iter().all(|(_, k, v)| !k.ends_with("_quality") || *v == "default"));
        let read = |p: Preset| -> Vec<(&str, String)> {
            let file = p.title_settings().unwrap();
            Preset::title_keys_read().map(|k| (k, setting_in(file, k).unwrap_or_else(|| "default".to_owned()))).collect()
        };
        assert_eq!(Preset::of(&o, &read(Preset::SeriesS)), Some(Preset::SeriesS), "as a first start sets it");
        assert_eq!(Preset::of(&o, &read(Preset::Balanced)), Some(Preset::Balanced));
        assert_eq!(Preset::of(&o, &[]), Some(Preset::Balanced), "the game's settings not read: the first");
        for p in [Preset::Balanced, Preset::SeriesS] {
            let chosen: Vec<_> = p.title_keys().iter().filter(|(_, k, _)| *k != "frame_rate").map(|(_, k, v)| (*k, v.to_string())).collect();
            assert_eq!(Preset::of(&o, &chosen), Some(p), "{p:?} chosen by hand");
        }
        // The rate a preset sets is the one the game's settings get, where F10 changes it.
        for p in PRESETS {
            let mut o = Options::default();
            p.apply(&mut o);
            let file = p.title_keys().iter().find(|(_, k, _)| *k == "frame_rate").map(|(_, _, v)| *v);
            assert_eq!(file, Some(crate::options::game_frame_rate(o.frame_rate).to_string().as_str()), "{p:?}");
            let seed = p.title_settings().unwrap();
            assert_eq!(setting_in(seed, "frame_rate").as_deref(), file, "{p:?}'s first settings");
        }
    }

    /// A first start sets the preset for the PC without being asked: Light's size, rate and
    /// console, but not its fast math, which changes the picture. Light chosen by hand keeps it.
    #[test]
    fn the_preset_set_by_itself_leaves_fast_math_off() {
        let mut first = Options::default();
        Preset::Light.suggest(&mut first);
        assert!(first.series_s);
        assert_eq!((first.frame_rate, first.resolution.as_deref(), first.fast_math), (30, Some("1664x936"), 0));
        assert_eq!(Preset::of(&first, &[]), Some(Preset::Light), "still shown as Light");
        let mut chosen = Options::default();
        Preset::Light.apply(&mut chosen);
        assert_eq!(chosen.fast_math, 1, "chosen by hand, as before");
        assert_eq!(Preset::of(&chosen, &[]), Some(Preset::Light));
        let max = Options { fast_math: 2, ..chosen };
        assert_eq!(Preset::of(&max, &[]), None, "fast math beyond Light's is no preset's");
        let mut balanced = Options::default();
        Preset::Balanced.suggest(&mut balanced);
        balanced.fast_math = 1;
        assert_eq!(Preset::of(&balanced, &[]), None, "fast math turned on by hand over Balanced");
    }

    #[test]
    fn a_drivers_version_is_its_makers() {
        let packed = |a: i64, b: i64, c: i64, d: i64| a << 48 | b << 32 | c << 16 | d;
        assert_eq!(driver_version(NVIDIA, packed(32, 0, 15, 6636)), "566.36");
        assert_eq!(driver_version(NVIDIA, packed(31, 0, 15, 3713)), "537.13");
        assert_eq!(driver_version(AMD, packed(32, 0, 21025, 1024)), "32.0.21025.1024");
        assert_eq!(driver_version(NVIDIA, 0), "");
    }

    #[test]
    fn a_titles_setting_is_read_and_written_by_its_id() {
        let data = std::env::temp_dir().join(format!("launcher-title-{}", std::process::id()));
        assert_eq!(title_value(&data, 0x1234_ABCD, "upscaler"), "default");
        set_title_value(&data, 0x1234_ABCD, "picture", "upscaler", "fsr").unwrap();
        assert_eq!(title_value(&data, 0x1234_ABCD, "upscaler"), "fsr");
        assert_eq!(std::fs::read_to_string(data.join("1234ABCD").join("settings.ini")).unwrap(), "[picture]\nupscaler = fsr\n");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_title_id_comes_from_the_manifest() {
        let manifest = "<?xml version=\"1.0\"?>\n<Game configVersion=\"1\">\n  <TitleId> 1234ABCD </TitleId>\n</Game>\n";
        assert_eq!(manifest_title_id(manifest), Some(0x1234_ABCD));
        assert_eq!(manifest_title_id("<Game></Game>"), None);
        assert_eq!(manifest_title_id("<TitleId>not hex</TitleId>"), None);
    }

    #[test]
    fn a_settings_file_already_there_is_kept() {
        let dir = std::env::temp_dir().join(format!("launcher-seed-{}", std::process::id()));
        let (game, data) = (dir.join("game"), dir.join("data"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("MicrosoftGame.config"), "<Game><TitleId>1234ABCD</TitleId></Game>").unwrap();
        assert_eq!(seed_title_settings(&data, &game, BALANCED_SETTINGS), Ok(true));
        let file = data.join("1234ABCD").join("settings.ini");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), BALANCED_SETTINGS);
        std::fs::write(&file, "[picture]\nresolution = 1280x720\n").unwrap();
        assert_eq!(seed_title_settings(&data, &game, BALANCED_SETTINGS), Ok(false));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[picture]\nresolution = 1280x720\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The game's minimum is each of the five at its first choice, the number 0 as the layer's
    /// table has it (victory-bogdy's off sets them all to 0), in the section the menu in the game
    /// writes them in; a value is read as the layer reads it.
    #[test]
    fn the_games_minimum_is_each_ray_tracing_settings_least() {
        let least_of: Vec<&str> = RAY_TRACING_FIELDS.iter().map(|k| least(k).unwrap()).collect();
        assert_eq!(least_of, ["low", "low", "low", "off", "off"]);
        for key in RAY_TRACING_FIELDS {
            let s = crate::game_settings::SETTINGS.iter().find(|s| s.key == key).unwrap();
            assert_eq!(s.choices[0].value, 0.0, "{key}");
            assert_eq!(section_of(key), "untested", "{key}");
        }
        assert_eq!(title_choice("bvh_quality", "HIGH"), Some("high"));
        assert_eq!(title_choice("bvh_quality", "0"), Some("low"), "its number");
        assert_eq!(title_choice("rt_dynamic_shadows", "1"), Some("on"));
        assert_eq!(title_choice("bvh_quality", "Default"), Some("default"));
        assert_eq!(title_choice("bvh_quality", "extreme"), None);
        assert_eq!(title_choice("no_such_setting", "low"), None);
    }

    /// The game's settings as `title_value` reads them, for the five.
    fn rt(values: [&str; 5]) -> Vec<(&'static str, String)> {
        RAY_TRACING_FIELDS.iter().zip(values).map(|(k, v)| (*k, v.to_owned())).collect()
    }

    /// Into the game's minimum the five go to their least and what they were is kept; out of it,
    /// to on or to off, it is put back. A change the menu in the game made meanwhile is the last.
    #[test]
    fn the_games_minimum_puts_back_what_the_player_had() {
        use RayTracing::{GameMinimum, Off, On};
        let mine = rt(["high", "default", "default", "default", "default"]);
        let lows = rt(["low", "low", "low", "off", "off"]);
        let (writes, kept) = ray_tracing_change(On, GameMinimum, &mine, &[]);
        assert_eq!(
            writes,
            [
                ("untested", "bvh_quality", "low"),
                ("untested", "rt_directional_shadows", "low"),
                ("untested", "rt_local_shadows", "low"),
                ("untested", "rt_lod_light_shadows", "off"),
                ("untested", "rt_dynamic_shadows", "off"),
            ]
        );
        assert_eq!(kept[0], ("bvh_quality", "high"));
        assert!(kept[1..].iter().all(|(_, v)| *v == "default") && kept.len() == 5);
        for out in [On, Off] {
            let (writes, after) = ray_tracing_change(GameMinimum, out, &lows, &kept);
            assert_eq!(writes[0], ("untested", "bvh_quality", "high"), "{out:?}");
            assert!(writes[1..].iter().all(|(s, _, v)| (*s, *v) == ("untested", "default")) && writes.len() == 5, "{out:?}");
            assert!(after.is_empty(), "{out:?}: nothing kept after");
        }
        // The menu in the game raised one meanwhile: the last change, not written over.
        let changed = rt(["low", "medium", "low", "off", "off"]);
        assert_eq!(ray_tracing_change(GameMinimum, On, &changed, &kept), (Vec::new(), Vec::new()));
        // Nothing kept (a minimum written by hand): the game's own put back.
        let (writes, _) = ray_tracing_change(GameMinimum, On, &lows, &[]);
        assert!(writes.iter().all(|(_, _, v)| *v == "default") && writes.len() == 5);
        // Between on and off nothing of the game's is written.
        assert_eq!(ray_tracing_change(On, Off, &mine, &[]), (Vec::new(), Vec::new()));
        assert_eq!(ray_tracing_change(Off, On, &lows, &[]), (Vec::new(), Vec::new()), "the menu's own lows are the player's");
        // A minimum an earlier launcher turned off left the five low and what was kept: put back
        // at the next change, and chosen again it keeps what it kept.
        let (writes, after) = ray_tracing_change(Off, On, &lows, &kept);
        assert_eq!((writes[0].2, after.len()), ("high", 0));
        assert_eq!(ray_tracing_change(Off, GameMinimum, &lows, &kept).1, kept);
        // The numbers the layer takes count as their choices.
        assert!(ray_tracing_at_least(&rt(["0", "LOW", "low", "0", "off"])));
        assert!(!ray_tracing_at_least(&rt(["low", "low", "low", "off", "default"])));
        assert!(!ray_tracing_at_least(&[]), "the game's own");
    }

    /// The same, through a settings file as the menu in the game writes it: the five go into its
    /// `[untested]` lines, each one line, and the player's high comes back.
    #[test]
    fn the_games_minimum_writes_the_menus_own_lines() {
        let data = std::env::temp_dir().join(format!("launcher-rt-{}", std::process::id()));
        let file = title_file(&data, 0x1234_ABCD);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let menu = "[picture]\nframe_rate = 60\n\n[untested]\nbvh_quality = default\nrt_directional_shadows = high\n";
        std::fs::write(&file, menu).unwrap();
        let read = || -> Vec<(&'static str, String)> { RAY_TRACING_FIELDS.iter().map(|k| (*k, title_value(&data, 0x1234_ABCD, k))).collect() };
        let apply = |writes: Vec<(&str, &str, &str)>| {
            for (section, key, value) in writes {
                set_title_value(&data, 0x1234_ABCD, section, key, value).unwrap();
            }
        };
        let (writes, kept) = ray_tracing_change(RayTracing::On, RayTracing::GameMinimum, &read(), &[]);
        apply(writes);
        assert!(ray_tracing_at_least(&read()));
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches("rt_directional_shadows").count(), 1, "{text}");
        assert!(text.contains("[untested]\nbvh_quality = low\nrt_directional_shadows = low\n"), "{text}");
        let (writes, _) = ray_tracing_change(RayTracing::GameMinimum, RayTracing::On, &read(), &kept);
        apply(writes);
        assert_eq!(title_value(&data, 0x1234_ABCD, "rt_directional_shadows"), "high");
        assert_eq!(title_value(&data, 0x1234_ABCD, "rt_dynamic_shadows"), "default");
        assert_eq!(title_value(&data, 0x1234_ABCD, "frame_rate"), "60", "the rest kept");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_layers_exit_codes_say_where_the_setting_stands() {
        assert_eq!(Driver::from_exit(Some(0)), Driver::Set);
        assert_eq!(Driver::from_exit(Some(1)), Driver::Failed);
        assert_eq!(Driver::from_exit(Some(2)), Driver::NeedsAdmin);
        assert_eq!(Driver::from_exit(Some(3)), Driver::NotNvidia);
        assert_eq!(Driver::from_exit(None), Driver::Failed);
    }
}
