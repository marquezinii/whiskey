//! The title's graphics settings the layer offers the player (the
//! settings file and the menu over the game, `whiskey_hle::settings`):
//! where each lies in the title's settings block, its type, the values
//! offered, and when a change reaches the picture.
//!
//! The block (0x6F8 bytes) is the one `frame_settings_mgr_apply` takes
//! and makes current: a profile part at +0x10 and the system part at
//! +0x450, whose graphics part is at +0x460, its advanced graphics part
//! at +0x4E0 and its video part at +0x628. Offsets here are of the
//! block, as read in the title's code.

/// The size of a settings block.
pub const BLOCK_SIZE: usize = 0x6F8;

/// How a field is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One byte, 0 or 1.
    Bool,
    U32,
    I32,
    F32,
}

/// What an option sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A field of the title's settings block, at this offset.
    Field { at: usize, kind: Kind },
    /// The render size while an upscaler of ours answers the title's, as
    /// a part of the output size (`apps/whiskey` `fsr_render_size`).
    UpscalerScale,
    /// The driver's low latency mode (`whiskey_gpu::reflex`): 0 off, 1 on,
    /// 2 on with boost.
    Reflex,
    /// What answers the title's upscaler (`whiskey_gpu::dlss`): 0 the
    /// title's own, 1 DLSS, 2 FSR.
    Upscaler,
    /// The upscaled picture's sharpening (`whiskey_gpu::sharpen`): 0 off
    /// to 1.
    Sharpening,
    /// The pictures frame generation makes to each of the title's frames
    /// (`whiskey_gpu::dlssfg`): 0 none, 1 to 3.
    FrameGeneration,
    /// What generates them (`whiskey_gpu::dlssfg`): 1 DLSS, 2 FSR.
    FrameGenerator,
    /// The levels below the title's choice every streamed texture is asked
    /// for (`whiskey_gpu::cardmem` `ask_texture_drop`): 0 to 2.
    TextureDetail,
    /// A size, two u32 fields of the title's settings block: the width at
    /// `width_at`, the height at `height_at`. Its choices' values are
    /// [`size`]'s.
    OutputSize { width_at: usize, height_at: usize },
    /// The language of the menu over the game (`whiskey_hle::settings`):
    /// 0 English, 1 Portuguese. Its default is the launcher's, which it
    /// passes as `WHISKEY_LANGUAGE` (not a variable that wins over the
    /// file: the menu changes it while the game runs).
    Language,
}

impl Target {
    /// The text of what the layer does with one of its own options left
    /// at default; `None` for a field of the title's, whose default is the
    /// title's value.
    pub const fn layer_default(self) -> Option<&'static str> {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => None,
            Target::Upscaler => Some("DLSS where the card has it, else FSR"),
            Target::UpscalerScale => Some("performance"),
            Target::Sharpening => Some("off"),
            Target::Reflex => Some("on"),
            Target::FrameGeneration => Some("off"),
            Target::FrameGenerator => Some("DLSS where the card has it, else FSR"),
            Target::TextureDetail => Some("full"),
            Target::Language => Some("launcher's"),
        }
    }

    /// [`Target::layer_default`] in Portuguese.
    pub const fn layer_default_portuguese(self) -> Option<&'static str> {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => None,
            Target::Upscaler | Target::FrameGenerator => Some("DLSS ou FSR"),
            Target::UpscalerScale => Some("desempenho"),
            Target::Sharpening => Some("desligado"),
            Target::Reflex => Some("ligado"),
            Target::FrameGeneration => Some("desligado"),
            Target::TextureDetail => Some("completo"),
            Target::Language => Some("do launcher"),
        }
    }

    /// Whether it sets fields of the title's settings block (else it is one
    /// of the layer's own options).
    pub const fn in_block(self) -> bool {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => true,
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::Language => false,
        }
    }
}

/// A size as one number, a [`Choice`]'s value for [`Target::OutputSize`]:
/// width x 65536 + height. Both sides are below 65536, so the number is
/// below 2^32 and an f64 holds it exactly; [`size_of`] gives the two back.
pub const fn size(width: u32, height: u32) -> f64 {
    (width as u64 * 65536 + height as u64) as f64
}

/// The width and the height of a number made by [`size`].
pub fn size_of(v: f64) -> (u32, u32) {
    let n = v as u64;
    ((n >> 16) as u32, (n & 0xFFFF) as u32)
}

/// When a changed value reaches the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// While it runs: the title does not list the field among those
    /// whose change needs a restart (`frame_settings_needs_restart_cmp`),
    /// and the change goes the way the title's own changes go (its
    /// settings manager's set, then its commit at the manager's update).
    Now,
    /// While it runs, by the title's frame reset: the title lists the
    /// field among those whose change it keeps apart
    /// (`frame_settings_needs_restart_cmp`). Its settings manager's set
    /// puts such a change into its restart-pending block and asks for a
    /// frame reset; at the next frame boundary the render thread commits
    /// the block, gives the alias pool back, runs the 48 callbacks that
    /// make the targets, pools and passes again from the current
    /// settings, and builds the pool anew (the frame reset).
    /// The change goes to the same set as one that takes
    /// effect at once.
    Reset,
    /// At the next start, for the reason given: the field's only reader
    /// runs once. An option declared so is given at the launch alone
    /// ([`Setting::at_launch`]).
    Start(&'static str),
}

/// The page of the menu and the section of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Fields whose effect was read in the title's code, and the layer's
    /// own option.
    Picture,
    /// Fields the title reads whose effect on this host is not known.
    Untested,
}

/// One value offered: its text in the file and the menu, and the number
/// stored (as the field's kind; for one of the layer's own options, as its
/// [`Target`] says).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub text: &'static str,
    pub value: f64,
}

/// One option: of the file and the menu, or given at the launch alone
/// ([`Setting::at_launch`]).
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// The file's key (ours, not the title's); the option's name in the log.
    pub key: &'static str,
    pub page: Page,
    pub label: &'static str,
    /// What it does, in one line.
    pub about: &'static str,
    pub target: Target,
    pub choices: &'static [Choice],
    pub when: When,
    /// An environment variable that sets the same thing and wins over
    /// the file.
    pub env: Option<&'static str>,
}

impl Setting {
    /// Whether the option is given at the launch alone, by its environment
    /// variable: one the title takes only at its start ([`When::Start`]).
    /// It is in neither the file nor the menu, where a choice would do
    /// nothing until the game is started again; what starts the game names
    /// it.
    pub const fn at_launch(&self) -> bool {
        matches!(self.when, When::Start(_))
    }
}

/// An option given at the launch alone has a variable to be given by.
const _: () = {
    let mut i = 0;
    while i < SETTINGS.len() {
        assert!(!SETTINGS[i].at_launch() || SETTINGS[i].env.is_some());
        i += 1;
    }
};

const fn c(text: &'static str, value: f64) -> Choice {
    Choice { text, value }
}

const SWITCH: &[Choice] = &[c("off", 0.0), c("on", 1.0)];
/// The title's quality levels (its enum table 0x146D70D18 also has
/// Custom 4 and Special 5, which are not offered).
const QUALITY: &[Choice] = &[c("low", 0.0), c("medium", 1.0), c("high", 2.0), c("ultra", 3.0)];

const fn field(at: usize, kind: Kind) -> Target {
    Target::Field { at, kind }
}

const fn untested(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    at: usize,
    kind: Kind,
    choices: &'static [Choice],
    when: When,
) -> Setting {
    Setting { key, page: Page::Untested, label, about, target: field(at, kind), choices, when, env: None }
}

/// Every option: those of the file and the menu in their order there, and
/// the one given at the launch alone. Left out of the
/// title's graphics, advanced graphics and video parts: what the layer's
/// presentation decides on this host (adapter and output, the other
/// resolutions, refresh rate, the window, triple buffering) and the HDR
/// fields (the layer's swap chain is not an HDR one).
pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "resolution",
        page: Page::Picture,
        label: "Resolution",
        about: "Output size the title renders at: its window, its back buffers and the targets sized from the output (the render size is a part of it).",
        // video.resolutionFullscreen: frame_settings_fill_device_cfg copies
        // it into the device config and takes the mode of that size from
        // the title's own fixed list (the first five sizes; one not in it
        // becomes a listed one there, while the frame resets take the
        // setting as it is). rdev_init makes the window and the back
        // buffers at the config's size, once; nothing makes the back
        // buffers again for a changed size. The wide ones (21:9 and 32:9)
        // are put in the list in place of 1664x936 for their run
        // (`hooks::Capacities::display_modes`).
        target: Target::OutputSize { width_at: 0x654, height_at: 0x658 },
        choices: &[
            c("3840x2160", size(3840, 2160)),
            c("2560x1440", size(2560, 1440)),
            c("1920x1080", size(1920, 1080)),
            c("1664x936", size(1664, 936)),
            c("1280x720", size(1280, 720)),
            c("5120x1440", size(5120, 1440)),
            c("3840x1600", size(3840, 1600)),
            c("3440x1440", size(3440, 1440)),
            c("2560x1080", size(2560, 1080)),
        ],
        when: When::Start("the title makes its window and back buffers at this size once, at start"),
        env: Some("WHISKEY_RESOLUTION"),
    },
    Setting {
        key: "language",
        page: Page::Picture,
        label: "Language / Idioma",
        about: "The language of this menu: English or Portuguese (Brazil). Its default is the launcher's.",
        target: Target::Language,
        choices: &[c("en", 0.0), c("pt-br", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "frame_rate",
        page: Page::Picture,
        label: "Frame-rate cap",
        about: "Frames a second the title aims for: the frame interval it asks for and the least step of its game clock.",
        // video.frameRateLimit: frame_settings_apply_display_q makes the
        // target interval and the game timer's least step from it at
        // every apply.
        target: field(0x660, Kind::U32),
        choices: &[c("30", 30.0), c("40", 40.0), c("60", 60.0)],
        when: When::Now,
        env: Some("WHISKEY_FRAME_RATE"),
    },
    Setting {
        key: "upscaler",
        page: Page::Picture,
        label: "Upscaler",
        about: "What upscales the picture: NVIDIA DLSS, or AMD FSR (FSR 4 on the AMD cards that have it, else FSR 3.1), in place of the title's own, which renders at two thirds of the output size (off).",
        target: Target::Upscaler,
        choices: &[c("off", 0.0), c("dlss", 1.0), c("fsr", 2.0)],
        when: When::Reset,
        env: Some("WHISKEY_UPSCALER"),
    },
    Setting {
        key: "upscaler_mode",
        page: Page::Picture,
        label: "Upscaler mode",
        about: "Render size while DLSS or FSR upscales, each side as a part of the output's: native 1 (DLAA under DLSS, FSR's native anti-aliasing), quality 0.667, balanced 0.58, performance 0.5, ultra performance 0.333, to the nearest multiple of 16 pixels. Native costs the card the most, and memory for targets of the output's size.",
        target: Target::UpscalerScale,
        // Native: `whiskey_gpu::dlss` asks DLSS for DLAA at a ratio of 1. No ultra quality
        // (0.77): DLSS would be asked for its quality mode at a size past that mode's.
        choices: &[
            c("native", 1.0),
            c("quality", 2.0 / 3.0),
            c("balanced", 0.58),
            c("performance", 0.5),
            c("ultra performance", 1.0 / 3.0),
        ],
        when: When::Reset,
        env: Some("WHISKEY_UPSCALER_SCALE"),
    },
    Setting {
        key: "upscaler_sharpening",
        page: Page::Picture,
        label: "Upscaler sharpening",
        about: "Sharpening of the upscaled picture: FSR's own under FSR, NVIDIA Image Scaling's under DLSS, none with the title's own upscaler. The title's own sharpening never runs with an upscaler.",
        target: Target::Sharpening,
        choices: &[
            c("off", 0.0),
            c("0.1", 0.1),
            c("0.2", 0.2),
            c("0.3", 0.3),
            c("0.4", 0.4),
            c("0.5", 0.5),
            c("0.6", 0.6),
            c("0.7", 0.7),
            c("0.8", 0.8),
            c("0.9", 0.9),
            c("1", 1.0),
        ],
        when: When::Now,
        env: Some("WHISKEY_SHARPENING"),
    },
    Setting {
        key: "frame_generation",
        page: Page::Picture,
        label: "Frame generation",
        about: "Pictures generated between the title's frames: one, two or three to each (2x to 4x; FSR makes one). Needs DLSS or FSR upscaling.",
        target: Target::FrameGeneration,
        choices: &[c("off", 0.0), c("2x", 1.0), c("3x", 2.0), c("4x", 3.0)],
        when: When::Now,
        env: Some("WHISKEY_FRAME_GENERATION"),
    },
    Setting {
        key: "frame_generator",
        page: Page::Picture,
        label: "Frame generator",
        about: "What generates the pictures between the title's frames: NVIDIA DLSS frame generation (through NVIDIA Streamline, which shows and paces them; RTX 40 and 50 cards) or AMD FSR's (any card; shown by the layer). Either works with either upscaler.",
        target: Target::FrameGenerator,
        choices: &[c("dlss", 1.0), c("fsr", 2.0)],
        when: When::Now,
        env: Some("WHISKEY_FRAME_GENERATOR"),
    },
    Setting {
        key: "reflex",
        page: Page::Picture,
        label: "NVIDIA Reflex",
        about: "The driver starts each frame's game tick as late as the card can take the frame, so what the pad does shows sooner. Boost also holds the card at its highest clock. NVIDIA cards.",
        target: Target::Reflex,
        choices: &[c("off", 0.0), c("on", 1.0), c("boost", 2.0)],
        when: When::Now,
        env: Some("WHISKEY_REFLEX"),
    },
    Setting {
        key: "texture_detail",
        page: Page::Picture,
        label: "Texture detail",
        about: "Streamed textures one or two levels coarser than the title asks for, at every distance: each level down takes about three quarters off the nearest textures' memory on the card. For a card whose memory fills (the VRAM row of the panel, F9).",
        target: Target::TextureDetail,
        choices: &[c("full", 0.0), c("1 level down", 1.0), c("2 levels down", 2.0)],
        when: When::Now,
        env: Some("WHISKEY_TEXTURE_DETAIL"),
    },
    Setting {
        key: "scaling_mode",
        page: Page::Picture,
        label: "Render scale (title's)",
        about: "The title's own render size as a part of the output size; while DLSS or FSR upscales its size is used instead.",
        // advancedGraphics.scalingMode: frame_render_ratio_by_mode_q.
        target: field(0x594, Kind::I32),
        choices: &[
            c("1/1", 0.0),
            c("1/2", 1.0),
            c("2/3", 2.0),
            c("3/4", 3.0),
            c("4/5", 4.0),
            c("5/6", 5.0),
            c("7/8", 6.0),
            c("9/10", 7.0),
            c("11/12", 8.0),
            c("14/15", 9.0),
            c("29/30", 10.0),
        ],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "taa",
        page: Page::Picture,
        label: "Temporal anti-aliasing",
        about: "The title's temporal anti-aliasing: 0 turns it off, above 0 on (1 is the title's default).",
        // graphics.taa: frame_settings_apply_sharpen_taa_fsr (> 0, == 1).
        target: field(0x4CC, Kind::I32),
        choices: &[c("0", 0.0), c("1", 1.0), c("2", 2.0)],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur",
        page: Page::Picture,
        label: "Motion blur",
        about: "The title's motion blur.",
        // advancedGraphics.motionBlur: frame_settings_apply_motion_blur.
        target: field(0x56C, Kind::Bool),
        choices: SWITCH,
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur_limit",
        page: Page::Picture,
        label: "Motion blur limit",
        about: "Longest blur, the limit of the motion blur's length (the title's default is 16).",
        // advancedGraphics.motionBlurLimit: read every frame by
        // frame_settings_apply_motion_blur.
        target: field(0x570, Kind::F32),
        choices: &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "motion_blur_scale",
        page: Page::Picture,
        label: "Motion blur scale",
        about: "Strength of the motion blur, a factor on its length (the title's default is 1).",
        target: field(0x574, Kind::F32),
        choices: &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "gamma",
        page: Page::Picture,
        label: "Gamma",
        about: "The picture's gamma, 2.4 at the title's default of 15 (gamma x 0.0533 + 1.6).",
        // graphics.gamma: frame_render_settings_init_q at the renderer's
        // start, and frame_settings_listener_gamma_q, a listener of the
        // settings manager's, at every apply that changes it.
        target: field(0x490, Kind::U32),
        choices: &[
            c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("5", 5.0), c("6", 6.0), c("7", 7.0),
            c("8", 8.0), c("9", 9.0), c("10", 10.0), c("11", 11.0), c("12", 12.0), c("13", 13.0), c("14", 14.0),
            c("15", 15.0), c("16", 16.0), c("17", 17.0), c("18", 18.0), c("19", 19.0), c("20", 20.0), c("21", 21.0),
            c("22", 22.0), c("23", 23.0), c("24", 24.0), c("25", 25.0), c("26", 26.0), c("27", 27.0), c("28", 28.0),
            c("29", 29.0), c("30", 30.0),
        ],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "sync_interval",
        page: Page::Picture,
        label: "Sync interval",
        about: "Display refreshes a frame; it sets the frame rate only while the frame-rate cap is 0.",
        // video.vSync: frame_settings_target_fps.
        target: field(0x664, Kind::U32),
        choices: &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)],
        when: When::Reset,
        env: None,
    },
    untested("desired_fps", "Desired frame rate", "A frame rate the title keeps beside the cap; no reader of it was found.", 0x49c, Kind::U32, &[c("30", 30.0), c("40", 40.0), c("60", 60.0)], When::Now),
    untested("directional_shadow_quality", "Sun shadow quality", "Quality of the sun's shadows.", 0x4a0, Kind::I32, QUALITY, When::Reset),
    untested("global_illumination_quality", "Global illumination quality", "Quality of the global illumination.", 0x4a8, Kind::I32, QUALITY, When::Reset),
    untested("graphics_quality_preset", "Graphics quality preset", "The title's graphics preset number; no reader of it was found.", 0x4ac, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("lighting_quality", "Lighting quality", "Quality of the lighting.", 0x4b4, Kind::I32, QUALITY, When::Now),
    untested("local_shadow_quality", "Local shadow quality", "Quality of the shadows of local lights.", 0x4b8, Kind::I32, QUALITY, When::Reset),
    untested("mirror_quality", "Mirror quality", "Quality of mirror reflections.", 0x4bc, Kind::I32, QUALITY, When::Reset),
    untested("particle_quality", "Particle quality", "Quality of particles.", 0x4c0, Kind::I32, QUALITY, When::Now),
    untested("reflection_quality", "Reflection quality", "Quality of reflections.", 0x4c4, Kind::I32, QUALITY, When::Reset),
    untested("subsurface_scatter_quality", "Subsurface scattering", "Quality of subsurface scattering (skin and the like).", 0x4c8, Kind::I32, QUALITY, When::Reset),
    untested("tessellation", "Tessellation", "Tessellation level.", 0x4d0, Kind::I32, QUALITY, When::Now),
    untested("texture_quality", "Texture quality", "Texture quality; no reader of it was found.", 0x4d4, Kind::I32, QUALITY, When::Now),
    untested("volumetrics_quality", "Volumetrics quality", "Quality of volumetric effects (fog, light shafts).", 0x4d8, Kind::I32, QUALITY, When::Now),
    untested("water_quality", "Water quality", "Quality of water.", 0x4dc, Kind::I32, QUALITY, When::Now),
    untested("async_compute_enabled", "Asynchronous compute", "Lets the title run work on its asynchronous compute queue.", 0x4f0, Kind::Bool, SWITCH, When::Now),
    untested("alpha_transmission", "Light through thin surfaces", "Quality of light through thin surfaces (leaves, cloth).", 0x4f4, Kind::I32, QUALITY, When::Now),
    untested("bvh_quality", "Ray-tracing structure quality", "Quality of the ray-tracing structures.", 0x4f8, Kind::I32, QUALITY, When::Now),
    untested("damage_models_enabled", "Damage models", "Damage models of vehicles and objects.", 0x4fc, Kind::Bool, SWITCH, When::Now),
    untested("decal_quality", "Decal quality", "Quality of decals.", 0x500, Kind::I32, QUALITY, When::Now),
    untested("decoration_resolution_shift", "Decoration texture shift", "Resolution of decoration textures, as a power-of-two shift down.", 0x504, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Reset),
    untested("deepsurface_quality", "Deep surface quality", "Quality of deep surfaces (snow, mud, sand that deforms).", 0x508, Kind::I32, QUALITY, When::Reset),
    untested("directional_screen_space_shadow_quality", "Sun screen-space shadows", "Quality of the sun's screen-space shadows.", 0x50c, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("fur_display_quality", "Fur display quality", "Quality of fur.", 0x514, Kind::I32, QUALITY, When::Now),
    untested("grass_lod", "Grass detail distance", "Distance scale of grass detail.", 0x518, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("hair_gpu_memory_budget", "Hair memory budget", "Memory budget of hair on the card.", 0x51c, Kind::I32, QUALITY, When::Now),
    untested("hair_simulation_quality", "Hair simulation quality", "Quality of the hair simulation.", 0x520, Kind::I32, QUALITY, When::Now),
    untested("lod_scale", "Object detail distance", "Distance scale of object detail.", 0x524, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_global", "Texture distance, all", "Texture detail distance scale, all textures.", 0x528, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_mat_high", "Texture distance, high mat.", "Texture detail distance scale, high-detail materials.", 0x52c, Kind::F32, &[c("0.0625", 0.0625), c("0.125", 0.125), c("0.1875", 0.1875), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("1", 1.0)], When::Now),
    untested("tex_lod_scale_mat_med", "Texture distance, medium mat.", "Texture detail distance scale, medium-detail materials.", 0x530, Kind::F32, &[c("0.125", 0.125), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("2", 2.0)], When::Now),
    untested("tex_lod_scale_mat_low", "Texture distance, low mat.", "Texture detail distance scale, low-detail materials.", 0x534, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_buildings", "Texture distance, buildings", "Texture detail distance scale, buildings.", 0x538, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_objects", "Texture distance, objects", "Texture detail distance scale, objects.", 0x53c, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_hd", "Texture distance, HD models", "Texture detail distance scale, high-detail models.", 0x540, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_orphan_hd", "Texture distance, lone HD", "Texture detail distance scale, high-detail models without a parent.", 0x544, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_lod", "Texture distance, distant", "Texture detail distance scale, distant models.", 0x548, Kind::F32, &[c("0.5", 0.5), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("8", 8.0)], When::Now),
    untested("tex_lod_scale_slod1", "Texture distance, far 1", "Texture detail distance scale, far models, level 1.", 0x54c, Kind::F32, &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("16", 16.0)], When::Now),
    untested("tex_lod_scale_slod2", "Texture distance, far 2", "Texture detail distance scale, far models, level 2.", 0x550, Kind::F32, &[c("2", 2.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("32", 32.0)], When::Now),
    untested("tex_lod_scale_slod3", "Texture distance, far 3", "Texture detail distance scale, far models, level 3.", 0x554, Kind::F32, &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("64", 64.0)], When::Now),
    untested("tex_lod_scale_slod4", "Texture distance, far 4", "Texture detail distance scale, far models, level 4.", 0x558, Kind::F32, &[c("8", 8.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("48", 48.0), c("64", 64.0), c("128", 128.0)], When::Now),
    untested("small_cull_threshold", "Small object cull size", "Size under which small objects are not drawn.", 0x55c, Kind::F32, &[c("0", 0.0), c("0.5", 0.5), c("1", 1.0), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("max_tex_upgrades_per_frame", "Texture upgrades a frame", "Texture detail upgrades the streamer makes a frame at most.", 0x560, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("5", 5.0), c("10", 10.0), c("20", 20.0), c("40", 40.0)], When::Now),
    untested("texture_streaming_quality", "Texture streaming quality", "Quality of texture streaming.", 0x564, Kind::I32, QUALITY, When::Now),
    untested("lens_flares_screen_res_div_exponent", "Lens flare resolution shift", "Resolution of lens flares, as a power-of-two division of the screen.", 0x568, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)], When::Now),
    untested("ped_max_texture_quality", "People texture limit", "Highest texture quality of people.", 0x57c, Kind::I32, QUALITY, When::Now),
    untested("ped_prop_max_texture_quality", "People props texture limit", "Highest texture quality of people's props.", 0x580, Kind::I32, QUALITY, When::Now),
    untested("pom_quality", "Parallax occlusion quality", "Quality of parallax occlusion mapping.", 0x584, Kind::I32, QUALITY, When::Now),
    untested("rt_directional_shadows", "Ray-traced sun shadows", "Ray-traced shadows of the sun.", 0x588, Kind::I32, QUALITY, When::Now),
    untested("rt_local_shadows", "Ray-traced local shadows", "Ray-traced shadows of local lights.", 0x58c, Kind::I32, QUALITY, When::Now),
    untested("rt_lod_light_shadows", "Ray-traced distant lights", "Ray-traced shadows of distant lights.", 0x590, Kind::Bool, SWITCH, When::Now),
    untested("rt_dynamic_shadows", "Ray-traced moving shadows", "Ray-traced shadows of moving objects.", 0x591, Kind::Bool, SWITCH, When::Now),
    untested("shadow_alpha_shadow_quality", "See-through shadow quality", "Quality of shadows of see-through surfaces.", 0x59c, Kind::I32, QUALITY, When::Now),
    untested("shadow_alpha_tinted_shadows", "Tinted see-through shadows", "Tinted shadows of see-through surfaces.", 0x5a0, Kind::Bool, SWITCH, When::Now),
    untested("shadow_grass_shadows", "Grass shadows", "Quality of grass shadows.", 0x5a4, Kind::I32, QUALITY, When::Now),
    untested("shadow_long_shadows", "Long shadows", "Long shadows.", 0x5a8, Kind::Bool, SWITCH, When::Now),
    untested("shadow_particle_shadows", "Particle shadows", "Shadows of particles.", 0x5a9, Kind::Bool, SWITCH, When::Now),
    untested("shadow_soft_shadows", "Soft shadows", "Soft shadows.", 0x5ac, Kind::I32, QUALITY, When::Reset),
    untested("sharpen_intensity", "Sharpening strength (adv.)", "A second sharpening strength, of the advanced part; no reader of it was found.", 0x5b4, Kind::F32, &[c("0", 0.0), c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.25", 1.25), c("1.5", 1.5), c("2", 2.0)], When::Now),
    untested("ssro_sample_count", "Screen-space samples", "Samples of the screen-space reflection and occlusion.", 0x5b8, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("4", 4.0), c("8", 8.0)], When::Now),
    untested("transfer_queues_enabled", "Transfer queues", "Lets the title use its transfer queues.", 0x5c4, Kind::Bool, SWITCH, When::Now),
    untested("tree_quality", "Tree quality", "Quality of trees.", 0x5c8, Kind::I32, QUALITY, When::Now),
    untested("tree_tessellation_enabled", "Tree tessellation", "Tessellation of trees.", 0x5cc, Kind::Bool, SWITCH, When::Now),
    untested("imposter_quality", "Imposter quality", "Quality of imposters (flat stand-ins for distant objects).", 0x5d0, Kind::I32, QUALITY, When::Now),
    untested("vehicle_lod_bias", "Vehicle detail bias", "Detail bias of vehicles.", 0x5d4, Kind::F32, &[c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
    untested("vehicle_max_texture_quality", "Vehicle texture limit", "Highest texture quality of vehicles.", 0x5d8, Kind::I32, QUALITY, When::Now),
    untested("vehicle_hd_count", "High-detail vehicles", "Vehicles in high detail at once.", 0x5dc, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0)], When::Now),
    untested("volumetrics_lighting_quality", "Volumetric lighting quality", "Quality of the lighting of volumetric effects.", 0x5e0, Kind::I32, QUALITY, When::Reset),
    untested("volumetrics_raymarch_resolution_unclamped", "Volumetric full resolution", "Ray marching of volumetric effects at an unclamped resolution.", 0x5e8, Kind::Bool, SWITCH, When::Reset),
    untested("water_lighting_quality", "Water lighting quality", "Quality of the lighting of water.", 0x5ec, Kind::I32, QUALITY, When::Reset),
    untested("water_reflection_res_x", "Water reflection width", "Width of the water reflection.", 0x5f0, Kind::I32, &[c("256", 256.0), c("512", 512.0), c("1024", 1024.0), c("2048", 2048.0)], When::Now),
    untested("water_reflection_res_y", "Water reflection height", "Height of the water reflection.", 0x5f4, Kind::I32, &[c("128", 128.0), c("256", 256.0), c("512", 512.0), c("1024", 1024.0)], When::Now),
    untested("water_reflection_ssr", "Water screen-space reflection", "Screen-space reflections on water.", 0x5f8, Kind::Bool, SWITCH, When::Now),
    untested("water_simulation_quality", "Water simulation quality", "Quality of the water simulation.", 0x604, Kind::I32, QUALITY, When::Reset),
    untested("water_surface_wave_sim_quality", "Water wave simulation", "Quality of the water surface wave simulation.", 0x608, Kind::I32, QUALITY, When::Now),
    untested("water_tessellation_quality", "Water tessellation", "Tessellation of water.", 0x60c, Kind::I32, QUALITY, When::Now),
    untested("weapon_max_texture_quality", "Weapon texture limit", "Highest texture quality of weapons.", 0x610, Kind::I32, QUALITY, When::Now),
    untested("world_height_shadow_quality", "Height-map shadow quality", "Quality of the world height-map shadows.", 0x614, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("map_msaa", "Map multisampling", "Multisampling of the map.", 0x618, Kind::Bool, SWITCH, When::Now),
    untested("vrs_enabled", "Variable-rate shading", "Variable-rate shading.", 0x619, Kind::Bool, SWITCH, When::Now),
    untested("timecycle_quality", "Time-of-day quality", "Quality of the time-of-day effects.", 0x61c, Kind::I32, QUALITY, When::Now),
    untested("manual_mip_bias", "Texture level bias", "Texture level bias added by hand (below 0 sharper, above 0 blurrier).", 0x620, Kind::F32, &[c("-2", -2.0), c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
];

/// An option's name and what it does in Portuguese (Brazil), beside [`Setting::label`] and
/// [`Setting::about`]: for the launcher's rows of the game's settings and the menu in the game.
/// The names are the launcher's own words for the same options, so the two read alike.
#[derive(Debug, Clone, Copy)]
pub struct Words {
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
}

const fn w(key: &'static str, label: &'static str, about: &'static str) -> Words {
    Words { key, label, about }
}

/// Every option of [`SETTINGS`] in Portuguese, by its key (a test holds them to the same keys).
pub const PORTUGUESE: &[Words] = &[
    w("resolution", "Resolução de saída", "Tamanho de saída em que o jogo renderiza: a janela, os back buffers e os alvos medidos pela saída (o tamanho de render é uma parte dele)."),
    w("language", "Language / Idioma", "O idioma deste menu: inglês ou português (Brasil). O padrão é o do launcher."),
    w("frame_rate", "Limite de quadros", "Quadros por segundo que o jogo busca: o intervalo de quadro que ele pede e o menor passo do relógio do jogo."),
    w("upscaler", "Upscaler", "O que amplia a imagem: NVIDIA DLSS, ou AMD FSR (FSR 4 nas placas AMD que o têm, senão FSR 3.1), no lugar do upscaler do próprio jogo, que renderiza a dois terços da saída (desligado)."),
    w("upscaler_mode", "Modo do upscaler", "Tamanho de render com DLSS ou FSR, cada lado como parte da saída: nativo 1 (DLAA com DLSS, o anti-aliasing nativo do FSR), qualidade 0,667, equilibrado 0,58, desempenho 0,5, ultra desempenho 0,333, no múltiplo de 16 pixels mais próximo. O nativo é o que mais pesa na placa, e ocupa memória com alvos do tamanho da saída."),
    w("upscaler_sharpening", "Nitidez", "Nitidez da imagem ampliada: a do próprio FSR com FSR, a do NVIDIA Image Scaling com DLSS, nenhuma com o upscaler do jogo. A nitidez do próprio jogo nunca roda com um upscaler."),
    w("frame_generation", "Geração de quadros", "Imagens geradas entre os quadros do jogo: uma, duas ou três para cada (2x a 4x; o FSR gera uma). Precisa de DLSS ou FSR."),
    w("frame_generator", "Gerador de quadros", "O que gera as imagens entre os quadros do jogo: a geração de quadros do NVIDIA DLSS (pelo NVIDIA Streamline, que as mostra e cadencia; placas RTX 40 e 50) ou a do AMD FSR (qualquer placa; mostrada pela camada). Qualquer um funciona com qualquer upscaler."),
    w("reflex", "NVIDIA Reflex", "O driver começa cada passo do jogo o mais tarde que a placa aguenta, então o que o controle faz aparece antes. O boost também segura a placa no clock mais alto. Placas NVIDIA."),
    w("texture_detail", "Detalhe das texturas", "Texturas carregadas um ou dois níveis abaixo do que o jogo pede, a qualquer distância: cada nível tira cerca de três quartos da memória das texturas mais próximas na placa. Para uma placa cuja memória enche (a linha VRAM do painel, F9)."),
    w("scaling_mode", "Escala de render (do jogo)", "O tamanho de render do próprio jogo como parte da saída; com DLSS ou FSR vale o tamanho deles."),
    w("taa", "Anti-aliasing temporal", "O anti-aliasing temporal do jogo: 0 desliga, acima de 0 liga (1 é o padrão do jogo)."),
    w("motion_blur", "Desfoque de movimento", "O desfoque de movimento do jogo."),
    w("motion_blur_limit", "Limite do desfoque", "O rastro mais longo, o limite do comprimento do desfoque de movimento (o padrão do jogo é 16)."),
    w("motion_blur_scale", "Intensidade do desfoque", "Força do desfoque de movimento, um fator no comprimento (o padrão do jogo é 1)."),
    w("gamma", "Gama", "O gama da imagem, 2,4 no padrão do jogo, 15 (gama x 0,0533 + 1,6)."),
    w("sync_interval", "Intervalo de sincronia", "Atualizações da tela por quadro; só define a taxa de quadros com o limite de quadros em 0."),
    w("desired_fps", "Taxa de quadros desejada", "Uma taxa de quadros que o jogo guarda ao lado do limite; nenhum leitor dela foi achado."),
    w("directional_shadow_quality", "Qualidade das sombras do sol", "Qualidade das sombras do sol."),
    w("global_illumination_quality", "Qualidade da iluminação global", "Qualidade da iluminação global."),
    w("graphics_quality_preset", "Predefinição gráfica", "O número da predefinição gráfica do jogo; nenhum leitor dela foi achado."),
    w("lighting_quality", "Qualidade da iluminação", "Qualidade da iluminação."),
    w("local_shadow_quality", "Qualidade das sombras locais", "Qualidade das sombras das luzes locais."),
    w("mirror_quality", "Qualidade dos espelhos", "Qualidade dos reflexos em espelhos."),
    w("particle_quality", "Qualidade das partículas", "Qualidade das partículas."),
    w("reflection_quality", "Qualidade dos reflexos", "Qualidade dos reflexos."),
    w("subsurface_scatter_quality", "Dispersão subsuperficial", "Qualidade da dispersão subsuperficial (pele e afins)."),
    w("tessellation", "Tesselação", "Nível de tesselação."),
    w("texture_quality", "Qualidade das texturas", "Qualidade das texturas; nenhum leitor dela foi achado."),
    w("volumetrics_quality", "Qualidade volumétrica", "Qualidade dos efeitos volumétricos (neblina, feixes de luz)."),
    w("water_quality", "Qualidade da água", "Qualidade da água."),
    w("async_compute_enabled", "Computação assíncrona", "Deixa o jogo rodar trabalho na fila de computação assíncrona."),
    w("alpha_transmission", "Luz por superfícies finas", "Qualidade da luz que atravessa superfícies finas (folhas, tecido)."),
    w("bvh_quality", "Estrutura de ray tracing", "Qualidade das estruturas de ray tracing."),
    w("damage_models_enabled", "Modelos de dano", "Modelos de dano de veículos e objetos."),
    w("decal_quality", "Qualidade dos decalques", "Qualidade dos decalques."),
    w("decoration_resolution_shift", "Texturas de decoração, redução", "Resolução das texturas de decoração, como uma redução em potência de dois."),
    w("deepsurface_quality", "Superfícies que se deformam", "Qualidade das superfícies fundas (neve, lama, areia que se deformam)."),
    w("directional_screen_space_shadow_quality", "Sombras de tela do sol", "Qualidade das sombras em espaço de tela do sol."),
    w("fur_display_quality", "Qualidade do pelo", "Qualidade do pelo."),
    w("grass_lod", "Dist. de detalhe da grama", "Escala da distância de detalhe da grama."),
    w("hair_gpu_memory_budget", "Memória do cabelo", "Orçamento de memória do cabelo na placa."),
    w("hair_simulation_quality", "Simulação do cabelo", "Qualidade da simulação do cabelo."),
    w("lod_scale", "Dist. de detalhe dos objetos", "Escala da distância de detalhe dos objetos."),
    w("tex_lod_scale_global", "Dist. de texturas, todas", "Escala da distância de detalhe das texturas, todas as texturas."),
    w("tex_lod_scale_mat_high", "Dist. de texturas, mat. alto", "Escala da distância de detalhe das texturas, materiais de alto detalhe."),
    w("tex_lod_scale_mat_med", "Dist. de texturas, mat. médio", "Escala da distância de detalhe das texturas, materiais de detalhe médio."),
    w("tex_lod_scale_mat_low", "Dist. de texturas, mat. baixo", "Escala da distância de detalhe das texturas, materiais de baixo detalhe."),
    w("tex_lod_scale_buildings", "Dist. de texturas, prédios", "Escala da distância de detalhe das texturas, prédios."),
    w("tex_lod_scale_objects", "Dist. de texturas, objetos", "Escala da distância de detalhe das texturas, objetos."),
    w("tex_lod_scale_hd", "Dist. de texturas, modelos HD", "Escala da distância de detalhe das texturas, modelos de alto detalhe."),
    w("tex_lod_scale_orphan_hd", "Dist. de texturas, HD avulsos", "Escala da distância de detalhe das texturas, modelos de alto detalhe sem modelo pai."),
    w("tex_lod_scale_lod", "Dist. de texturas, distantes", "Escala da distância de detalhe das texturas, modelos distantes."),
    w("tex_lod_scale_slod1", "Dist. de texturas, longe 1", "Escala da distância de detalhe das texturas, modelos longe, nível 1."),
    w("tex_lod_scale_slod2", "Dist. de texturas, longe 2", "Escala da distância de detalhe das texturas, modelos longe, nível 2."),
    w("tex_lod_scale_slod3", "Dist. de texturas, longe 3", "Escala da distância de detalhe das texturas, modelos longe, nível 3."),
    w("tex_lod_scale_slod4", "Dist. de texturas, longe 4", "Escala da distância de detalhe das texturas, modelos longe, nível 4."),
    w("small_cull_threshold", "Corte de objetos pequenos", "Tamanho abaixo do qual objetos pequenos não são desenhados."),
    w("max_tex_upgrades_per_frame", "Melhorias de textura por quadro", "Melhorias de detalhe de textura que o streaming faz por quadro, no máximo."),
    w("texture_streaming_quality", "Streaming de texturas", "Qualidade do streaming de texturas."),
    w("lens_flares_screen_res_div_exponent", "Redução dos reflexos de lente", "Resolução dos reflexos de lente, como uma divisão da tela em potência de dois."),
    w("ped_max_texture_quality", "Limite de textura das pessoas", "Qualidade de textura mais alta das pessoas."),
    w("ped_prop_max_texture_quality", "Textura máx. dos acessórios", "Qualidade de textura mais alta dos acessórios das pessoas."),
    w("pom_quality", "Oclusão por paralaxe", "Qualidade do mapeamento de oclusão por paralaxe."),
    w("rt_directional_shadows", "Sombras do sol com ray tracing", "Sombras do sol com ray tracing."),
    w("rt_local_shadows", "Sombras locais com ray tracing", "Sombras das luzes locais com ray tracing."),
    w("rt_lod_light_shadows", "Luzes distantes com ray tracing", "Sombras das luzes distantes com ray tracing."),
    w("rt_dynamic_shadows", "Sombras móveis com ray tracing", "Sombras de objetos em movimento com ray tracing."),
    w("shadow_alpha_shadow_quality", "Sombras de transparentes", "Qualidade das sombras de superfícies transparentes."),
    w("shadow_alpha_tinted_shadows", "Sombras coloridas transparentes", "Sombras coloridas de superfícies transparentes."),
    w("shadow_grass_shadows", "Sombras da grama", "Qualidade das sombras da grama."),
    w("shadow_long_shadows", "Sombras longas", "Sombras longas."),
    w("shadow_particle_shadows", "Sombras de partículas", "Sombras das partículas."),
    w("shadow_soft_shadows", "Sombras suaves", "Sombras suaves."),
    w("sharpen_intensity", "Força da nitidez (avanç.)", "Uma segunda força de nitidez, da parte avançada; nenhum leitor dela foi achado."),
    w("ssro_sample_count", "Amostras de tela", "Amostras do reflexo e da oclusão em espaço de tela."),
    w("transfer_queues_enabled", "Filas de transferência", "Deixa o jogo usar as filas de transferência."),
    w("tree_quality", "Qualidade das árvores", "Qualidade das árvores."),
    w("tree_tessellation_enabled", "Tesselação das árvores", "Tesselação das árvores."),
    w("imposter_quality", "Qualidade dos impostores", "Qualidade dos impostores (substitutos planos de objetos distantes)."),
    w("vehicle_lod_bias", "Viés de detalhe dos veículos", "Viés de detalhe dos veículos."),
    w("vehicle_max_texture_quality", "Limite de textura dos veículos", "Qualidade de textura mais alta dos veículos."),
    w("vehicle_hd_count", "Veículos em alto detalhe", "Veículos em alto detalhe ao mesmo tempo."),
    w("volumetrics_lighting_quality", "Iluminação volumétrica", "Qualidade da iluminação dos efeitos volumétricos."),
    w("volumetrics_raymarch_resolution_unclamped", "Volumétricos em resolução total", "Ray marching dos efeitos volumétricos sem limite de resolução."),
    w("water_lighting_quality", "Iluminação da água", "Qualidade da iluminação da água."),
    w("water_reflection_res_x", "Largura do reflexo da água", "Largura do reflexo da água."),
    w("water_reflection_res_y", "Altura do reflexo da água", "Altura do reflexo da água."),
    w("water_reflection_ssr", "Reflexo de tela na água", "Reflexos em espaço de tela na água."),
    w("water_simulation_quality", "Simulação da água", "Qualidade da simulação da água."),
    w("water_surface_wave_sim_quality", "Simulação das ondas", "Qualidade da simulação das ondas na superfície da água."),
    w("water_tessellation_quality", "Tesselação da água", "Tesselação da água."),
    w("weapon_max_texture_quality", "Limite de textura das armas", "Qualidade de textura mais alta das armas."),
    w("world_height_shadow_quality", "Sombras do mapa de altura", "Qualidade das sombras do mapa de altura do mundo."),
    w("map_msaa", "Multiamostragem do mapa", "Multiamostragem do mapa."),
    w("vrs_enabled", "Sombreamento de taxa variável", "Sombreamento de taxa variável."),
    w("timecycle_quality", "Qualidade da hora do dia", "Qualidade dos efeitos da hora do dia."),
    w("manual_mip_bias", "Viés de nível de textura", "Viés de nível de textura somado à mão (abaixo de 0 mais nítido, acima de 0 mais borrado)."),
];

/// The Portuguese words of the option `key`.
pub fn portuguese(key: &str) -> Option<&'static Words> {
    PORTUGUESE.iter().find(|w| w.key == key)
}

/// A choice's text as the menu and the launcher show it, in Portuguese where `portuguese`: a
/// language by its own name, else [`choice_portuguese`] or the text as it is.
pub fn choice_shown(text: &str, portuguese: bool) -> &str {
    match text {
        "en" => "English",
        "pt-br" => "Português",
        t if portuguese => choice_portuguese(t),
        t => t,
    }
}

/// A choice's text ([`Choice::text`], as the file writes it) in Portuguese: a word of the
/// choices translated, a number or a name (`2x`, `DLSS`, `1/2`) as it is.
pub fn choice_portuguese(text: &str) -> &str {
    match text {
        "off" => "desligado",
        "on" => "ligado",
        "low" => "baixa",
        "medium" => "média",
        "high" => "alta",
        "ultra" => "ultra",
        "quality" => "qualidade",
        "balanced" => "equilibrado",
        "performance" => "desempenho",
        "ultra performance" => "ultra desempenho",
        "native" => "nativo",
        "boost" => "ligado + boost",
        "full" => "completo",
        "1 level down" => "1 nível abaixo",
        "2 levels down" => "2 níveis abaixo",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every option has its name and what it does in both languages, none empty, and every word
    /// of its choices has a Portuguese one (numbers and names are the same in both).
    #[test]
    fn the_layers_defaults_are_in_both_languages() {
        for s in SETTINGS {
            assert_eq!(s.target.layer_default().is_some(), s.target.layer_default_portuguese().is_some(), "{}", s.key);
        }
        let language = SETTINGS.iter().find(|s| s.key == "language").unwrap();
        assert_eq!((language.page, language.env, language.at_launch()), (Page::Picture, None, false), "changed in the menu");
        assert_eq!(language.choices.iter().map(|c| choice_shown(c.text, false)).collect::<Vec<_>>(), ["English", "Português"]);
    }

    #[test]
    fn every_option_is_in_both_languages() {
        assert_eq!(PORTUGUESE.len(), SETTINGS.len(), "one entry each");
        for s in SETTINGS {
            let pt = portuguese(s.key).unwrap_or_else(|| panic!("{} has no Portuguese", s.key));
            assert!(!s.label.is_empty() && !s.about.is_empty(), "{}", s.key);
            assert!(!pt.label.is_empty() && !pt.about.is_empty(), "{}", s.key);
            // The menu over the game has 31 columns for a name (`whiskey_hle` menu).
            for label in [s.label, pt.label] {
                assert!(label.chars().count() <= 31, "{}: {label}", s.key);
            }
            for c in s.choices {
                let same_in_both = c.text.chars().all(|ch| !ch.is_ascii_lowercase() || "x".contains(ch))
                    || ["dlss", "fsr", "ultra"].contains(&c.text);
                assert!(same_in_both || choice_shown(c.text, true) != c.text, "{}: {}", s.key, c.text);
            }
        }
    }
}
