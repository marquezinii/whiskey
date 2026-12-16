//! Starting the game: the layer's program with the switches and arguments the package's
//! `launch.ps1` gave it, from `options.ini`, and nothing taken over from where the launcher was
//! started. The layer translates the game's shaders as the game asks for them (the first starts'
//! loads are long) and shows how far its pipelines are at the top of the picture.

use crate::find::GAME_EXE;
use crate::libraries::{SETS, missing};
use crate::options::{MipBias, Options, Priority, RayTracing, ShaderWait, game_frame_rate};
use std::ffi::OsString;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// No console window for the layer (`CREATE_NO_WINDOW`).
const NO_WINDOW: u32 = 0x0800_0000;
/// The game above this PC's other programs (`HIGH_PRIORITY_CLASS`).
const HIGH_PRIORITY: u32 = 0x0000_0080;

/// Where the launcher's files are: beside it, the layer's program and its files in `bin\` (a
/// package), or the layer beside it (a build tree).
#[derive(Clone, Debug)]
pub struct Layout {
    pub here: PathBuf,
    pub bin: PathBuf,
    pub layer: PathBuf,
}

impl Layout {
    pub fn find(here: &Path) -> Option<Layout> {
        let layer = [here.join("bin").join("whiskey.exe"), here.join("whiskey.exe")].into_iter().find(|p| p.is_file())?;
        let bin = layer.parent()?.to_path_buf();
        Some(Layout { here: here.to_path_buf(), bin, layer })
    }

    pub fn options(&self) -> PathBuf {
        self.here.join("options.ini")
    }

    pub fn bindings(&self) -> PathBuf {
        self.here.join("bindings.ini")
    }

    pub fn logs(&self) -> PathBuf {
        self.here.join("logs")
    }

    pub fn log(&self) -> PathBuf {
        self.logs().join("play.log")
    }

    /// The earlier runs' logs ([`keep_last_log`]).
    pub fn sessions(&self) -> PathBuf {
        self.logs().join("sessions")
    }

    pub fn data(&self) -> PathBuf {
        self.here.join("data")
    }
}

/// A card with less video memory than this gets a stream budget of its own unless one was chosen
/// ([`stream_budget`]): 3000 MB, or 2500 with frame generation.
const ROOMY_MB: u64 = 10 * 1024;
pub const SMALL_CARD_BUDGET_MB: u64 = 3000;
pub const FRAME_GENERATION_BUDGET_MB: u64 = 2500;

/// The game's stream budget a start asks for: the one chosen, else on a card of less than 10 GB of
/// video memory (`vram_mb`, when known) 3000 MB, and 2500 MB with frame generation on at the
/// start (`frame_generation`). The game's own (3977 MB as a Series S) left an 8 GB card past its
/// budget: in one run (RTX 4060, 1920x1080) Streamline counted 6,891 MB in use of a 6,811 MB
/// budget with frame generation off, which Windows meets by moving memory to the PC's, and
/// 7,008 MB when the menu turned frame generation on, which then generated nothing (out of video
/// memory). At 2500 MB a run with frame generation on had neither, and no freeze. A number at or
/// above the game's own (4000 and up in the app) gives the game its own.
pub fn stream_budget(o: &Options, vram_mb: Option<u64>, frame_generation: bool) -> Option<u64> {
    o.stream_budget.or_else(|| {
        vram_mb.filter(|&mb| mb < ROOMY_MB).map(|_| if frame_generation { FRAME_GENERATION_BUDGET_MB } else { SMALL_CARD_BUDGET_MB })
    })
}

/// The layer's arguments for the game at `exe`, on a card of `vram_mb` of video memory, with
/// frame generation on at the start or not.
pub fn args(o: &Options, exe: &Path, vram_mb: Option<u64>, frame_generation: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["run".into(), exe.into(), "--execute".into()];
    if o.series_s {
        args.extend(["--console".into(), "series-s".into()]);
    }
    if let Some(mb) = stream_budget(o, vram_mb, frame_generation) {
        args.extend(["--stream-budget".into(), mb.to_string().into()]);
    }
    args.push("--".into());
    if !o.intro {
        // The game's own: its intro video skipped.
        args.push("-skipToIIS".into());
    }
    args.extend(words(&o.extra_args).into_iter().map(OsString::from));
    args
}

/// The arguments in `text`: its words, a part in double quotes one argument with its spaces.
pub fn words(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    all.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        all.push(word);
    }
    all
}

/// The layer's switches: its folders, the frame-rate cap (the game's step, and the layer's clock's
/// cap for one between its steps), the output size, DLSS's and FSR's
/// folders (Streamline's, `bin\streamline`, it finds by itself), the add-ons owned, the
/// bindings of mouse and keyboard, and on an AMD card (`amd`) its shaders made as for NVIDIA's.
pub fn env(l: &Layout, o: &Options, amd: bool) -> Vec<(&'static str, OsString)> {
    // The game's own step of the cap is not passed: it is in the game's settings, where the menu
    // in the game (F10) can change it (`WHISKEY_FRAME_RATE` would fix it there).
    let mut env: Vec<(&'static str, OsString)> =
        vec![("WHISKEY_CACHE_DIR", l.here.join("cache").into()), ("WHISKEY_DATA_DIR", l.data().into())];
    if game_frame_rate(o.frame_rate) != o.frame_rate {
        env.push(("WHISKEY_FRAME_CAP", o.frame_rate.to_string().into()));
    } else if o.vrr {
        // A little under the screen's own rate, where that is under the game's step.
        env.push(("WHISKEY_FRAME_CAP", "vrr".into()));
    }
    if let Some(size) = &o.resolution {
        env.push(("WHISKEY_RESOLUTION", size.into()));
    }
    // The menu in the game (F10) in the launcher's language, unless chosen in it (its own
    // Language option, which this does not fix).
    let language = if crate::lang::now() == crate::lang::Lang::Portuguese { "pt-br" } else { "en" };
    env.push(("WHISKEY_LANGUAGE", language.into()));
    env.push(("WHISKEY_DLSS_PATH", l.bin.join("dlss").into()));
    env.push(("WHISKEY_FSR_PATH", l.bin.join("fsr").into()));
    let owned = o.owned_ids();
    if !owned.is_empty() {
        env.push(("WHISKEY_OWNED", owned.join(",").into()));
    }
    if o.mouse_keyboard && l.bindings().is_file() {
        env.push(("WHISKEY_MNK_BINDINGS", l.bindings().into()));
    }
    if o.fast_math > 0 {
        env.push(("WHISKEY_FAST_MATH", o.fast_math.min(2).to_string().into()));
    }
    if o.fullscreen {
        env.push(("WHISKEY_FULLSCREEN", "1".into()));
    }
    // The game's minimum is the game's own settings (`settings.ini`): the card still traces, and
    // nothing is passed for it.
    if o.ray_tracing == RayTracing::Off {
        env.push(("WHISKEY_RAY_TRACING", "0".into()));
    }
    if amd && o.amd_compatibility {
        env.push(("WHISKEY_HOST_MAX_WAVE", "32".into()));
    }
    // On an AMD card the runtime keeps each list's commands and how far the card came in them
    // (device-removed data), so a card that stops answering names in the log what it stood in.
    if amd {
        env.push(("WHISKEY_D3D12_DRED", "1".into()));
    }
    // Automatic is the layer's own choice: nothing passed.
    match o.shader_wait {
        ShaderWait::Auto => {}
        ShaderWait::Every => env.push(("WHISKEY_SHADER_WAIT", "all".into())),
        ShaderWait::Needed => env.push(("WHISKEY_SHADER_WAIT", "needed".into())),
    }
    if o.record_priority {
        env.push(("WHISKEY_RECORD_PRIORITY", "1".into()));
    }
    // A number of threads set where the launcher was started (a measurement) wins.
    if o.recording_threads_auto && std::env::var_os("WHISKEY_SUBRENDER_WORKERS").is_none() {
        env.push(("WHISKEY_SUBRENDER_WORKERS", "auto".into()));
    }
    if o.vsync {
        env.push(("WHISKEY_VSYNC", "1".into()));
    }
    match o.mip_bias {
        MipBias::Off => {}
        MipBias::Soft => env.push(("WHISKEY_MIP_BIAS", "auto-soft".into())),
        MipBias::Auto => env.push(("WHISKEY_MIP_BIAS", "auto".into())),
    }
    if o.anisotropy > 0 {
        env.push(("WHISKEY_ANISO", o.anisotropy.to_string().into()));
    }
    if let Some(preset) = o.dlss_preset {
        env.push(("WHISKEY_DLSS_PRESET", preset.to_ascii_uppercase().to_string().into()));
    }
    if o.performance_panel {
        env.push(("WHISKEY_PERF_OVERLAY", "1".into()));
    }
    // Off, nothing is passed, so a value set where the launcher was started ([`MEASURES`]) still
    // reaches the layer for a measurement.
    if o.audio_threads {
        env.push(("WHISKEY_AUDIO_ASYNC", "1".into()));
    }
    env.extend(crate::pad::env(o));
    // The mods folder beside the launcher, where there is one; none loaded when turned off.
    if !o.mods {
        env.push(("WHISKEY_NO_MODS", "1".into()));
    } else if l.here.join("mods").is_dir() {
        env.push(("WHISKEY_MODS_DIR", l.here.join("mods").into()));
    }
    env
}

/// The layer's marks of the pipelines it is making (its `pipeline/crashed.rs`): 64 slots of 128
/// bytes in `cache\pipelines\compiling.slots`, a slot's first byte 2 for one the graphics driver's
/// compiler crashed on, which the next start leaves out.
const SLOT: usize = 128;
const CRASHED: u8 = 2;

/// Whether the game's last run ended in the graphics driver's compiler: starting it again goes on
/// without that pipeline.
pub fn driver_crashed(l: &Layout) -> bool {
    let slots = l.here.join("cache").join("pipelines").join("compiling.slots");
    std::fs::read(slots).is_ok_and(|bytes| bytes.chunks_exact(SLOT).any(|slot| slot[0] == CRASHED))
}

/// The layer's switches for measuring and trying, taken over from the launcher's own environment:
/// where the card's time goes (`WHISKEY_CARD_TIMES`), the log's filter, the performance panel from
/// the start, and the title's recording threads (`WHISKEY_SUBRENDER_WORKERS`; at the title's own 5
/// its asynchronous compute stays on). And the ones that take back a change of the audio's and of
/// the card's memory that could not be played through before it was made, so that each can be
/// tried on and off in the same place: the work of the audio's decoders on other threads
/// (`WHISKEY_AUDIO_ASYNC`), the XMA voices' lead, wait and refill (`WHISKEY_AUDIO_BUFFER_MS`,
/// `WHISKEY_XMA_HOLD_MS`, `WHISKEY_XMA_REFILL`), and the card's pool of the lists' constants,
/// heaps of the chunks, fit of the textures and copies of the alias pool sharing memory
/// (`WHISKEY_CARD_CONST_POOL`, `WHISKEY_FIXED_TILE_HEAP`, `WHISKEY_TEXHEAP_FIT`,
/// `WHISKEY_ALIAS_SHARE`; the last three on their own under 10 GiB, `1` or `0` for any card), the
/// reverb's sum with AVX (`WHISKEY_DSP_SIMD`), and the textures' BCPack decoded by fast-bcpack
/// first (`WHISKEY_FAST_BCPACK`), with the old reading of BC7's dictionary to compare against
/// (`WHISKEY_BCPACK_OLD_BC7`, which leaves fast-bcpack out too). And the look at the card's memory
/// once a second by a thread of its own, not by the one that presents
/// (`WHISKEY_MEMORY_LOOK_ASIDE`). And the card memory given back: view heaps let go only once the
/// card is done with them (`WHISKEY_HEAP_RETIRE`), heaps left free given back when the card is
/// short of room (`WHISKEY_HEAP_RETIRE_IDLE`), the upload arenas trimmed (`WHISKEY_STAGING_TRIM`,
/// off), and draws that run no work let go of (`WHISKEY_SKIP_EMPTY_WORK`, off). And the title's
/// watchdog fed while no frame begins, up to a cap in seconds (`WHISKEY_STALL_FEED_S`, `0` as
/// before), the cursor hidden while a pad is played (`WHISKEY_HIDE_PAD_CURSOR`, `0` as before),
/// and the pipeline blobs of hosts no longer run let go of under Wine (`WHISKEY_CACHE_PRUNE`, `0`
/// keeps them). And the frame-time work: the sweep run behind the flights instead of after waiting
/// for the card (`WHISKEY_SWEEP_BEHIND`, off), and retired objects dropped by a thread of their
/// own (`WHISKEY_DROP_ASIDE`, `0` as before). And the wet weathers' rain, to try the game with
/// and without it (`WHISKEY_WEATHER_FIX`, off, `1` tries it). And the translator's: a descriptor
/// joined after a per-lane branch read per lane (`WHISKEY_DESCRIPTOR_JOINS`, `0` as before), and
/// the colours written clamped (`WHISKEY_CLAMP_HDR`, off); neither changes a translation's key
/// while it is as it comes. And the alias pool's and the samplers': overlaps kept apart and the
/// shore's pair (`WHISKEY_ALIAS_GUARDS`, `0` as before), members given memory of their own when it
/// fits (`WHISKEY_ALIAS_OWN`, `WHISKEY_ALIAS_OWN_SCREEN`), a pool texture started as D3D12 asks
/// (`WHISKEY_ALIAS_INIT`, `0` as before), the upscaler's bias on the title's own samplers
/// (`WHISKEY_SECONDARY_BIAS`, `0` as before), and the three that cost and are off: the shared
/// bytes kept (`WHISKEY_ALIAS_BYTES`), the pool cleared (`WHISKEY_POOL_ZEROS`), and DLSS's
/// reactive mask (`WHISKEY_DLSS_REACTIVE`).
const MEASURES: [&str; 53] = [
    "WHISKEY_CARD_TIMES",
    "WHISKEY_LOG",
    "WHISKEY_PERF_OVERLAY",
    "WHISKEY_SUBRENDER_WORKERS",
    "WHISKEY_AUDIO_ASYNC",
    "WHISKEY_AUDIO_BUFFER_MS",
    "WHISKEY_XMA_HOLD_MS",
    "WHISKEY_XMA_REFILL",
    "WHISKEY_CARD_CONST_POOL",
    "WHISKEY_FIXED_TILE_HEAP",
    "WHISKEY_TEXHEAP_FIT",
    "WHISKEY_ALIAS_SHARE",
    "WHISKEY_DSP_SIMD",
    "WHISKEY_FAST_BCPACK",
    "WHISKEY_BCPACK_OLD_BC7",
    "WHISKEY_MEMORY_LOOK_ASIDE",
    "WHISKEY_HEAP_RETIRE",
    "WHISKEY_HEAP_RETIRE_IDLE",
    "WHISKEY_STAGING_TRIM",
    "WHISKEY_SKIP_EMPTY_WORK",
    "WHISKEY_STALL_FEED_S",
    "WHISKEY_HIDE_PAD_CURSOR",
    "WHISKEY_CACHE_PRUNE",
    "WHISKEY_SWEEP_BEHIND",
    "WHISKEY_DROP_ASIDE",
    "WHISKEY_WEATHER_FIX",
    "WHISKEY_DESCRIPTOR_JOINS",
    "WHISKEY_CLAMP_HDR",
    "WHISKEY_ALIAS_GUARDS",
    "WHISKEY_ALIAS_OWN",
    "WHISKEY_ALIAS_OWN_SCREEN",
    "WHISKEY_ALIAS_INIT",
    "WHISKEY_SECONDARY_BIAS",
    "WHISKEY_ALIAS_BYTES",
    "WHISKEY_POOL_ZEROS",
    "WHISKEY_DLSS_REACTIVE",
    "WHISKEY_TITLE_PRIORITY_MAX",
    "WHISKEY_RECORD_PRIORITY",
    "WHISKEY_DSTORAGE_PRIORITY",
    "WHISKEY_DSTORAGE_YIELD_MS",
    "WHISKEY_MAKE_OUTSIDE_LOCKS",
    "WHISKEY_CARD_LOOK_ASIDE",
    "WHISKEY_CPU_LINE",
    "WHISKEY_VRAM_GUARD",
    "WHISKEY_KEPT_MIPS_MB",
    "WHISKEY_DRAW_RUNS",
    "WHISKEY_RT_HOLD_FREES",
    "WHISKEY_FAILURE_RECORD",
    "WHISKEY_FILE_RETRY_MS",
    "WHISKEY_SAVE_ASIDE",
    "WHISKEY_INDIRECT_UNFILLED",
    "WHISKEY_RT_DEFER_UNMAP",
    "WHISKEY_CATCH_PANICS",
];

/// The names of the layer's variables a start gives the game: the launcher's own switches
/// ([`env`]) and the measurements taken over from where the launcher was started ([`MEASURES`]).
/// A setting of the game's whose variable is one of them is fixed by it, in the menu in the game
/// (F10) as in the launcher's rows.
pub fn reaching(l: &Layout, o: &Options, amd: bool) -> Vec<String> {
    let mut names: Vec<String> = env(l, o, amd).into_iter().map(|(k, _)| k.to_owned()).collect();
    names.extend(MEASURES.iter().filter(|m| std::env::var_os(m).is_some()).map(|m| (*m).to_owned()));
    names
}

/// How much the earlier runs' logs keep at most, all together: a run's log is some hundreds of
/// kilobytes an hour, so this is hundreds of runs. The oldest go first.
const SESSIONS_KEPT: u64 = 512 << 20;

/// Moves the last run's log, if it holds anything, into `logs\sessions`, named by the time it was
/// last written ([`session_name`]), and lets the oldest there go past [`SESSIONS_KEPT`]. A run's
/// log is then read days later, beside the others, instead of being written over by the next
/// start. Nothing here stops a start: a log that cannot be moved is written over, as before.
fn keep_last_log(l: &Layout) {
    let last = l.log();
    let Ok(meta) = std::fs::metadata(&last) else { return };
    let dir = l.sessions();
    if meta.len() == 0 || std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let ended = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let mut name = session_name(ended, 1);
    for n in 2..100 {
        if !dir.join(&name).exists() {
            break;
        }
        name = session_name(ended, n);
    }
    let _ = std::fs::rename(&last, dir.join(&name));
    let mut kept: Vec<(String, u64)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.metadata().ok()?.len())))
        .filter(|(n, _)| n.starts_with("play-") && n.ends_with(".log"))
        .collect();
    // The names sort by time.
    kept.sort_by(|a, b| b.0.cmp(&a.0));
    for name in past_the_limit(&kept, SESSIONS_KEPT) {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// A kept log's name: `play-` and the time the run's log was last written, in UTC as the log's own
/// lines are, then `-2`, `-3` for runs that ended in the same second.
fn session_name(ended: u64, n: u32) -> String {
    let (days, secs) = ((ended / 86_400) as i64, ended % 86_400);
    // Days since 1970 to a date (Howard Hinnant's civil_from_days, public domain).
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let again = if n > 1 { format!("-{n}") } else { String::new() };
    format!("play-{year:04}-{month:02}-{day:02}T{:02}-{:02}-{:02}Z{again}.log", secs / 3_600, secs / 60 % 60, secs % 60)
}

/// The kept logs to let go, from `kept` (name and size, newest first): those past `limit` bytes
/// all together, the newest always kept.
fn past_the_limit(kept: &[(String, u64)], limit: u64) -> Vec<&str> {
    let mut total = 0u64;
    kept.iter()
        .enumerate()
        .filter_map(|(i, (name, size))| {
            total = total.saturating_add(*size);
            (i > 0 && total > limit).then_some(name.as_str())
        })
        .collect()
}

/// Starts the game, its output in `logs\play.log` (written anew each start, after a heading that
/// says what it was started with; the one before kept in `logs\sessions`, [`keep_last_log`]).
pub fn start(l: &Layout, o: &Options, vram_mb: Option<u64>, amd: bool) -> Result<Child, String> {
    let exe = Path::new(&o.game_dir).join(GAME_EXE);
    if !exe.is_file() {
        return Err(format!("{} {}.", crate::lang::tr("The game is not at", "O jogo não está em"), exe.display()));
    }
    // Without the Agility SDK's runtime the layer makes no device.
    let core = l.bin.join("D3D12").join("D3D12Core.dll");
    if !core.is_file() {
        return Err(format!("{} {}", core.display(), crate::lang::tr("is missing: unpack the whole package again.", "está faltando: descompacte o pacote inteiro de novo.")));
    }
    // Frame generation is the game's setting, which the launcher's page and the menu in the game
    // (F10) both write: on as it was left, the stream budget makes room for it.
    let frame_generation = crate::system::title_setting(&l.data(), Path::new(&o.game_dir), "frame_generation")
        .is_some_and(|v| !matches!(v.to_ascii_lowercase().as_str(), "" | "off" | "default" | "0"));
    if o.mouse_keyboard && !l.bindings().is_file() {
        std::fs::write(l.bindings(), DEFAULT_BINDINGS).map_err(|e| format!("{} {}: {e}", l.bindings().display(), crate::lang::tr("could not be written", "não pôde ser gravado")))?;
    }
    for dir in [l.here.join("cache"), l.data(), l.logs()] {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} {}: {e}", dir.display(), crate::lang::tr("could not be made", "não pôde ser criada")))?;
    }
    keep_last_log(l);
    let mut log = std::fs::File::create(l.log()).map_err(|e| format!("{} {}: {e}", l.log().display(), crate::lang::tr("could not be opened", "não pôde ser aberto")))?;
    let absent: Vec<&str> = SETS.iter().filter(|s| !missing(&l.bin, s).is_empty()).map(|s| s.name).collect();
    let owned = if o.licenses.is_empty() { "none".to_owned() } else { o.licenses.join(", ") };
    let _ = writeln!(
        log,
        "launcher       game {}, as an Xbox Series {}\nlauncher       {} frames a second, output size {}, stream budget {}, add-ons owned: {owned}",
        exe.display(),
        if o.series_s { "S" } else { "X" },
        o.frame_rate,
        o.resolution.as_deref().unwrap_or("default"),
        stream_budget(o, vram_mb, frame_generation).map_or_else(|| "default".to_owned(), |mb| mb.to_string()),
    );
    if !absent.is_empty() {
        let _ = writeln!(log, "launcher       not in bin\\: {} (the game runs without them)", absent.join(", "));
    }
    if amd {
        let made = if o.amd_compatibility { "as for NVIDIA's, in waves of 32 lanes" } else { "in AMD's waves of 64 lanes" };
        let _ = writeln!(log, "launcher       an AMD card: shaders made {made} (amd_compatibility)");
    }
    // Who reads a player's log knows from this which of the two lesser pictures it was.
    match o.ray_tracing {
        RayTracing::On => {}
        RayTracing::GameMinimum => {
            let _ = writeln!(
                log,
                "launcher       ray tracing: the game's minimum, its ray-tracing settings at their least in settings.ini; the card traces"
            );
        }
        RayTracing::Off => {
            let _ = writeln!(log, "launcher       ray tracing: off, nothing traced (WHISKEY_RAY_TRACING=0)");
        }
    }
    let err = log.try_clone().map_err(|e| format!("{} {}: {e}", l.log().display(), crate::lang::tr("could not be opened", "não pôde ser aberto")))?;
    let mut env = env(l, o, amd);
    // Where the game's settings hold no cap (its title id not read, so not written), the cap is
    // passed as before, or the game would take its own 30.
    if crate::system::title_setting(&l.data(), Path::new(&o.game_dir), "frame_rate").is_none() {
        env.push(("WHISKEY_FRAME_RATE", game_frame_rate(o.frame_rate).to_string().into()));
    }
    let mut play = Command::new(&l.layer);
    // Only the switches set here, and the layer's measurements ([`MEASURES`]): none else taken over
    // from where the launcher was started.
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("WHISKEY_") && !MEASURES.contains(&upper.as_str()) {
            play.env_remove(name);
        }
    }
    play.envs(env)
        .current_dir(&l.here)
        .args(args(o, &exe, vram_mb, frame_generation))
        .creation_flags(NO_WINDOW | if o.priority == Priority::High { HIGH_PRIORITY } else { 0 })
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("{}: {e}", crate::lang::tr("The game could not be started", "O jogo não pôde ser iniciado")))
}

/// `bindings.ini` as the layer's package came with it.
pub const DEFAULT_BINDINGS: &str = "\
# Edit while the game is closed, or save for your next launch.
# Multiple keys for one button are separated by commas. Mouse1 = left, Mouse2 = right.
# A-Z, 0-9, named keys below, or Windows virtual key codes such as 0xA2.
# WheelUp and WheelDown are the mouse wheel: each notch is one short press (about 70 ms,
# 40 ms apart when queued), e.g. \"DpadUp = Up, WheelUp\". Bound to nothing by default.
# Sensitivity is stick deflection per cursor pixel over an 8 ms polling interval.
# LookUp, LookDown, LookLeft and LookRight push the right stick from keys (the mouse still
# looks), e.g. \"LookUp = I\". Bound to nothing by default.
Sensitivity = 0.135
# NativeAim = 1 aims 1:1 through the game's own camera (raw mouse, no stick acceleration);
# 0 uses the right stick as above. AimSensitivity is radians per mouse count (0.00005 to 0.05).
# InvertY = 1 swaps up and down for the 1:1 aim.
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
# MenuMouse = 1 shows the cursor on the game's menus and map: hover selects, left click = A,
# right click = B, wheel = up/down; on the map drag to pan, wheel zooms, click sets a waypoint.
MenuMouse = 1
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
# Sprint: held while moving, sprints as SprintMode says: click (LS clicked once as you start
# moving), hold (LS held in), tap (A tapped over and over) or holda (A held).
Sprint = Shift
SprintMode = click
RT = Mouse1
LT = Mouse2
A = Enter
B = R, Backspace
X = Space
Y = F
LB = Tab
RB = Q
LS = Ctrl
RS = Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = Right
";

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        let here = PathBuf::from("D:\\whiskey");
        Layout { bin: here.join("bin"), layer: here.join("bin").join("whiskey.exe"), here }
    }

    /// A kept log is named by the time its run ended, in UTC, and the names sort as the times do.
    #[test]
    fn a_kept_log_is_named_by_when_its_run_ended() {
        assert_eq!(session_name(1_797_350_692, 1), "play-2026-12-15T16-04-52Z.log");
        assert_eq!(session_name(1_709_164_800, 1), "play-2024-02-29T00-00-00Z.log");
        assert_eq!(session_name(0, 2), "play-1970-01-01T00-00-00Z-2.log");
        assert!(session_name(1_709_164_800, 1) < session_name(1_797_350_692, 1));
    }

    #[test]
    fn the_oldest_kept_logs_go_past_the_limit_and_the_newest_stays() {
        let kept = [("c".to_owned(), 300), ("b".to_owned(), 300), ("a".to_owned(), 300)];
        assert_eq!(past_the_limit(&kept, 700), ["a"]);
        assert_eq!(past_the_limit(&kept, 100), ["b", "a"], "the newest is kept even past the limit");
        assert!(past_the_limit(&kept, 900).is_empty());
    }

    /// The last run's log goes into `sessions` at a start; an empty one is left to be written over.
    #[test]
    fn a_start_keeps_the_last_runs_log_beside_the_others() {
        let here = std::env::temp_dir().join(format!("whiskey-sessions-{}", std::process::id()));
        let l = Layout { bin: here.join("bin"), layer: here.join("bin").join("whiskey.exe"), here: here.clone() };
        std::fs::create_dir_all(l.logs()).unwrap();
        std::fs::write(l.log(), "").unwrap();
        keep_last_log(&l);
        assert!(l.log().is_file() && !l.sessions().exists(), "an empty log is not kept");
        for _ in 0..2 {
            std::fs::write(l.log(), "a run").unwrap();
            keep_last_log(&l);
            assert!(!l.log().exists());
        }
        let names: Vec<String> = std::fs::read_dir(l.sessions()).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        assert_eq!(names.len(), 2, "two runs, in the same second or not: {names:?}");
        assert!(names.iter().all(|n| n.starts_with("play-") && n.ends_with(".log")));
        let _ = std::fs::remove_dir_all(&here);
    }

    fn strings(v: Vec<OsString>) -> Vec<String> {
        v.into_iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    /// As `launch.ps1` passed them, from `series-x.cmd` / `series-s.cmd` and `-Intro`.
    #[test]
    fn the_arguments_are_the_package_scripts() {
        let exe = PathBuf::from("D:\\title").join(GAME_EXE);
        let path = exe.to_string_lossy().into_owned();
        let o = Options::default();
        assert_eq!(strings(args(&o, &exe, None, false)), ["run", &path, "--execute", "--", "-skipToIIS"]);
        let s = Options { series_s: true, stream_budget: Some(2000), intro: true, ..Options::default() };
        assert_eq!(
            strings(args(&s, &exe, None, false)),
            ["run", &path, "--execute", "--console", "series-s", "--stream-budget", "2000", "--"]
        );
    }

    #[test]
    fn an_8_gb_card_keeps_under_its_budget() {
        let o = Options::default();
        assert_eq!(stream_budget(&o, Some(8000), false), Some(SMALL_CARD_BUDGET_MB));
        assert_eq!(stream_budget(&o, Some(8000), true), Some(FRAME_GENERATION_BUDGET_MB), "frame generation needs more room");
        assert_eq!(stream_budget(&o, Some(16_000), true), None, "a 16 GB card has room");
        assert_eq!(stream_budget(&o, None, true), None, "the card not known yet");
        let chosen = Options { stream_budget: Some(6000), ..o.clone() };
        assert_eq!(stream_budget(&chosen, Some(8000), true), Some(6000), "a budget chosen is kept");
        // Frame generation is the game's setting, which its menu changes: never fixed by a variable.
        let env: Vec<&str> = env(&layout(), &o, false).into_iter().map(|(k, _)| k).collect();
        assert!(!env.contains(&"WHISKEY_FRAME_GENERATION"));
    }

    #[test]
    fn the_switches_are_the_package_scripts() {
        let l = layout();
        let o = Options {
            frame_rate: 30,
            resolution: Some("1920x1080".to_owned()),
            licenses: vec!["vcp".to_owned()],
            mouse_keyboard: false,
            ..Options::default()
        };
        let env: Vec<(&str, String)> = env(&l, &o, false).into_iter().map(|(k, v)| (k, v.to_string_lossy().into_owned())).collect();
        let get = |k: &str| env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("WHISKEY_CACHE_DIR"), Some("D:\\whiskey\\cache"));
        assert_eq!(get("WHISKEY_DATA_DIR"), Some("D:\\whiskey\\data"));
        assert_eq!(get("WHISKEY_FRAME_RATE"), None, "the cap is in the game's settings, where F10 changes it");
        assert_eq!(get("WHISKEY_FRAME_CAP"), None, "30 is a step of the game's");
        assert_eq!(get("WHISKEY_RESOLUTION"), Some("1920x1080"));
        assert_eq!(get("WHISKEY_DLSS_PATH"), Some("D:\\whiskey\\bin\\dlss"));
        assert_eq!(get("WHISKEY_FSR_PATH"), Some("D:\\whiskey\\bin\\fsr"));
        assert_eq!(get("WHISKEY_OWNED"), Some("9PLVSSH8849X"));
        assert_eq!(get("WHISKEY_MNK_BINDINGS"), None, "mouse and keyboard off");
        let plain: Vec<&str> = super::env(&l, &Options::default(), false).into_iter().map(|(k, _)| k).collect();
        assert!(!plain.contains(&"WHISKEY_RESOLUTION") && !plain.contains(&"WHISKEY_OWNED"));
        let fifty = Options { frame_rate: 50, ..Options::default() };
        let env: Vec<(&str, String)> = super::env(&l, &fifty, false).into_iter().map(|(k, v)| (k, v.to_string_lossy().into_owned())).collect();
        let get = |k: &str| env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!((get("WHISKEY_FRAME_RATE"), get("WHISKEY_FRAME_CAP")), (None, Some("50")));
        let vrr = Options { vrr: true, ..Options::default() };
        let env: Vec<(&str, String)> = super::env(&l, &vrr, false).into_iter().map(|(k, v)| (k, v.to_string_lossy().into_owned())).collect();
        assert!(env.contains(&("WHISKEY_FRAME_CAP", "vrr".to_owned())), "under the screen's rate on a G-Sync or FreeSync screen");
        let both = Options { vrr: true, frame_rate: 50, ..Options::default() };
        let env: Vec<(&str, String)> = super::env(&l, &both, false).into_iter().map(|(k, v)| (k, v.to_string_lossy().into_owned())).collect();
        assert!(env.contains(&("WHISKEY_FRAME_CAP", "50".to_owned())), "a cap chosen wins");
    }

    #[test]
    fn the_games_own_arguments_follow_the_launchers() {
        assert_eq!(words("  -a  \"b c\" d\"e f\"  "), ["-a", "b c", "de f"]);
        assert_eq!(words(""), Vec::<String>::new());
        assert_eq!(words("\"\""), [""]);
        let exe = PathBuf::from("D:\\title").join(GAME_EXE);
        let o = Options { extra_args: "-benchmark \"two words\"".to_owned(), ..Options::default() };
        let args = strings(args(&o, &exe, None, false));
        assert_eq!(args[args.len() - 3..], ["-skipToIIS", "-benchmark", "two words"]);
    }

    #[test]
    fn the_picture_switches_are_passed_only_when_set() {
        let l = layout();
        let names = |o: &Options| env(&l, o, false).into_iter().map(|(k, v)| (k, v.to_string_lossy().into_owned())).collect::<Vec<_>>();
        let plain = names(&Options::default());
        for off in ["WHISKEY_RECORD_PRIORITY", "WHISKEY_SUBRENDER_WORKERS", "WHISKEY_VSYNC", "WHISKEY_MIP_BIAS", "WHISKEY_ANISO", "WHISKEY_DLSS_PRESET", "WHISKEY_PERF_OVERLAY"] {
            assert!(!plain.iter().any(|(k, _)| *k == off), "{off} is not set by default");
        }
        let o = Options {
            vsync: true,
            mip_bias: MipBias::Soft,
            anisotropy: 16,
            dlss_preset: Some('k'),
            performance_panel: true,
            ..Options::default()
        };
        let set = names(&o);
        let get = |k: &str| set.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("WHISKEY_VSYNC"), Some("1"));
        assert_eq!(get("WHISKEY_MIP_BIAS"), Some("auto-soft"));
        assert_eq!(get("WHISKEY_ANISO"), Some("16"));
        assert_eq!(get("WHISKEY_DLSS_PRESET"), Some("K"));
        assert_eq!(get("WHISKEY_PERF_OVERLAY"), Some("1"));
    }

    #[test]
    fn the_audios_own_threads_are_passed_only_when_asked_for() {
        let l = layout();
        let async_audio = |o: &Options| {
            env(&l, o, false).into_iter().find(|(k, _)| *k == "WHISKEY_AUDIO_ASYNC").map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(async_audio(&Options::default()), None, "experimental: off unless asked for");
        assert_eq!(async_audio(&Options { audio_threads: true, ..Options::default() }).as_deref(), Some("1"));
    }

    /// Only off turns the card's ray tracing off; the game's minimum is the game's own settings,
    /// with the card still tracing.
    #[test]
    fn only_off_turns_the_cards_ray_tracing_off() {
        let l = layout();
        let off = |ray_tracing: RayTracing| {
            let o = Options { ray_tracing, ..Options::default() };
            env(&l, &o, true).into_iter().find(|(k, _)| *k == "WHISKEY_RAY_TRACING").map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(off(RayTracing::On), None);
        assert_eq!(off(RayTracing::GameMinimum), None, "the card still traces");
        assert_eq!(off(RayTracing::Off).as_deref(), Some("0"));
    }

    #[test]
    fn the_shader_wait_is_passed_only_when_chosen() {
        let l = layout();
        let wait = |shader_wait: ShaderWait| {
            let o = Options { shader_wait, ..Options::default() };
            env(&l, &o, false).into_iter().find(|(k, _)| *k == "WHISKEY_SHADER_WAIT").map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(wait(ShaderWait::Auto), None, "the layer's own choice");
        assert_eq!(wait(ShaderWait::Every).as_deref(), Some("all"));
        assert_eq!(wait(ShaderWait::Needed).as_deref(), Some("needed"));
    }

    /// No start fixes a setting of the game's menu (F10) by a variable, so each can be changed
    /// there and in the launcher; the output size, which the game takes only at its start, is
    /// given by one when chosen.
    #[test]
    fn no_setting_of_the_games_menu_is_fixed_by_a_start() {
        let l = layout();
        for o in [Options::default(), Options { frame_rate: 50, vrr: true, resolution: Some("2560x1440".to_owned()), ..Options::default() }] {
            let names = reaching(&l, &o, true);
            for s in crate::game_settings::SETTINGS.iter().filter(|s| !s.at_launch()) {
                if let Some(var) = s.env {
                    assert!(!names.iter().any(|n| n == var), "{} fixed by {var}", s.key);
                }
            }
        }
        let chosen = Options { resolution: Some("2560x1440".to_owned()), ..Options::default() };
        assert!(reaching(&l, &chosen, false).iter().any(|n| n == "WHISKEY_RESOLUTION"));
    }

    /// The menu in the game follows the launcher's language, without fixing its own choice.
    #[test]
    fn the_games_menu_gets_the_launchers_language() {
        let language = env(&layout(), &Options::default(), false).into_iter().find(|(k, _)| *k == "WHISKEY_LANGUAGE").map(|(_, v)| v);
        assert!(language.is_some_and(|v| v == "en" || v == "pt-br"));
        let menu = crate::game_settings::SETTINGS.iter().find(|s| s.key == "language").unwrap();
        assert_eq!(menu.env, None, "a default, not a variable that wins over the menu");
    }

    #[test]
    fn the_default_bindings_name_no_game() {
        assert!(DEFAULT_BINDINGS.contains("\nMoveUp = W\n"));
    }

    #[test]
    fn an_amd_card_gets_waves_of_32() {
        let l = layout();
        let wave = |o: &Options, amd: bool| {
            env(&l, o, amd).into_iter().find(|(k, _)| *k == "WHISKEY_HOST_MAX_WAVE").map(|(_, v)| v.to_string_lossy().into_owned())
        };
        let o = Options::default();
        assert_eq!(wave(&o, true).as_deref(), Some("32"));
        assert_eq!(wave(&o, false), None, "another card's own");
        let off = Options { amd_compatibility: false, ..o };
        assert_eq!(wave(&off, true), None, "AMD's own waves when asked for");
    }

    #[test]
    fn a_slot_marked_crashed_is_the_drivers_crash() {
        let here = std::env::temp_dir().join(format!("launcher-play-slots-{}", std::process::id()));
        let dir = here.join("cache").join("pipelines");
        std::fs::create_dir_all(&dir).unwrap();
        let l = Layout { bin: here.join("bin"), layer: here.join("bin").join("whiskey.exe"), here: here.clone() };
        assert!(!driver_crashed(&l), "no file");
        let mut slots = vec![0u8; 64 * SLOT];
        slots[SLOT] = 1;
        std::fs::write(dir.join("compiling.slots"), &slots).unwrap();
        assert!(!driver_crashed(&l), "a pipeline being made when the game was closed");
        slots[5 * SLOT] = CRASHED;
        std::fs::write(dir.join("compiling.slots"), &slots).unwrap();
        assert!(driver_crashed(&l));
        let _ = std::fs::remove_dir_all(&here);
    }
}
