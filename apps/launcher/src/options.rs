//! `options.ini` beside the launcher: what each start passes the layer. The same file and keys
//! as the layer's own package scripts (`game_dir`, `frame_rate`, `resolution`, `stream_budget`,
//! `licenses`), with what those scripts took as separate commands kept here too: the console
//! the game sees (`series-x.cmd` / `series-s.cmd`), the intro video (`-Intro`), and mouse and
//! keyboard (the presence of `bindings.ini`).
//!
//! The file is `key = value` lines; `;` or `#` starts a comment, but in `game_dir`, whose value is
//! the rest of its line as written. A key left out has its default. Writing a key replaces its
//! line and keeps every other line and comment; a key the file does not have goes at its end.

/// The output sizes the layer takes (`WHISKEY_RESOLUTION`): the game's own display modes, then the
/// wide ones (21:9 and 32:9), which the layer lists for the game in place of 1664x936 and under
/// which it lays the game's 16:9 interface in the middle.
pub const RESOLUTIONS: [&str; 9] =
    ["3840x2160", "2560x1440", "1920x1080", "1664x936", "1280x720", "5120x1440", "3840x1600", "3440x1440", "2560x1080"];

/// The add-ons by name: the store id the game asks about, and what it is.
pub const ADDONS: [(&str, &str, &str); 2] =
    [("ultimate", "9PN4LLBR8RCH", "the Ultimate upgrade"), ("vcp", "9PLVSSH8849X", "the VCP add-on")];

/// The frame-rate caps offered: the game's own steps (30, 40, 60) and 50, between them, which the
/// layer's clock keeps to while the game is set to the step above it ([`game_frame_rate`]).
pub const FRAME_RATES: [u32; 4] = [30, 40, 50, 60];

/// The game's own setting for the cap `fps`: the least of its steps at or above it.
pub fn game_frame_rate(fps: u32) -> u32 {
    [30, 40, 60].into_iter().find(|&step| step >= fps).unwrap_or(60)
}

/// The cap as it stands, where the launcher's choice is `chosen` and the game's settings file
/// (which the menu in the game, F10, writes too) holds `file` for it: the file's step, the last
/// one chosen either way; 50 while the file still holds the 60 it was set as; `chosen` where the
/// file holds none of the game's steps.
pub fn frame_rate_now(chosen: u32, file: Option<&str>) -> u32 {
    match file.and_then(|v| v.trim().parse::<u32>().ok()).filter(|v| [30, 40, 60].contains(v)) {
        Some(step) if step == game_frame_rate(chosen) => chosen,
        Some(step) => step,
        None => chosen,
    }
}

/// The stream budgets offered in the app, in MB (any other number can be written by hand).
pub const STREAM_BUDGETS: [u64; 8] = [1500, 2000, 2500, 3000, 3500, 4000, 5000, 6000];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The game's folder, the one with its program; empty while none is set.
    pub game_dir: String,
    pub frame_rate: u32,
    /// One of [`RESOLUTIONS`]; `None`: the size the game's own settings hold.
    pub resolution: Option<String>,
    /// The game's budget for streamed memory in MB; `None`: its own.
    pub stream_budget: Option<u64>,
    /// The names (of [`ADDONS`]) of the add-ons owned.
    pub licenses: Vec<String>,
    pub series_s: bool,
    /// Whether the game's intro video plays.
    pub intro: bool,
    pub mouse_keyboard: bool,
    /// An earlier version's frame generation "on at the start", which wrote 2x in the game's
    /// settings at every start, over what the menu in the game (F10) had chosen. Now the game's
    /// setting is the one choice (the Graphics page and F10 both write it); this carries an older
    /// file's `on` over to it once, at the next start (`crate::system::carried_over`), then is off.
    pub frame_generation: bool,
    /// How far the translated shaders take the host's own arithmetic (`WHISKEY_FAST_MATH`): 0 not
    /// at all, 1 its products with zero and 16-bit conversions, 2 its plain product everywhere.
    /// Faster each step, not the console's bits everywhere.
    pub fast_math: u8,
    /// Whether the game's window covers the screen from the start, borderless (`WHISKEY_FULLSCREEN`);
    /// Alt+Enter switches in the game either way.
    pub fullscreen: bool,
    /// The game's ray tracing: as the game has it, at the game's own least, or not traced.
    pub ray_tracing: RayTracing,
    /// The game's five ray-tracing settings (`crate::system::RAY_TRACING_FIELDS`) as its settings
    /// file held them when the game's minimum was chosen, each as that file writes it: what
    /// leaving the minimum puts back. Empty while there is nothing to put back.
    pub ray_tracing_kept: Vec<(&'static str, &'static str)>,
    /// Whether an AMD card's shaders are made as for NVIDIA's, in waves of 32 lanes
    /// (`WHISKEY_HOST_MAX_WAVE`), not in AMD's waves of 64, under which AMD's compiler crashed.
    pub amd_compatibility: bool,
    /// What the game waits for at its start while its shader pipelines are made.
    pub shader_wait: ShaderWait,
    /// Whether the threads the game records its drawing on run above this PC's other work
    /// (`WHISKEY_RECORD_PRIORITY=1`): steadier frames in busy scenes on 6- and 8-core processors.
    pub record_priority: bool,
    /// Whether the number of those threads follows the processor (`WHISKEY_SUBRENDER_WORKERS=auto`:
    /// 6 on up to 12 hardware threads, 7 on up to 15, 8 above), not always the most (8).
    pub recording_threads_auto: bool,
    /// Whether each picture waits for the screen (`WHISKEY_VSYNC=1`): no tearing on a screen of
    /// a fixed rate, at the cost of a little delay.
    pub vsync: bool,
    /// Whether the layer's clock is kept a little under the screen's rate (`WHISKEY_FRAME_CAP=vrr`),
    /// so a G-Sync or FreeSync screen stays in its range.
    pub vrr: bool,
    /// The textures' sharpness under an upscaler (`WHISKEY_MIP_BIAS`): the title's own, or
    /// finer levels the smaller the game renders.
    pub mip_bias: MipBias,
    /// Anisotropic filtering forced on the title's textures (`WHISKEY_ANISO`): 0 its own, or 2,
    /// 4, 8 or 16.
    pub anisotropy: u8,
    /// DLSS's model (`WHISKEY_DLSS_PRESET`): none is the layer's own choice.
    pub dlss_preset: Option<char>,
    /// The symbols the game's button prompts show.
    pub pad_symbols: PadSymbols,
    /// A DualSense's adaptive triggers, light bar and the PS5's own rumble.
    pub adaptive_triggers: bool,
    /// How strong the triggers' effects are: 0 strong (the game's own), 1 medium, 2 weak.
    pub trigger_strength: u8,
    /// A DualSense's haptics (its actuators play the game's own haptic sounds).
    pub haptics: bool,
    /// What a PlayStation pad's touchpad does.
    pub touchpad: Touchpad,
    /// Whether the pads' rumble, triggers and haptics stop while the keyboard or the mouse is
    /// the device in use (`WHISKEY_VIBRATION_FOLLOWS_INPUT=0` when off).
    pub vibration_follows_input: bool,
    /// Whether A and B, and X and Y, change places on Xbox-style pads
    /// (`WHISKEY_SWAP_FACE_BUTTONS=1`). Off.
    pub swap_face_buttons: bool,
    /// How the sticks answer small moves in play (`WHISKEY_STICK_CURVE`).
    pub stick_curve: StickCurve,
    /// Whether the game's Opus voices and its reverb are computed on threads of their own, not the
    /// game's mixer's (`WHISKEY_AUDIO_ASYNC=1`). Experimental and off: whether the game reads their
    /// late results as the layer expects has not been played.
    pub audio_threads: bool,
    /// Whether the mods in the `mods` folder are loaded with the game (`WHISKEY_NO_MODS=1` when
    /// off).
    pub mods: bool,
    /// The layer's performance panel shown from the start, compact (`WHISKEY_PERF_OVERLAY`); F9 goes
    /// from compact to detailed to hidden in the game either way.
    pub performance_panel: bool,
    /// The game's priority among this PC's programs.
    pub priority: Priority,
    /// What the launcher does once the game has started.
    pub after_launch: AfterLaunch,
    /// The launcher's language.
    pub language: Language,
    /// Whether the launcher looks for a new version of itself, and of the mods it installed, when
    /// it starts.
    pub check_updates: bool,
    /// Whether a mod the launcher installed is updated by itself when a new version of it is
    /// found.
    pub update_mods: bool,
    /// More arguments for the game itself, as written, after the launcher's own.
    pub extra_args: String,
}

/// The textures' sharpness under an upscaler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MipBias {
    Off,
    /// Half of what the render size asks for: less shimmer on fine patterns.
    Soft,
    Auto,
}

/// The game's ray tracing. The file says it in two keys, `ray_tracing` (on or off, as every
/// version has written it) and `ray_tracing_detail` (full or minimum), so that a launcher of an
/// earlier version, which refuses any other value of `ray_tracing`, still opens a file this one
/// wrote, and reads the minimum as what it is to the card: on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayTracing {
    /// The card traces, with the game's ray-tracing settings as they are: the console's picture.
    On,
    /// The card traces, with the game's five ray-tracing settings at their least in its settings
    /// file: less detail than the console's, which the game draws knowing it, to be lighter.
    GameMinimum,
    /// Nothing traced (`WHISKEY_RAY_TRACING=0`): the layer makes no structures and drops the passes
    /// that would trace them, without the game knowing; for a card whose ray tracing stops
    /// answering.
    Off,
}

/// The ray tracing the Graphics page's row goes through, in its order: from the console's
/// picture down.
pub const RAY_TRACING: [RayTracing; 3] = [RayTracing::On, RayTracing::GameMinimum, RayTracing::Off];

/// What the game waits for at its start while its shader pipelines are made
/// (`WHISKEY_SHADER_WAIT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderWait {
    /// The layer's own choice, nothing passed: every pipeline while the cache's own runs have
    /// drawn with fewer than a thousand (the first start, in practice), then only those needed.
    Auto,
    /// Every pipeline the game creates, at every start (`all`): long starts, no pause in play.
    Every,
    /// Only those the game draws with first (`needed`), even at the first start; the rest are
    /// made while it plays, a late one costing a short pause.
    Needed,
}

/// The symbols the game's button prompts show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadSymbols {
    /// Those of the device last used.
    Auto,
    Xbox,
    PlayStation,
}

/// How the pads' sticks answer small moves in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickCurve {
    /// As read, as the console gives them to the game.
    Default,
    /// Both sticks eased near their rest; a full push unchanged.
    Smooth,
    /// The right stick (the aim) only.
    SmoothAim,
}

/// What a PlayStation pad's touchpad does beside its click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touchpad {
    /// The map's pan and zoom, and swipes for the direction pad in play.
    On,
    /// The map's pan and zoom only.
    Map,
    /// As `On`, and a click on its right half is Menu.
    Split,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Normal,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterLaunch {
    Minimize,
    Close,
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// Windows' own.
    Auto,
    English,
    Portuguese,
}

/// The anisotropic filtering levels offered; 0 is the title's own.
pub const ANISOTROPY: [u8; 5] = [0, 2, 4, 8, 16];

/// DLSS's models offered: the layer's own choice, then the two the current DLSS has for a
/// game's picture (K, the older transformer model; M, the newer one).
pub const DLSS_PRESETS: [Option<char>; 3] = [None, Some('k'), Some('m')];

impl Default for Options {
    fn default() -> Options {
        Options {
            game_dir: String::new(),
            frame_rate: 60,
            resolution: None,
            stream_budget: None,
            licenses: Vec::new(),
            series_s: false,
            intro: false,
            mouse_keyboard: true,
            frame_generation: false,
            fast_math: 0,
            fullscreen: true,
            ray_tracing: RayTracing::On,
            ray_tracing_kept: Vec::new(),
            amd_compatibility: true,
            shader_wait: ShaderWait::Auto,
            record_priority: false,
            recording_threads_auto: false,
            vsync: false,
            vrr: false,
            mip_bias: MipBias::Off,
            anisotropy: 0,
            dlss_preset: None,
            pad_symbols: PadSymbols::Auto,
            adaptive_triggers: true,
            trigger_strength: 0,
            haptics: true,
            touchpad: Touchpad::On,
            vibration_follows_input: true,
            swap_face_buttons: false,
            stick_curve: StickCurve::Default,
            audio_threads: false,
            mods: true,
            performance_panel: false,
            priority: Priority::Normal,
            after_launch: AfterLaunch::Minimize,
            language: Language::Auto,
            check_updates: true,
            update_mods: true,
            extra_args: String::new(),
        }
    }
}

/// The file the launcher writes when there is none: every key with what it does.
pub const TEMPLATE: &str = "\
; What the launcher starts the game with, read at each start. The launcher's settings page writes
; it; every line can also be changed by hand while the launcher is closed.

; The game's folder, the one with game_scarlett_master.exe: the whole path as it is, without
; quotes and with nothing after it on the line (as: D:\\Games\\Title).
game_dir =

; The console the game sees: series-x, or series-s (less memory: for 8 GB graphics cards or
; 16 GB of RAM).
console = series-x

; Frames a second the game aims for: 30, 40, 50, 60. The game's own is 30. The launcher writes
; 30, 40 or 60 in the game's settings (in data\\), where the menu in the game (F10) changes it too:
; the last change is the one kept, and this line follows it. 50 sets the game to 60 and the
; layer's clock to 50, which holds while the game runs (F10's 60 stays at 50 until the next start).
frame_rate = 60

; The output size the game renders at: default, or one of 3840x2160, 2560x1440, 1920x1080,
; 1664x936, 1280x720, or for an ultrawide screen 5120x1440, 3840x1600, 3440x1440, 2560x1080
; (the game's interface stays 16:9, in the middle). default leaves the size the game's own
; settings hold. A smaller size costs the graphics card less.
resolution = default

; The upscaler (DLSS or FSR), its mode and sharpening, frame generation and Reflex are the
; game's settings, in data\\: the launcher's Graphics page and the menu in the game (F10) both
; change them, and the last change is the one kept.

; Kept for earlier versions, which wrote frame generation at 2x at every start: on carries that
; over to the game's settings once, at the next start (where they have it off), then reads off.
frame_generation = off

; The game's budget for streamed textures and geometry in MB: default, or a number lower than
; the game's own (6236 as a Series X, 3977 as a Series S), as 2000. For a card whose memory
; fills (the VRAM row of the panel, F9). The game drops texture detail to fit; too low and
; textures load and drop in turn. A number at or above the game's own changes nothing. default
; is the game's own, but on a card of less than 10 GB: 3000, and 2500 with frame generation on,
; which keep an 8 GB card under its budget.
stream_budget = default

; The add-ons you own on your own Xbox account, whose licences the game then sees as valid: none,
; all, or names from this list separated by commas (as: vcp, ultimate).
;   ultimate   the Ultimate upgrade
;   vcp        the VCP add-on
licenses = none

; The game's intro video at the start: skip or play.
intro = skip

; Mouse and keyboard as a pad, bound as bindings.ini (beside this file) says: on or off (pads only).
mouse_keyboard = on

; Fast math in the translated shaders: off, on or max. On, the graphics card does two kinds of the
; console's arithmetic its own way (a product with zero, and the 16-bit conversions): fewer
; instructions, about a tenth less work in the heaviest draws, but not the console's results in
; every case (where the game multiplies zero by an infinity, a pixel can turn black). max goes
; further: the card's plain product in every multiply, about 2.5% less work for the card in town,
; with more such pixels possible. A change translates the shaders again once, at the next start.
fast_math = off

; The game's window at the start: on covers the whole screen, without a frame; off is a window.
; Alt+Enter switches between the two in the game.
fullscreen = on

; The graphics card's ray tracing: on, or off where the card stops answering in the game (its
; picture freezes, then the game ends: device removed). Off, the game's ray-traced effects are
; not drawn.
ray_tracing = on

; With ray_tracing on, the game's own ray-tracing settings: full (as they are: the console's,
; unless the menu in the game, F10, changed them) or minimum. The Graphics page's \"Game's minimum\"
; writes minimum here and the game's five ray-tracing settings at their least in the game's
; settings (in data\\), and puts back what they were when it is left. Less detail than the
; console's, to be lighter, while the card still traces; not checked in the game yet. Where the
; menu in the game has changed one of the five since, this reads as full.
ray_tracing_detail = full

; What the five were before minimum, which the launcher keeps to put back: none, or key:value
; separated by commas. The launcher writes it, and leaves out a pair it does not know.
ray_tracing_kept = none

; On an AMD graphics card: on makes the game's shaders as for an NVIDIA card (in waves of 32
; lanes, which AMD's cards run too), the form every NVIDIA card plays with; off makes them in
; AMD's waves of 64, under which AMD's driver crashed at the first start. A change translates
; the shaders again once, at the next start. Other cards: no effect.
amd_compatibility = on

; What the game waits for at its start while it prepares its shaders. all (the launcher's
; Automatic; the name earlier versions gave it, kept so that they still read this file): every one
; it creates (some 100,000) while your own runs have drawn with fewer than a thousand, so the first
; start is long and has no pause for a shader in play; after that only those it draws with first,
; the rest prepared while you play. every: every one at every start (long starts, never a pause
; for a shader in play). needed: only the few thousand it draws with first, even at the first start
; (a few minutes then); the rest are prepared while you play, a late one costing a short pause.
; auto is read as all.
shader_wait = all

; For busy scenes (traffic, crowds) on a 6- or 8-core processor. record_priority: on runs the
; threads the game records its drawing on above this PC's other work (off or on).
; recording_threads: auto sizes their number to the processor (6 on up to 12 hardware threads, 7
; on up to 15, 8 above), default always uses 8. Try them one at a time, in the same busy place.
record_priority = off
recording_threads = default

; Each picture waits for the screen: off or on. On, a screen of a fixed rate shows no tearing, with
; a little more delay between the pad and the picture. Leave it off on a screen with G-Sync or
; FreeSync.
vsync = off

; For a G-Sync or FreeSync screen: on keeps the frame rate a little under the screen's own rate,
; so the screen stays in the range where it follows the game (no tearing, no VSync delay). Leave
; vsync off with it.
vrr = off

; The textures' sharpness when DLSS or FSR renders the game smaller than the screen: off (the
; game's own), soft, or auto (finer texture levels the smaller the game renders, as the upscalers'
; makers advise). Sharper ground and walls at a distance; fine patterns can shimmer more.
mip_bias = off

; Anisotropic filtering forced on the game's textures: off (the game's own), or 2, 4, 8 or 16.
; Sharper textures seen at a slant (roads, floors), for a little of the graphics card's time.
anisotropy = off

; DLSS's model: default (the layer's choice), k or m. Both are transformer models; k is the older
; and lighter on the card, m the newer.
dlss_preset = default

; The symbols on the game's button prompts: auto (those of the pad last used), xbox or
; playstation.
pad_symbols = auto

; A DualSense's adaptive triggers, with its light bar and the PS5's own rumble: on or off.
adaptive_triggers = on

; How strong the adaptive triggers' effects are: strong (the game's own), medium or weak.
trigger_strength = strong

; A DualSense's haptics, the game's own haptic sounds on its actuators: on or off. They need the
; pad on a USB cable.
haptics = on

; A PlayStation pad's touchpad: on (pan and zoom on the map, swipes for the direction pad), map
; (the map only), split (as on, and a click on its right half is Menu) or off. Its click is View
; in every case.
touchpad = on

; The pads' rumble, a DualSense's triggers and haptics, only while a pad is the device in use: on
; (a pad left on the desk is still while you play on the keyboard and the mouse) or off (it
; rumbles whatever you play with).
vibration_follows_input = on

; Accessibility: A and B, and X and Y, change places on Xbox-style pads (as on a Nintendo pad):
; off or on. A PlayStation pad keeps its own buttons.
swap_face_buttons = off

; Accessibility: how the sticks answer small moves in play: default (as read), smooth (both eased
; near their rest, for fine aim or hands that shake; a full push stays full) or smooth_aim (the
; right stick only). The game's menus, map and wheel always get the sticks as read.
stick_curve = default

; Experimental: the game's audio decoding (its Opus voices) and its reverb on threads of their
; own, not the game's mixer's: off or on. It can help where the radio or the sound stutters in
; heavy scenes; whether the game takes their results as well as before has not been checked in
; the game.
audio_threads = off

; The mods in the mods folder (beside this file), loaded with the game: on or off. Off plays the
; game as it is without removing them.
mods = on

; The layer's performance panel shown from the start: off or on. In the game F9 goes from compact to
; detailed to hidden.
performance_panel = off

; The game's priority among this PC's programs: normal or high.
priority = normal

; What the launcher does once the game has started: minimize, close or keep (stay open).
after_launch = minimize

; The launcher's language: auto (Windows' own), en or pt-br.
language = auto

; Whether the launcher looks for a new version of itself and of the mods it installed when it
; starts (it asks GitHub, and sends nothing of yours): on or off.
check_updates = on

; Whether a mod the launcher installed is updated by itself when its author publishes a new
; version (found when the launcher looks for updates): on or off.
update_mods = on

; More arguments for the game itself, as written, after the launcher's own. Empty by default.
extra_args =
";

impl Options {
    /// The options of `text`, each value checked but the game's folder, which may not be set yet.
    pub fn parse(text: &str) -> Result<Options, String> {
        let mut o = Options::default();
        // Ray tracing's two keys, in either order.
        let (mut traced, mut minimum) = (true, false);
        for line in text.trim_start_matches('\u{feff}').lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with([';', '#']) {
                continue;
            }
            let Some((key, value)) = t.split_once('=') else {
                return Err(format!("not a `key = value` line: {line}"));
            };
            let key = key.trim().to_ascii_lowercase();
            if key == "game_dir" {
                // The rest of its line as written: a folder's name may hold a ; or a #.
                o.game_dir = value.trim().trim_matches('"').to_owned();
                continue;
            }
            if key == "extra_args" {
                o.extra_args = value.trim().to_owned();
                continue;
            }
            let value = value.split([';', '#']).next().unwrap_or("").trim().to_ascii_lowercase();
            match key.as_str() {
                "frame_rate" => {
                    o.frame_rate = match value.parse() {
                        Ok(fps) if FRAME_RATES.contains(&fps) => fps,
                        _ => return Err(format!("frame_rate is 30, 40, 50 or 60, not {value}")),
                    }
                }
                "resolution" => {
                    o.resolution = match value.as_str() {
                        "default" => None,
                        v if RESOLUTIONS.contains(&v) => Some(value),
                        _ => {
                            return Err(format!("resolution is default or one of {}, not {value}", RESOLUTIONS.join(", ")));
                        }
                    }
                }
                "stream_budget" => {
                    o.stream_budget = match value.as_str() {
                        "default" => None,
                        _ => Some(
                            value
                                .parse()
                                .ok()
                                .filter(|&mb| (1..=9_999_999).contains(&mb))
                                .ok_or_else(|| format!("stream_budget is default or a number of MB (as 2000), not {value}"))?,
                        ),
                    }
                }
                "licenses" => o.licenses = licenses(&value)?,
                "console" => {
                    o.series_s = match value.as_str() {
                        "series-s" => true,
                        "series-x" => false,
                        _ => return Err(format!("console is series-x or series-s, not {value}")),
                    }
                }
                "intro" => {
                    o.intro = match value.as_str() {
                        "play" => true,
                        "skip" => false,
                        _ => return Err(format!("intro is skip or play, not {value}")),
                    }
                }
                "mouse_keyboard" => {
                    o.mouse_keyboard = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => return Err(format!("mouse_keyboard is on or off, not {value}")),
                    }
                }
                "frame_generation" => {
                    o.frame_generation = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => return Err(format!("frame_generation is on or off, not {value}")),
                    }
                }
                "fast_math" => {
                    o.fast_math = match value.as_str() {
                        "off" => 0,
                        "on" => 1,
                        "max" => 2,
                        _ => return Err(format!("fast_math is off, on or max, not {value}")),
                    }
                }
                "fullscreen" => {
                    o.fullscreen = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => return Err(format!("fullscreen is on or off, not {value}")),
                    }
                }
                "ray_tracing" => traced = on_off("ray_tracing", &value)?,
                "ray_tracing_detail" => {
                    minimum = match value.as_str() {
                        "full" => false,
                        "minimum" => true,
                        _ => return Err(format!("ray_tracing_detail is full or minimum, not {value}")),
                    }
                }
                "ray_tracing_kept" => o.ray_tracing_kept = ray_tracing_kept(&value),
                "amd_compatibility" => {
                    o.amd_compatibility = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => return Err(format!("amd_compatibility is on or off, not {value}")),
                    }
                }
                "shader_wait" => {
                    o.shader_wait = match value.as_str() {
                        // Earlier versions wrote `all` and passed nothing for it, so the layer
                        // chose: read as what it did, so that no one's starts change.
                        "auto" | "all" => ShaderWait::Auto,
                        "every" | "all_starts" => ShaderWait::Every,
                        "needed" => ShaderWait::Needed,
                        _ => return Err(format!("shader_wait is auto, every or needed, not {value}")),
                    }
                }
                "vsync" => o.vsync = on_off("vsync", &value)?,
                "record_priority" => o.record_priority = on_off("record_priority", &value)?,
                "recording_threads" => {
                    o.recording_threads_auto = match value.as_str() {
                        "auto" => true,
                        "default" => false,
                        _ => return Err(format!("recording_threads is default or auto, not {value}")),
                    }
                }
                "vrr" => o.vrr = on_off("vrr", &value)?,
                "trigger_strength" => {
                    o.trigger_strength = match value.as_str() {
                        "strong" => 0,
                        "medium" => 1,
                        "weak" => 2,
                        _ => return Err(format!("trigger_strength is strong, medium or weak, not {value}")),
                    }
                }
                "mip_bias" => {
                    o.mip_bias = match value.as_str() {
                        "off" => MipBias::Off,
                        "soft" => MipBias::Soft,
                        "auto" => MipBias::Auto,
                        _ => return Err(format!("mip_bias is off, soft or auto, not {value}")),
                    }
                }
                "anisotropy" => {
                    o.anisotropy = match value.as_str() {
                        "off" => 0,
                        v => v
                            .parse()
                            .ok()
                            .filter(|n| ANISOTROPY.contains(n))
                            .ok_or_else(|| format!("anisotropy is off, 2, 4, 8 or 16, not {value}"))?,
                    }
                }
                "dlss_preset" => {
                    o.dlss_preset = match value.as_str() {
                        "default" => None,
                        v if v.len() == 1 && DLSS_PRESETS.contains(&v.chars().next()) => v.chars().next(),
                        _ => return Err(format!("dlss_preset is default, k or m, not {value}")),
                    }
                }
                "pad_symbols" => {
                    o.pad_symbols = match value.as_str() {
                        "auto" => PadSymbols::Auto,
                        "xbox" => PadSymbols::Xbox,
                        "playstation" => PadSymbols::PlayStation,
                        _ => return Err(format!("pad_symbols is auto, xbox or playstation, not {value}")),
                    }
                }
                "adaptive_triggers" => o.adaptive_triggers = on_off("adaptive_triggers", &value)?,
                "haptics" => o.haptics = on_off("haptics", &value)?,
                "vibration_follows_input" => o.vibration_follows_input = on_off("vibration_follows_input", &value)?,
                "swap_face_buttons" => o.swap_face_buttons = on_off("swap_face_buttons", &value)?,
                "stick_curve" => {
                    o.stick_curve = match value.as_str() {
                        "default" => StickCurve::Default,
                        "smooth" => StickCurve::Smooth,
                        "smooth_aim" => StickCurve::SmoothAim,
                        _ => return Err(format!("stick_curve is default, smooth or smooth_aim, not {value}")),
                    }
                }
                "touchpad" => {
                    o.touchpad = match value.as_str() {
                        "on" => Touchpad::On,
                        "map" => Touchpad::Map,
                        "split" => Touchpad::Split,
                        "off" => Touchpad::Off,
                        _ => return Err(format!("touchpad is on, map, split or off, not {value}")),
                    }
                }
                "audio_threads" => o.audio_threads = on_off("audio_threads", &value)?,
                "mods" => o.mods = on_off("mods", &value)?,
                "performance_panel" => o.performance_panel = on_off("performance_panel", &value)?,
                "priority" => {
                    o.priority = match value.as_str() {
                        "normal" => Priority::Normal,
                        "high" => Priority::High,
                        _ => return Err(format!("priority is normal or high, not {value}")),
                    }
                }
                "after_launch" => {
                    o.after_launch = match value.as_str() {
                        "minimize" => AfterLaunch::Minimize,
                        "close" => AfterLaunch::Close,
                        "keep" => AfterLaunch::Keep,
                        _ => return Err(format!("after_launch is minimize, close or keep, not {value}")),
                    }
                }
                "language" => {
                    o.language = match value.as_str() {
                        "auto" => Language::Auto,
                        "en" => Language::English,
                        "pt-br" | "pt" => Language::Portuguese,
                        _ => return Err(format!("language is auto, en or pt-br, not {value}")),
                    }
                }
                "check_updates" => o.check_updates = on_off("check_updates", &value)?,
                "update_mods" => o.update_mods = on_off("update_mods", &value)?,
                // A key of another version of the launcher: its line is kept as it is.
                _ => {}
            }
        }
        // Off wins: an earlier launcher turned off over a file that said minimum keeps that line.
        o.ray_tracing = match (traced, minimum) {
            (false, _) => RayTracing::Off,
            (true, true) => RayTracing::GameMinimum,
            (true, false) => RayTracing::On,
        };
        Ok(o)
    }

    /// Each key with its value as the file writes it.
    pub fn entries(&self) -> Vec<(&'static str, String)> {
        vec![
            ("game_dir", self.game_dir.clone()),
            ("console", if self.series_s { "series-s" } else { "series-x" }.to_owned()),
            ("frame_rate", self.frame_rate.to_string()),
            ("resolution", self.resolution.clone().unwrap_or_else(|| "default".to_owned())),
            ("stream_budget", self.stream_budget.map_or_else(|| "default".to_owned(), |mb| mb.to_string())),
            ("licenses", licenses_value(&self.licenses)),
            ("intro", if self.intro { "play" } else { "skip" }.to_owned()),
            ("mouse_keyboard", if self.mouse_keyboard { "on" } else { "off" }.to_owned()),
            ("frame_generation", if self.frame_generation { "on" } else { "off" }.to_owned()),
            ("fast_math", ["off", "on", "max"][usize::from(self.fast_math.min(2))].to_owned()),
            ("fullscreen", if self.fullscreen { "on" } else { "off" }.to_owned()),
            // On for the minimum too, which the card traces: what an earlier launcher reads.
            ("ray_tracing", on(self.ray_tracing != RayTracing::Off)),
            ("ray_tracing_detail", if self.ray_tracing == RayTracing::GameMinimum { "minimum" } else { "full" }.to_owned()),
            ("ray_tracing_kept", ray_tracing_kept_value(&self.ray_tracing_kept)),
            ("amd_compatibility", if self.amd_compatibility { "on" } else { "off" }.to_owned()),
            (
                "shader_wait",
                match self.shader_wait {
                    // `all`, as earlier versions wrote it: a launcher taken back to one of them
                    // reads it (they refuse `auto` and would not open).
                    ShaderWait::Auto => "all",
                    ShaderWait::Every => "every",
                    ShaderWait::Needed => "needed",
                }
                .to_owned(),
            ),
            ("record_priority", on(self.record_priority)),
            ("recording_threads", if self.recording_threads_auto { "auto" } else { "default" }.to_owned()),
            ("vsync", on(self.vsync)),
            ("vrr", on(self.vrr)),
            ("trigger_strength", ["strong", "medium", "weak"][usize::from(self.trigger_strength.min(2))].to_owned()),
            (
                "mip_bias",
                match self.mip_bias {
                    MipBias::Off => "off",
                    MipBias::Soft => "soft",
                    MipBias::Auto => "auto",
                }
                .to_owned(),
            ),
            ("anisotropy", if self.anisotropy == 0 { "off".to_owned() } else { self.anisotropy.to_string() }),
            ("dlss_preset", self.dlss_preset.map_or_else(|| "default".to_owned(), |p| p.to_string())),
            (
                "pad_symbols",
                match self.pad_symbols {
                    PadSymbols::Auto => "auto",
                    PadSymbols::Xbox => "xbox",
                    PadSymbols::PlayStation => "playstation",
                }
                .to_owned(),
            ),
            ("adaptive_triggers", on(self.adaptive_triggers)),
            ("haptics", on(self.haptics)),
            (
                "touchpad",
                match self.touchpad {
                    Touchpad::On => "on",
                    Touchpad::Map => "map",
                    Touchpad::Split => "split",
                    Touchpad::Off => "off",
                }
                .to_owned(),
            ),
            ("vibration_follows_input", on(self.vibration_follows_input)),
            ("swap_face_buttons", on(self.swap_face_buttons)),
            (
                "stick_curve",
                match self.stick_curve {
                    StickCurve::Default => "default",
                    StickCurve::Smooth => "smooth",
                    StickCurve::SmoothAim => "smooth_aim",
                }
                .to_owned(),
            ),
            ("audio_threads", on(self.audio_threads)),
            ("mods", on(self.mods)),
            ("performance_panel", on(self.performance_panel)),
            (
                "priority",
                match self.priority {
                    Priority::Normal => "normal",
                    Priority::High => "high",
                }
                .to_owned(),
            ),
            (
                "after_launch",
                match self.after_launch {
                    AfterLaunch::Minimize => "minimize",
                    AfterLaunch::Close => "close",
                    AfterLaunch::Keep => "keep",
                }
                .to_owned(),
            ),
            (
                "language",
                match self.language {
                    Language::Auto => "auto",
                    Language::English => "en",
                    Language::Portuguese => "pt-br",
                }
                .to_owned(),
            ),
            ("check_updates", on(self.check_updates)),
            ("update_mods", on(self.update_mods)),
            ("extra_args", self.extra_args.clone()),
        ]
    }

    /// `text` (the template where empty) with every key set to this value.
    pub fn write_into(&self, text: &str) -> String {
        let mut text = if text.trim().is_empty() { TEMPLATE.to_owned() } else { text.to_owned() };
        for (key, value) in self.entries() {
            text = set(&text, key, &value);
        }
        text
    }

    /// The store ids of the add-ons owned, as `WHISKEY_OWNED` takes them.
    pub fn owned_ids(&self) -> Vec<&'static str> {
        ADDONS.iter().filter(|(name, _, _)| self.licenses.iter().any(|l| l == name)).map(|&(_, id, _)| id).collect()
    }
}

/// A switch's value as the file writes it.
fn on(yes: bool) -> String {
    if yes { "on" } else { "off" }.to_owned()
}

/// A switch's value read: on or off.
fn on_off(key: &str, value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{key} is on or off, not {value}")),
    }
}

/// The names a `licenses` value says are owned: none, all, or names separated by commas.
fn licenses(value: &str) -> Result<Vec<String>, String> {
    let names: Vec<String> = match value {
        "none" | "" => Vec::new(),
        "all" => ADDONS.iter().map(|(n, _, _)| (*n).to_owned()).collect(),
        _ => value.split(',').map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).collect(),
    };
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if !ADDONS.iter().any(|(name, _, _)| *name == n) {
            let known: Vec<&str> = ADDONS.iter().map(|(n, _, _)| *n).collect();
            return Err(format!("licenses is none, all, or names of {} separated by commas, not {value}", known.join(", ")));
        }
        if !out.contains(&n) {
            out.push(n);
        }
    }
    Ok(out)
}

/// The game's ray-tracing settings a `ray_tracing_kept` value holds: none, or `key:value`
/// separated by commas, each value as the game's settings file writes it. A pair this version does
/// not know (a key or a choice a later version's table has) is left out, and its key put back as
/// the game's own, rather than the file refused: the launcher writes this line, not the player,
/// and one taken back a version must still open it.
fn ray_tracing_kept(value: &str) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = Vec::new();
    if value == "none" {
        return out;
    }
    for pair in value.split(',') {
        let Some((key, v)) = pair.split_once(':') else { continue };
        let Some(key) = crate::system::RAY_TRACING_FIELDS.into_iter().find(|k| *k == key.trim()) else { continue };
        let Some(v) = crate::system::title_choice(key, v.trim()) else { continue };
        // The last of a key twice, as the reader of a settings file takes it.
        out.retain(|(k, _)| *k != key);
        out.push((key, v));
    }
    out
}

fn ray_tracing_kept_value(kept: &[(&str, &str)]) -> String {
    if kept.is_empty() { "none".to_owned() } else { kept.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(", ") }
}

fn licenses_value(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else if ADDONS.iter().all(|(n, _, _)| names.iter().any(|m| m == n)) {
        "all".to_owned()
    } else {
        names.join(", ")
    }
}

/// `text` with `key = value` in place of the key's line (its last, as the reader takes the last),
/// every other line kept; a key the text does not have goes at its end.
pub fn set(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.trim_start_matches('\u{feff}').lines().map(str::to_owned).collect();
    let is_key = |line: &str| {
        let t = line.trim_start();
        !t.starts_with([';', '#']) && t.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
    };
    match lines.iter().rposition(|l| is_key(l)) {
        Some(at) => lines[at] = format!("{key} = {value}"),
        None => lines.push(format!("{key} = {value}")),
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_reads_as_the_defaults() {
        assert_eq!(Options::parse(TEMPLATE), Ok(Options::default()));
    }

    /// The file the layer's own package came with, as its scripts read it.
    #[test]
    fn the_layers_own_file_is_read() {
        let file = "; comment\r\ngame_dir = D:\\Games\\Title; v2 #1\r\nframe_rate = 30 ; a cap\r\nresolution = 1920X1080\r\n\
                    stream_budget = 2000\r\nlicenses = vcp, ultimate, vcp\r\n";
        let o = Options::parse(file).unwrap();
        assert_eq!(o.game_dir, "D:\\Games\\Title; v2 #1", "a folder's name keeps its ; and #");
        assert_eq!(o.frame_rate, 30);
        assert_eq!(o.resolution.as_deref(), Some("1920x1080"));
        assert_eq!(o.stream_budget, Some(2000));
        assert_eq!(o.licenses, ["vcp", "ultimate"]);
        assert_eq!(o.owned_ids(), ["9PN4LLBR8RCH", "9PLVSSH8849X"]);
        assert!(!o.series_s && !o.intro && o.mouse_keyboard, "keys left out keep their defaults");
    }

    #[test]
    fn the_ultrawide_sizes_are_taken() {
        for size in ["5120x1440", "3840x1600", "3440x1440", "2560x1080"] {
            let o = Options::parse(&format!("resolution = {size}")).unwrap();
            assert_eq!(o.resolution.as_deref(), Some(size));
        }
    }

    #[test]
    fn values_the_layer_does_not_take_are_refused() {
        for bad in [
            "frame_rate = 45",
            "resolution = 800x600",
            "stream_budget = 0",
            "stream_budget = lots",
            "licenses = everything",
            "console = series-z",
            "intro = maybe",
            "mouse_keyboard = yes",
            "anisotropy = 3",
            "dlss_preset = z",
            "shader_wait = some",
            "audio_threads = 1",
            "language = klingon",
            "ray_tracing = minimum",
            "ray_tracing_detail = low",
            "frame_rate",
        ] {
            assert!(Options::parse(bad).is_err(), "{bad}");
        }
    }

    /// Earlier versions wrote `all` for the layer's own choice (they passed nothing for it): read
    /// as that, and written back as `auto`, so a player's starts stay as they were.
    #[test]
    fn the_old_all_is_the_automatic_wait_it_always_was() {
        let o = Options::parse("shader_wait = all\n").unwrap();
        assert_eq!(o.shader_wait, ShaderWait::Auto);
        // Written as earlier versions wrote it, so that one taken back to still opens.
        assert!(o.write_into("shader_wait = auto\n").contains("shader_wait = all\n"));
        assert_eq!(Options::parse("shader_wait = auto").unwrap().shader_wait, ShaderWait::Auto);
        for every in ["every", "all_starts", "Every"] {
            assert_eq!(Options::parse(&format!("shader_wait = {every}")).unwrap().shader_wait, ShaderWait::Every, "{every}");
        }
        assert_eq!(Options::parse("shader_wait = needed").unwrap().shader_wait, ShaderWait::Needed);
    }

    /// An earlier version's file reads as it always did, and one written with the game's minimum
    /// still says `ray_tracing = on`, the only values an earlier launcher takes there (its parser
    /// refuses others, and keeps the new keys' lines as another version's).
    #[test]
    fn ray_tracing_reads_as_before_and_the_minimum_opens_in_an_earlier_launcher() {
        assert_eq!(Options::parse("ray_tracing = on\n").unwrap().ray_tracing, RayTracing::On);
        assert_eq!(Options::parse("ray_tracing = off\n").unwrap().ray_tracing, RayTracing::Off);
        assert_eq!(Options::parse("").unwrap().ray_tracing, RayTracing::On);
        let minimum = Options::parse("ray_tracing_detail = minimum\nray_tracing = on\n").unwrap();
        assert_eq!(minimum.ray_tracing, RayTracing::GameMinimum, "either order");
        assert_eq!(
            Options::parse("ray_tracing = off\nray_tracing_detail = minimum\n").unwrap().ray_tracing,
            RayTracing::Off,
            "an earlier launcher turned it off over a minimum: off"
        );
        for (rt, host, detail) in
            [(RayTracing::On, "on", "full"), (RayTracing::GameMinimum, "on", "minimum"), (RayTracing::Off, "off", "full")]
        {
            let o = Options { ray_tracing: rt, ..Options::default() };
            let text = o.write_into("");
            assert!(text.contains(&format!("\nray_tracing = {host}\n")), "{rt:?}");
            assert!(text.contains(&format!("\nray_tracing_detail = {detail}\n")), "{rt:?}");
            assert_eq!(Options::parse(&text).unwrap().ray_tracing, rt);
        }
        // An earlier version's file gains the new keys at its end when written, its lines kept.
        let old = "; mine\nray_tracing = off\n";
        let written = Options::parse(old).unwrap().write_into(old);
        assert!(written.starts_with("; mine\nray_tracing = off\n") && written.contains("\nray_tracing_detail = full\n"));
    }

    /// What the launcher keeps of the game's five ray-tracing settings is read as the game's
    /// settings file takes it, each value written as that file writes it.
    #[test]
    fn the_kept_ray_tracing_settings_are_read_as_the_games_file_takes_them() {
        let o = Options::parse("ray_tracing_kept = bvh_quality:HIGH, rt_lod_light_shadows:1, rt_local_shadows:default, bvh_quality:ultra\n").unwrap();
        assert_eq!(o.ray_tracing_kept, [("rt_lod_light_shadows", "on"), ("rt_local_shadows", "default"), ("bvh_quality", "ultra")]);
        assert_eq!(Options::parse("ray_tracing_kept = none").unwrap().ray_tracing_kept, []);
        assert!(o.write_into("").contains("\nray_tracing_kept = rt_lod_light_shadows:on, rt_local_shadows:default, bvh_quality:ultra\n"));
        // What a later version's table may have, this one leaves out: the file still opens.
        let later = Options::parse("ray_tracing_kept = bvh_quality:extreme, rt_new_shadows:low, rt_local_shadows, rt_dynamic_shadows:on\n");
        assert_eq!(later.unwrap().ray_tracing_kept, [("rt_dynamic_shadows", "on")]);
    }

    /// A key this version does not know (another version's) is left alone, its line kept.
    #[test]
    fn a_key_of_another_version_is_kept() {
        let file = "frame_rate = 30\nsomething_new = 7\n";
        let o = Options::parse(file).unwrap();
        assert_eq!(o.frame_rate, 30);
        assert!(o.write_into(file).contains("\nsomething_new = 7\n"));
    }

    #[test]
    fn the_games_own_arguments_are_kept_as_written() {
        let o = Options::parse("extra_args = -foo \"a b\" ; not a comment\n").unwrap();
        assert_eq!(o.extra_args, "-foo \"a b\" ; not a comment");
        assert_eq!(Options::parse(&o.write_into("")), Ok(o));
    }

    #[test]
    fn written_options_are_read_back_with_the_comments_kept() {
        let o = Options {
            game_dir: "C:\\Users\\someone\\Downloads\\title".to_owned(),
            frame_rate: 30,
            resolution: Some("1920x1080".to_owned()),
            stream_budget: Some(3000),
            licenses: vec!["vcp".to_owned()],
            series_s: true,
            intro: true,
            mouse_keyboard: false,
            frame_generation: true,
            fast_math: 2,
            fullscreen: false,
            ray_tracing: RayTracing::GameMinimum,
            ray_tracing_kept: vec![("bvh_quality", "high"), ("rt_dynamic_shadows", "default")],
            amd_compatibility: false,
            shader_wait: ShaderWait::Every,
            record_priority: true,
            recording_threads_auto: true,
            vsync: true,
            vrr: true,
            trigger_strength: 2,
            mip_bias: MipBias::Auto,
            anisotropy: 16,
            dlss_preset: Some('k'),
            pad_symbols: PadSymbols::PlayStation,
            adaptive_triggers: false,
            haptics: false,
            touchpad: Touchpad::Split,
            vibration_follows_input: false,
            swap_face_buttons: true,
            stick_curve: StickCurve::SmoothAim,
            audio_threads: true,
            mods: false,
            performance_panel: true,
            priority: Priority::High,
            after_launch: AfterLaunch::Close,
            language: Language::Portuguese,
            check_updates: false,
            update_mods: false,
            extra_args: "-benchmark".to_owned(),
        };
        let text = o.write_into("");
        assert_eq!(Options::parse(&text), Ok(o.clone()));
        assert!(text.starts_with("; What the launcher starts the game with"));
        assert_eq!(text.matches("frame_rate =").count(), 1);
        let all = Options { licenses: vec!["ultimate".to_owned(), "vcp".to_owned()], ..o };
        assert!(all.write_into("").contains("\nlicenses = all\n"));
    }

    /// The cap shown and started with is the last one chosen, in the launcher or in the game's
    /// menu (F10), which both write the game's settings; 50 holds while the game is set to 60.
    #[test]
    fn the_last_cap_chosen_either_way_is_the_one() {
        assert_eq!(frame_rate_now(60, None), 60, "nothing in the game's settings yet");
        assert_eq!(frame_rate_now(60, Some("40")), 40, "F10 chose 40");
        assert_eq!(frame_rate_now(30, Some("60")), 60);
        assert_eq!(frame_rate_now(50, Some("60")), 50, "the launcher's 50 is the game at 60");
        assert_eq!(frame_rate_now(50, Some("30")), 30, "F10 chose 30 over it");
        assert_eq!(frame_rate_now(40, Some("default")), 40, "the game's own value: the launcher's");
        assert_eq!(frame_rate_now(40, Some("45")), 40, "no step of the game's");
    }

    #[test]
    fn a_key_replaces_its_line_or_goes_at_the_end() {
        let text = "a = 1\n; frame_rate = 40\nframe_rate = 60\n";
        assert_eq!(set(text, "frame_rate", "30"), "a = 1\n; frame_rate = 40\nframe_rate = 30\n");
        assert_eq!(set("a = 1", "intro", "play"), "a = 1\nintro = play\n");
    }
}
