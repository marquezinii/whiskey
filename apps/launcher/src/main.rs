//! Whiskey's app: one window, started with a double click, no terminal at any point.
//!
//! - It finds the game's program by itself ([`find`]), sees this PC's graphics card and memory and
//!   picks the settings it can take ([`system`]), fetches DLSS, Streamline and FSR when the user
//!   agrees ([`libraries`]), and writes NVIDIA's driver setting the layer needs, as administrator
//!   after a yes.
//! - PLAY starts the game ([`play`]): the layer translates its shaders as the game asks for them
//!   and shows how far its pipelines are. `Whiskey.exe --play` does the same without the window
//!   (the desktop shortcut, [`shortcut`]).
//! - Its pages ([`ui`]) hold every option of `options.ini` ([`options`]) and the game's own picture
//!   settings, each changed with a click and saved at once; the pads ([`pad`]); mods, installed
//!   and kept up to date ([`mods`]); saves brought from another launcher ([`saves`]) or everything
//!   from an earlier install ([`transfer`]); this PC, the libraries, and the launcher's own
//!   versions, newer or older ([`update`]); and help: a report, the community, a support bundle
//!   ([`support`]).
//! - The window is the launcher's own: drawn whole ([`canvas`]) in the brand's colours
//!   ([`brand`]), resizable and maximizable, a picture of the user's behind the home page
//!   ([`picture`]: chosen, or dropped on the window), in English or Portuguese ([`lang`]).
//! - It does nothing while nobody looks: no timer runs but for the moment something moves.

#![windows_subsystem = "windows"]

mod brand;
mod canvas;
mod check;
mod find;
/// The game's settings as the layer offers them: the same table its menu in the game (F10) and
/// `settings.ini` are made from, read here as source so the launcher depends on none of the
/// layer's crates, and its rows and the game's menu cannot drift apart.
#[allow(dead_code)]
#[path = "../../../crates/whiskey-game/src/settings.rs"]
mod game_settings;
mod github;
mod intro;
mod json;
mod lang;
mod libraries;
mod mods;
mod options;
mod pad;
mod picture;
mod play;
mod saves;
mod shortcut;
mod stats;
mod support;
mod system;
mod transfer;
mod ui;
mod update;

use canvas::{Canvas, Surface};
use github::Release;
use lang::tr;
use options::{
    ADDONS, ANISOTROPY, AfterLaunch, DLSS_PRESETS, FRAME_RATES, Language, MipBias, Options, PadSymbols, Priority, RAY_TRACING, RESOLUTIONS,
    RayTracing, STREAM_BUDGETS, ShaderWait, StickCurve, Touchpad,
};
use play::Layout;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use system::{Driver, PRESETS, Pc, Preset};
use ui::{Hit, Id, Page, Part};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRect, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetMessageW, GetSystemMetrics, HTCAPTION, HTCLIENT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IDC_ARROW, IDC_HAND, IDNO, IDYES, IsZoomed,
    KillTimer, LoadCursorW, LoadIconW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO,
    MB_YESNOCANCEL, MINMAXINFO, MSG, MessageBoxW, NCCALCSIZE_PARAMS, PostMessageW, PostQuitMessage, RegisterClassExW,
    SM_CXPADDEDBORDER, SM_CXSCREEN, SM_CXSIZEFRAME, SM_CYSCREEN, SM_CYSIZEFRAME, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetCursor, SetForegroundWindow, SetProcessDPIAware, SetTimer,
    SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WM_DEVICECHANGE, WM_DROPFILES, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR,
    WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_EX_ACCEPTFILES, WS_OVERLAPPEDWINDOW,
};

/// The app's name, on its window and its messages.
const TITLE: &str = "Whiskey";
/// The program's icon resource (`build.rs` puts it in).
const ICON: u16 = 1;
/// A game that ends with an error sooner than this did not start: its log is offered.
const FAILED_START: Duration = Duration::from_secs(60);
/// How many times one PLAY starts the game again after the graphics driver's compiler crashed on
/// one of its pipelines (`play::driver_crashed`), each start without the pipelines it crashed on.
const DRIVER_RESTARTS: u32 = 10;
/// How long GitHub's answers about new versions are kept before it is asked again.
const ASK_AGAIN: Duration = Duration::from_secs(6 * 3600);

/// Messages the app's threads send its window.
const REPAINT: u32 = WM_APP;
/// The first start's questions, once the PC and the driver are known.
const FIRST_QUESTIONS: u32 = WM_APP + 1;
/// The game ended: `wparam` its exit code, `lparam` 1 if it ended as it started.
const GAME_ENDED: u32 = WM_APP + 2;
/// The search for other launchers' saves is done (`App::saves_found`).
const SAVES_FOUND: u32 = WM_APP + 3;
/// A version was put in place: the launcher starts again as it.
const RESTART: u32 = WM_APP + 4;
/// The timer that moves the animation over the page ([`intro`]), about 60 times a second, the
/// one that lights what the pointer came over, and the one that carries what a click set moving
/// ([`ui::moving`]). Each stops itself once what it moves is still.
const INTRO_TIMER: usize = 1;
const HOVER_TIMER: usize = 2;
const MOTION_TIMER: usize = 3;
const FRAME_MS: u32 = 15;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameState {
    Searching,
    Found,
    NotFound,
}

/// The launcher's own versions as GitHub tells them.
#[derive(Default)]
pub struct Updates {
    /// The newest release that is not a test one.
    pub latest: Option<Release>,
    /// The last releases, shown once asked for.
    pub list: Vec<Release>,
    /// Whether GitHub answered (now or within [`ASK_AGAIN`]).
    pub checked: bool,
    /// What is being done (asking, downloading, installing).
    pub working: Option<String>,
    pub error: String,
}

impl Updates {
    /// The release to update to: the newest, if it is later than this version and has a package.
    pub fn newer(&self) -> Option<&Release> {
        self.latest.as_ref().filter(|r| github::newer(&r.tag, &update::tag()) && update::package(r).is_some())
    }
}

pub struct App {
    pub layout: Layout,
    pub options: Options,
    /// `options.ini`'s text as read, so a write keeps its comments.
    options_text: String,
    first_start: bool,
    pub pc: Option<Pc>,
    /// The preset this PC can take.
    pub preset: Preset,
    /// The game's settings the first start's preset puts in once the game is found.
    seed: Option<&'static str>,
    pub game: GameState,
    /// The libraries' sets with a file missing.
    pub absent: Vec<&'static str>,
    pub downloading: Option<String>,
    pub driver: Option<Driver>,
    pub running: bool,
    pub note: String,
    pub page: Page,
    pub hover: Option<Hit>,
    pub hover_since: Instant,
    /// The page left for the one shown, and when, while the new one comes in.
    pub page_from: Option<(Page, Instant)>,
    /// The row whose value a click just changed, which way, and when.
    pub changed: Option<(Id, Part, Instant)>,
    /// Where the rows were scrolled when a section was chosen in the index, and when: they glide
    /// from there to it.
    pub glide: Option<(i32, Instant)>,
    /// The section chosen in the page's index, until the rows are scrolled by hand.
    pub section: Option<usize>,
    /// Whether Windows' animations are on: off, nothing moves.
    pub motion: bool,
    /// The window's client area, at 96 dots an inch.
    pub size: (i32, i32),
    pub maximized: bool,
    /// How far each page of rows is scrolled.
    pub scroll: [i32; ui::PAGES.len()],
    /// The home page's background picture, and a number changed with it (the drawn background
    /// is made again when it changes).
    pub background: Option<std::sync::Arc<picture::Picture>>,
    background_number: u64,
    /// What the last check found; `None` before the first.
    pub checks: Option<Vec<check::Problem>>,
    looking_for_saves: bool,
    /// Other launchers' saves the last search found, until the window offers them.
    saves_found: Option<Vec<saves::Found>>,
    /// Earlier installs the last search found, until the window offers them.
    earlier_found: Option<Vec<transfer::Earlier>>,
    /// The animation over the page, while it lasts.
    pub intro: Option<Showing>,
    pub stats: stats::Stats,
    /// The pads connected now, by name.
    pub pads: Vec<String>,
    pub updates: Updates,
    pub mods: mods::Mods,
    /// The caches' size, once measured.
    pub cache_mb: Option<u64>,
    /// The game's own picture settings the launcher shows (`settings.ini`): key and value.
    pub title: Vec<(&'static str, String)>,
}

/// The animation shown over the page ([`intro`]): which, since when, since when it is closing (its
/// button, or a key), and whether the first start's questions follow it.
pub struct Showing {
    pub kind: intro::Kind,
    pub began: Instant,
    pub closing: Option<Instant>,
    then_questions: bool,
}

static APP: Mutex<Option<App>> = Mutex::new(None);
static WINDOW: AtomicUsize = AtomicUsize::new(0);

/// `f` on the app's state.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    let mut guard = APP.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.as_mut().expect("the app's state is made before its window"))
}

/// Has the window send itself `message` (from any thread).
fn post(message: u32, wparam: usize, lparam: isize) {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 {
        // SAFETY: a window of this process; a posted message is queued, not run here.
        unsafe { PostMessageW(hwnd as HWND, message, wparam, lparam) };
    }
}

fn repaint() {
    post(REPAINT, 0, 0);
}

impl App {
    fn new(layout: Layout, options: Options, options_text: String) -> App {
        let first_start = options_text.trim().is_empty();
        let stats = stats::Stats::read(&layout.data());
        let mods = mods::Mods::read(&layout.here);
        let mut a = App {
            layout,
            options,
            options_text,
            first_start,
            pc: None,
            preset: Preset::Balanced,
            seed: None,
            game: GameState::Searching,
            absent: Vec::new(),
            downloading: None,
            driver: None,
            running: false,
            note: String::new(),
            page: Page::Home,
            hover: None,
            hover_since: Instant::now(),
            page_from: None,
            changed: None,
            glide: None,
            section: None,
            motion: ui::motion_on(),
            size: ui::FIRST_SIZE,
            maximized: false,
            scroll: [0; ui::PAGES.len()],
            background: None,
            background_number: 0,
            checks: None,
            looking_for_saves: false,
            saves_found: None,
            earlier_found: None,
            intro: None,
            stats,
            pads: Vec::new(),
            updates: Updates::default(),
            mods,
            cache_mb: None,
            title: Vec::new(),
        };
        a.absent_now();
        a.title_now();
        a
    }

    fn save(&mut self) {
        let text = self.options.write_into(&self.options_text);
        match std::fs::write(self.layout.options(), &text) {
            Ok(()) => self.options_text = text,
            Err(e) => self.note = format!("{} {e}", tr("options.ini could not be written:", "O options.ini não pôde ser gravado:")),
        }
    }

    fn absent_now(&mut self) {
        self.absent = libraries::SETS.iter().filter(|s| !libraries::missing(&self.layout.bin, s).is_empty()).map(|s| s.name).collect();
    }

    fn can_play(&self) -> bool {
        self.game == GameState::Found && !self.running && self.downloading.is_none() && self.updates.working.is_none()
    }

    fn check_now(&mut self) {
        self.checks = Some(check::run(&self.layout, self.pc.as_ref()));
    }

    /// The game's title id: its folder's, else this game's.
    fn title_id(&self) -> u32 {
        system::title_id(Path::new(&self.options.game_dir)).unwrap_or(saves::TITLE)
    }

    /// Reads the game's own picture settings the pages show.
    fn title_now(&mut self) {
        let (data, id) = (self.layout.data(), self.title_id());
        self.title = [Id::Upscaler, Id::UpscalerMode, Id::Sharpening, Id::FrameGeneration, Id::Reflex]
            .into_iter()
            .chain(ui::menu_rows())
            .filter_map(ui::title_values)
            .map(|(_, key, _)| (key, system::title_value(&data, id, key)))
            .collect();
        // And those the presets set, which tell Balanced from Series S (`Preset::of`), and the
        // five ray-tracing ones the game's minimum sets.
        for key in Preset::title_keys_read().chain(system::RAY_TRACING_FIELDS) {
            if !self.title.iter().any(|(k, _)| *k == key) {
                self.title.push((key, system::title_value(&data, id, key)));
            }
        }
        // The cap is the game's setting, which the menu in the game (F10) changes too: the last
        // change either way is the one shown, and the one `options.ini` keeps at its next save.
        let file = system::title_value(&data, id, "frame_rate");
        self.options.frame_rate = options::frame_rate_now(self.options.frame_rate, Some(&file));
        // The same for the game's minimum: it stands while the five are at their least. One the
        // menu changed since is the last change: the row says On, and nothing is put back over it.
        // Read only; the game's settings are written at a click alone.
        if !system::ray_tracing_at_least(&self.title) {
            if self.options.ray_tracing == RayTracing::GameMinimum {
                self.options.ray_tracing = RayTracing::On;
            }
            self.options.ray_tracing_kept.clear();
        }
    }

    /// The Ray tracing row's change from `before` to the options' value now, in the game's
    /// settings (`system::ray_tracing_change`): the five written at their least, or put back, and
    /// what is kept to put back. Before the options are saved, which hold what is kept.
    fn ray_tracing_now(&mut self, before: RayTracing) {
        let (writes, kept) =
            system::ray_tracing_change(before, self.options.ray_tracing, &self.title, &self.options.ray_tracing_kept);
        let (data, id) = (self.layout.data(), self.title_id());
        for (section, key, value) in writes {
            if let Err(e) = system::set_title_value(&data, id, section, key, value) {
                self.note = e;
            }
        }
        self.options.ray_tracing_kept = kept;
        self.title_now();
    }

    /// The game's settings of the first start's preset, once the game's folder is known.
    fn seed_now(&mut self) {
        if let Some(seed) = self.seed
            && self.game == GameState::Found
        {
            self.seed = None;
            if let Err(e) = system::seed_title_settings(&self.layout.data(), Path::new(&self.options.game_dir), seed) {
                self.note = e;
            }
            self.title_now();
        }
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.layout.here.join(name)
    }
}

fn main() {
    // SAFETY: before any window; text and layout then follow the screen's scale.
    unsafe { SetProcessDPIAware() };
    if let Err(why) = start() {
        message(std::ptr::null_mut(), &why, MB_ICONERROR);
    }
}

fn start() -> Result<(), String> {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .ok_or("The app's own folder could not be found.")?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    update::clean(&here);
    let layout =
        Layout::find(&here).ok_or_else(|| format!("whiskey.exe is missing: it goes in bin\\ beside the app ({}).", here.display()))?;
    let options_text = std::fs::read_to_string(layout.options()).unwrap_or_default();
    let options = Options::parse(&options_text).map_err(|why| {
        format!("{}: {why}\n\nCorrect that line, or delete the file to start from the defaults.", layout.options().display())
    })?;
    lang::set(options.language);
    if let Some(at) = args.iter().position(|a| a == "--screenshot") {
        return screenshot(App::new(layout, options, options_text), &args[at + 1..]);
    }
    if args.iter().any(|a| a == shortcut::PLAY) {
        return quick_play(App::new(layout, options, options_text));
    }
    let updated = args.iter().any(|a| a == "--updated-from");
    *APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(App::new(layout, options, options_text));
    // The PC, then NVIDIA's driver setting, then (the first time) the questions.
    std::thread::spawn(|| {
        let pc = system::pc();
        let preset = Preset::for_pc(pc.vram_mb, pc.ram_mb);
        let nvidia = pc.nvidia;
        let layer = app(|a| {
            a.pc = Some(pc);
            a.preset = preset;
            a.check_now();
            if a.first_start {
                // Not asked for: fast math, which changes the picture, is left to the player.
                preset.suggest(&mut a.options);
                a.seed = preset.title_settings();
                a.save();
                a.seed_now();
            }
            a.layout.layer.clone()
        });
        repaint();
        // The setting is NVIDIA's driver's: another card's has none to write.
        let driver = if nvidia { system::driver_setting(&layer) } else { Driver::NotNvidia };
        let (first, here) = app(|a| {
            a.driver = Some(driver);
            (a.first_start, a.layout.here.clone())
        });
        repaint();
        if first {
            // A new version unpacked into a folder of its own: an earlier one to bring everything from.
            let earlier = transfer::find(&here);
            app(|a| a.earlier_found = Some(earlier));
            post(FIRST_QUESTIONS, 0, 0);
        }
    });
    // The background picture, if one was chosen.
    std::thread::spawn(|| {
        let here = app(|a| a.layout.here.clone());
        if let Some(file) = picture::file(&here) {
            let loaded = picture::load(&file);
            app(|a| match loaded {
                Ok(p) => {
                    a.background = Some(std::sync::Arc::new(p));
                    a.background_number += 1;
                }
                Err(e) => a.note = e,
            });
            repaint();
        }
    });
    // The game.
    std::thread::spawn(|| {
        let (known, here) = app(|a| (a.options.game_dir.clone(), a.layout.here.clone()));
        let found = find::game(&known, &here);
        app(|a| match found {
            Some(dir) => {
                let dir = dir.to_string_lossy().into_owned();
                if a.options.game_dir != dir {
                    a.options.game_dir = dir;
                    a.save();
                }
                a.game = GameState::Found;
                a.seed_now();
                a.title_now();
            }
            None => a.game = GameState::NotFound,
        });
        repaint();
    });
    // The pads, the caches' size, and what is new on GitHub.
    std::thread::spawn(|| {
        let pads = pad::connected();
        let cache = app(|a| {
            a.pads = pads;
            a.folder("cache")
        });
        repaint();
        let mb = folder_mb(&cache);
        app(|a| a.cache_mb = Some(mb));
        repaint();
        ask_github(false);
    });
    window(updated);
    Ok(())
}

/// The size of everything under `dir`, in MB.
fn folder_mb(dir: &Path) -> u64 {
    let mut bytes = 0u64;
    let mut queue = vec![dir.to_path_buf()];
    while let Some(d) = queue.pop() {
        for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(m) if m.is_dir() => queue.push(entry.path()),
                Ok(m) => bytes += m.len(),
                Err(_) => {}
            }
        }
    }
    bytes >> 20
}

// --- New versions ---------------------------------------------------------------------------

/// GitHub's last answers, kept in `launcher\updates.json` with when they were given.
fn kept_answers(here: &Path) -> PathBuf {
    here.join("launcher").join("updates.json")
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Learns the newest version of the launcher and of each mod installed: from the answers kept if
/// they are recent, else (or when `forced`) from GitHub, unless `options.ini` says not to ask.
fn ask_github(forced: bool) {
    let (here, allowed, installed) =
        app(|a| (a.layout.here.clone(), a.options.check_updates, a.mods.installed.keys().cloned().collect::<Vec<_>>()));
    let kept = std::fs::read_to_string(kept_answers(&here)).ok().and_then(|t| json::Json::parse(&t));
    let fresh = kept.as_ref().is_some_and(|k| {
        let at = k.get("at").number().unwrap_or(0.0) as u64;
        now_seconds().saturating_sub(at) < ASK_AGAIN.as_secs()
    });
    let take = |a: &mut App, k: &json::Json| {
        a.updates.latest = Release::read(k.get("latest"));
        for (id, release) in k.get("mods").map().into_iter().flatten() {
            if let Some(release) = Release::read(release) {
                a.mods.latest.insert(id.clone(), release);
            }
        }
    };
    if let Some(k) = &kept
        && !forced
        && (fresh || !allowed)
    {
        app(|a| {
            take(a, k);
            a.updates.checked = fresh;
        });
        repaint();
        update_mods();
        return;
    }
    if !forced && !allowed {
        return;
    }
    app(|a| {
        a.updates.working = Some(tr("Asking GitHub...", "Consultando o GitHub...").to_owned());
        a.updates.error.clear();
    });
    repaint();
    let latest = github::latest(brand::REPOSITORY);
    let mut found = Vec::new();
    for entry in mods::CATALOG.iter().filter(|e| forced || installed.iter().any(|id| id == e.id)) {
        if let Ok(release) = github::latest(entry.repository) {
            found.push((entry.id, release));
        }
    }
    let answers = json::Json::object([
        ("at", json::Json::Number(now_seconds() as f64)),
        ("latest", latest.as_ref().map_or(json::Json::Null, Release::write)),
        ("mods", json::Json::Map(found.iter().map(|(id, r)| ((*id).to_owned(), r.write())).collect())),
    ]);
    if latest.is_ok() {
        let file = kept_answers(&here);
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, answers.write());
    }
    app(|a| {
        a.updates.working = None;
        match latest {
            Ok(release) => {
                a.updates.latest = Some(release);
                a.updates.checked = true;
            }
            // Nothing published yet is no failure.
            Err(e) if e.contains("nothing published") => a.updates.checked = true,
            Err(e) => a.updates.error = e,
        }
        for (id, release) in found {
            a.mods.latest.insert(id.to_owned(), release);
        }
    });
    repaint();
    update_mods();
}

/// Installs the new version of each mod installed here that has one, where `options.ini` says
/// so and nothing else is under way.
fn update_mods() {
    let due: Vec<&'static mods::Entry> = app(|a| {
        // Only where the user lets the launcher ask GitHub at all, and only mods they installed.
        if !a.options.update_mods || !a.options.check_updates || a.running || a.mods.busy.is_some() {
            return Vec::new();
        }
        mods::CATALOG.iter().filter(|e| e.installs() && a.mods.state(e).update_ready()).collect()
    });
    if let Some(first) = due.first() {
        app(|a| a.mods.busy = Some((first.id, tr("updating", "atualizando").to_owned())));
        repaint();
        install_mods(due);
    }
}

/// Asks GitHub for the last versions, for the list on the System page.
fn list_versions() {
    app(|a| a.updates.working = Some(tr("Asking GitHub...", "Consultando o GitHub...").to_owned()));
    repaint();
    std::thread::spawn(|| {
        let list = github::releases(brand::REPOSITORY, 20);
        app(|a| {
            a.updates.working = None;
            match list {
                Ok(list) if list.is_empty() => a.note = tr("No version published yet.", "Nenhuma versão publicada ainda.").to_owned(),
                Ok(list) => a.updates.list = list,
                Err(e) => a.note = e,
            }
        });
        repaint();
    });
}

/// Puts the version `release` in place of this one, on a thread of its own, then starts it.
fn install_version(hwnd: HWND, release: Release) {
    let older = !github::newer(&release.tag, &update::tag());
    let ask = if older {
        format!(
            "{} {}?\n\n{}",
            tr("Go back to Whiskey", "Voltar para o Whiskey"),
            release.tag,
            tr(
                "Your options, saves, caches, libraries and mods stay as they are. An older version may not read options a newer one added.",
                "Suas opções, saves, caches, bibliotecas e mods ficam como estão. Uma versão antiga pode não ler opções que uma mais nova adicionou.",
            )
        )
    } else {
        format!(
            "{} {}?\n\n{}",
            tr("Update to Whiskey", "Atualizar para o Whiskey"),
            release.tag,
            tr(
                "It is downloaded from the project's releases on GitHub and checked. Your options, saves, caches, libraries and mods stay as they are.",
                "Ele é baixado dos lançamentos do projeto no GitHub e conferido. Suas opções, saves, caches, bibliotecas e mods ficam como estão.",
            )
        )
    };
    if message(hwnd, &ask, MB_ICONQUESTION) != IDYES {
        return;
    }
    app(|a| a.updates.working = Some(format!("{} {}...", tr("Downloading", "Baixando"), release.tag)));
    repaint();
    std::thread::spawn(move || {
        let here = app(|a| a.layout.here.clone());
        let progress = |text: String| {
            app(|a| a.updates.working = Some(text));
            repaint();
        };
        match update::install(&release, &here, &progress) {
            Ok(()) => post(RESTART, 0, 0),
            Err(e) => {
                app(|a| {
                    a.updates.working = None;
                    a.note = format!("{} {e}", tr("The version was not installed:", "A versão não foi instalada:"));
                });
                repaint();
            }
        }
    });
}

// --- Libraries and driver -------------------------------------------------------------------

/// Downloads every set with a file missing, one after the other, on a thread of its own.
fn download_all() {
    let already = app(|a| {
        let busy = a.downloading.is_some();
        if !busy {
            a.downloading = Some(tr("starting", "iniciando").to_owned());
        }
        busy
    });
    if already {
        return;
    }
    repaint();
    std::thread::spawn(|| {
        let bin = app(|a| a.layout.bin.clone());
        let mut failed = Vec::new();
        for set in &libraries::SETS {
            if libraries::missing(&bin, set).is_empty() {
                continue;
            }
            let progress = |text: String| {
                app(|a| a.downloading = Some(format!("{}: {text}", set.name)));
                repaint();
            };
            if let Err(e) = libraries::download(&bin, set, &progress) {
                failed.push(format!("{}: {e}", set.name));
            }
        }
        app(|a| {
            a.downloading = None;
            a.absent_now();
            a.note =
                if failed.is_empty() { tr("DLSS, Streamline and FSR are ready.", "DLSS, Streamline e FSR estão prontos.").to_owned() } else { failed.join("; ") };
        });
        repaint();
    });
}

/// Writes NVIDIA's driver setting as administrator, on a thread of its own.
fn set_driver() {
    std::thread::spawn(|| {
        let layer = app(|a| a.layout.layer.clone());
        let result = system::set_driver_setting_as_admin(&layer);
        app(|a| match result {
            Ok(d) => {
                a.driver = Some(d);
                a.note = match d {
                    Driver::Set => tr("NVIDIA's driver setting is set.", "O ajuste do driver da NVIDIA foi aplicado."),
                    _ => tr("NVIDIA's driver setting was not written.", "O ajuste do driver da NVIDIA não foi gravado."),
                }
                .to_owned();
            }
            Err(e) => a.note = format!("{} {e}", tr("NVIDIA's driver setting:", "Ajuste do driver da NVIDIA:")),
        });
        repaint();
    });
}

// --- Saves ----------------------------------------------------------------------------------

/// Looks for an earlier install and for other launchers' saves on a thread of its own; the window
/// offers what it found ([`offer_saves`]).
fn import_saves() {
    let search = app(|a| {
        if a.running {
            a.note = tr("Close the game first: its saves are in use while it runs.", "Feche o jogo antes: os saves ficam em uso enquanto ele roda.").to_owned();
            return None;
        }
        if a.looking_for_saves {
            return None;
        }
        a.looking_for_saves = true;
        a.note = tr("Looking for earlier installs and other launchers' saves on this PC...", "Procurando instalações anteriores e saves de outros launchers neste PC...").to_owned();
        let id = a.title_id();
        Some((a.layout.here.clone(), saves::ours(&a.layout.data(), id), saves::configuration(id)))
    });
    repaint();
    let Some((here, ours, configuration)) = search else { return };
    std::thread::spawn(move || {
        let earlier = transfer::find(&here);
        let found = saves::find(&here, &ours, &configuration);
        app(|a| {
            a.looking_for_saves = false;
            a.earlier_found = Some(earlier);
            a.saves_found = Some(found);
            a.note.clear();
        });
        post(SAVES_FOUND, 0, 0);
    });
}

/// Offers to bring everything from the earlier install last used, if one was found; else, or if
/// declined, the newest saves the search found or a folder to pick, and imports the ones chosen.
fn offer_saves(hwnd: HWND) {
    let earlier = app(|a| a.earlier_found.take().unwrap_or_default());
    match offer_transfer(hwnd, &earlier, true) {
        Some(true) | None => return,
        Some(false) => {}
    }
    let (found, ours, configuration) = app(|a| {
        let id = a.title_id();
        (a.saves_found.take().unwrap_or_default(), saves::ours(&a.layout.data(), id), saves::configuration(id))
    });
    let chosen = match found.first() {
        Some(f) => {
            let others = match found.len() {
                1 => String::new(),
                n => format!("\n({} {})", n - 1, tr("other launchers' saves were found; these are the newest.", "outros saves foram encontrados; estes são os mais novos.")),
            };
            let ask = format!(
                "{}\n\n{}\n{} {}, {} {}{others}\n\n{}",
                tr("Saves of another launcher:", "Saves de outro launcher:"),
                f.install().display(),
                tr("last saved", "salvos pela última vez"),
                saves::age(f.newest),
                f.containers,
                tr("save files", "arquivos de save"),
                tr(
                    "Copy them into Whiskey, so the game goes on where you stopped? Whiskey's own saves are kept aside first.\n\nYes: copy them.   No: choose another folder.   Cancel: nothing.",
                    "Copiar para o Whiskey, para o jogo continuar de onde você parou? Os saves do próprio Whiskey são guardados antes.\n\nSim: copiar.   Não: escolher outra pasta.   Cancelar: nada.",
                ),
            );
            match ask_three(hwnd, &ask) {
                IDYES => Some(f.clone()),
                IDNO => pick_saves(hwnd, &configuration),
                _ => None,
            }
        }
        None => {
            let ask = tr(
                "No saves of another launcher were found on this PC.\n\nChoose that launcher's folder?",
                "Nenhum save de outro launcher foi encontrado neste PC.\n\nEscolher a pasta desse launcher?",
            );
            if message(hwnd, ask, MB_ICONQUESTION) == IDYES { pick_saves(hwnd, &configuration) } else { None }
        }
    };
    let note = match chosen {
        None => String::new(),
        Some(from) => match saves::import(&from, &ours, &saves::stamp()) {
            Ok(done) => format!(
                "{} {} {}.{}",
                done.containers,
                tr("saves imported from", "saves importados de"),
                from.install().display(),
                done.aside.map_or_else(String::new, |d| format!(" {} data\\{}.", tr("Whiskey's own are in", "Os do Whiskey estão em"), relative(&d))),
            ),
            Err(e) => format!("{} {e}", tr("The saves could not be imported:", "Os saves não puderam ser importados:")),
        },
    };
    app(|a| a.note = note);
}

/// Offers to bring everything from the earlier install of `earlier` last used: `Some(true)` if it
/// was brought, `Some(false)` if there is none or it was declined, `None` if cancelled. From the
/// Saves page (`saves_too`), No goes on to other launchers' saves.
fn offer_transfer(hwnd: HWND, earlier: &[transfer::Earlier], saves_too: bool) -> Option<bool> {
    let Some(e) = earlier.first() else { return Some(false) };
    let what = tr(
        "its options, saves and game settings, key bindings, background, DLSS and FSR, and its caches (moved, so the shaders are not prepared again)",
        "as opções, os saves e ajustes do jogo, as teclas, o fundo, DLSS e FSR, e os caches (movidos, para os shaders não serem preparados de novo)",
    );
    let found = format!("{}\n\n{}\n{} {}.", tr("An earlier install is at:", "Há uma instalação anterior em:"), e.dir.display(), tr("last used", "usada pela última vez"), saves::age(e.used));
    let ask = if saves_too {
        format!(
            "{found}\n\n{} {what}? {}\n\n{}",
            tr("Bring everything from it into this one:", "Trazer tudo dela para esta:"),
            tr("This install's own saves are kept aside first.", "Os saves desta instalação são guardados antes."),
            tr("Yes: bring everything.   No: only saves, from another launcher.   Cancel: nothing.", "Sim: trazer tudo.   Não: só saves, de outro launcher.   Cancelar: nada."),
        )
    } else {
        format!("{found}\n\n{} {what}?", tr("Bring everything it kept into this one:", "Trazer tudo o que ela guardou para esta:"))
    };
    let answer = if saves_too { ask_three(hwnd, &ask) } else { message(hwnd, &ask, MB_ICONQUESTION) };
    match answer {
        IDYES => {
            let note = do_transfer(&e.dir);
            app(|a| a.note = note);
            Some(true)
        }
        IDNO => Some(false),
        _ if !saves_too => Some(false),
        _ => None,
    }
}

/// Brings everything from the install at `from` ([`transfer`]) and takes it up: the options read
/// again, the libraries and the check seen again, the background shown. The note to show.
fn do_transfer(from: &Path) -> String {
    let here = app(|a| a.layout.here.clone());
    let done = match transfer::transfer(from, &here, &saves::stamp()) {
        Ok(done) => done,
        Err(e) => return format!("{} {}: {e}", tr("Nothing could be brought from", "Nada pôde ser trazido de"), from.display()),
    };
    app(|a| {
        if done.options
            && let Ok(text) = std::fs::read_to_string(a.layout.options())
            && let Ok(o) = Options::parse(&text)
        {
            a.options = o;
            a.options_text = text;
            lang::set(a.options.language);
        }
        a.absent_now();
        a.check_now();
        a.title_now();
        a.stats = stats::Stats::read(&a.layout.data());
    });
    if done.background {
        std::thread::spawn(|| {
            let here = app(|a| a.layout.here.clone());
            if let Some(file) = picture::file(&here)
                && let Ok(p) = picture::load(&file)
            {
                app(|a| {
                    a.background = Some(std::sync::Arc::new(p));
                    a.background_number += 1;
                });
                repaint();
            }
        });
    }
    let mut brought: Vec<String> = Vec::new();
    for (yes, what) in [
        (done.options, tr("options", "opções")),
        (done.data, tr("saves and game settings", "saves e ajustes do jogo")),
        (done.bindings, tr("key bindings", "teclas")),
        (done.background, tr("background", "fundo")),
    ] {
        if yes {
            brought.push(what.to_owned());
        }
    }
    if !done.libraries.is_empty() {
        brought.push(done.libraries.join(", "));
    }
    match done.cache {
        transfer::Cache::Moved => brought.push(tr("caches (moved)", "caches (movidos)").to_owned()),
        transfer::Cache::OtherDrive => brought.push(tr("not the caches (another drive)", "os caches não (outro disco)").to_owned()),
        transfer::Cache::KeptOurs | transfer::Cache::None => {}
    }
    let skipped = if done.skipped.is_empty() { String::new() } else { format!(" {} {}.", tr("Not brought:", "Não trazido:"), done.skipped.join("; ")) };
    format!("{} {}: {}.{skipped}", tr("Brought from", "Trazido de"), from.display(), brought.join(", "))
}

/// `path` from the title's data folder on (`<title>\saves-before-import-...`).
fn relative(path: &Path) -> String {
    let parts: Vec<String> = path.iter().rev().take(2).map(|p| p.to_string_lossy().into_owned()).collect();
    parts.into_iter().rev().collect::<Vec<_>>().join("\\")
}

/// Asks for another launcher's folder: the saves in it, once the user agrees to them.
fn pick_saves(hwnd: HWND, configuration: &str) -> Option<saves::Found> {
    let picked = pick_folder(hwnd, tr("Choose the other launcher's folder (the one with its data folder):", "Escolha a pasta do outro launcher (a que tem a pasta data):"))?;
    let Some(found) = saves::in_folder(&picked, configuration) else {
        message(hwnd, &format!("{} {}.", tr("No saves of the game were found in", "Nenhum save do jogo foi encontrado em"), picked.display()), MB_ICONERROR);
        return None;
    };
    let ask = format!(
        "{} {}:\n{} {}, {} {}.\n\n{}",
        tr("Saves found in", "Saves encontrados em"),
        found.install().display(),
        tr("last saved", "salvos pela última vez"),
        saves::age(found.newest),
        found.containers,
        tr("save files", "arquivos de save"),
        tr("Copy them into Whiskey? Whiskey's own saves are kept aside first.", "Copiar para o Whiskey? Os saves do próprio Whiskey são guardados antes."),
    );
    (message(hwnd, &ask, MB_ICONQUESTION) == IDYES).then_some(found)
}

// --- Playing --------------------------------------------------------------------------------

/// Before a start: what an earlier version's `options.ini` carries over to the game's settings
/// ([`system::carried_over`]), written there once, `options.ini` saved without it. Only before a
/// start, so that a screenshot or a look at the pages writes nothing.
fn carry_over(a: &mut App) {
    match system::carry_over(&mut a.options, &a.layout.data()) {
        Ok(true) => a.save(),
        Ok(false) => {}
        Err(e) => a.note = e,
    }
    a.title_now();
}

/// Starts the game with this PC's card as the layer takes it: its video memory, and whether it is
/// AMD's.
fn start_game(a: &App) -> Result<std::process::Child, String> {
    let pc = a.pc.as_ref();
    play::start(&a.layout, &a.options, pc.map(|p| p.vram_mb), pc.is_some_and(|p| p.amd))
}

/// Waits for the game `child` to end, starting it again where the graphics driver's compiler
/// crashed on one of its pipelines (seen on AMD cards: the next start leaves that one out), its
/// log of the crash kept beside the new one. The exit code, whether it failed, how many times it
/// was started again, and how long the last run lasted.
fn wait_for_game(mut child: std::process::Child, again: &dyn Fn(u32) -> Result<std::process::Child, String>) -> (i32, bool, u32, Duration) {
    let mut restarts = 0;
    loop {
        let began = Instant::now();
        let status = child.wait();
        let code = status.as_ref().ok().and_then(|s| s.code()).unwrap_or(-1);
        let failed = status.as_ref().is_ok_and(|s| !s.success());
        if failed
            && restarts < DRIVER_RESTARTS
            && let Ok(next) = again(restarts + 1)
        {
            restarts += 1;
            child = next;
            continue;
        }
        return (code, failed, restarts, began.elapsed());
    }
}

/// Starts the game and waits for its end on a thread of its own.
fn play(hwnd: HWND) {
    let started = app(|a| {
        if !a.can_play() {
            return None;
        }
        a.check_now();
        let blocking: Vec<&str> = a.checks.iter().flatten().filter(|p| p.blocking).map(|p| p.text.as_str()).collect();
        if !blocking.is_empty() {
            return Some(Err(format!("{}\n\n{}", tr("The game cannot start:", "O jogo não pode abrir:"), blocking.join("\n\n"))));
        }
        a.seed_now();
        carry_over(a);
        Some(start_game(a).map(|child| {
            a.running = true;
            a.note = tr("The game is running. In the game: F9 performance, F10 settings.", "O jogo está rodando. No jogo: F9 desempenho, F10 ajustes.").to_owned();
            (child, a.options.after_launch)
        }))
    });
    match started {
        None => {}
        Some(Err(why)) => {
            message(hwnd, &why, MB_ICONERROR);
        }
        Some(Ok((child, after))) => {
            repaint();
            // SAFETY: the app's own window.
            unsafe {
                match after {
                    AfterLaunch::Minimize => ShowWindow(hwnd, SW_MINIMIZE),
                    // Closed for the user; the app stays until the game ends, for its log and its time.
                    AfterLaunch::Close => ShowWindow(hwnd, SW_HIDE),
                    AfterLaunch::Keep => 0,
                };
            }
            let began = Instant::now();
            let day = saves::stamp().chars().take(10).collect::<String>();
            std::thread::spawn(move || {
                let again = |n: u32| {
                    if !app(|a| play::driver_crashed(&a.layout)) {
                        return Err(String::new());
                    }
                    let next = app(|a| {
                        let _ = std::fs::copy(a.layout.log(), a.layout.logs().join("play-driver-crash.log"));
                        start_game(a).inspect(|_| {
                            a.note = format!(
                                "{} ({n}/{DRIVER_RESTARTS}).",
                                tr("The graphics driver crashed on one of the game's shaders: started again without it", "O driver de vídeo travou em um shader do jogo: aberto de novo sem ele")
                            );
                        })
                    });
                    repaint();
                    next
                };
                let (code, failed, restarts, last) = wait_for_game(child, &again);
                let quick = failed && last < FAILED_START;
                app(|a| {
                    a.running = false;
                    a.check_now();
                    a.title_now();
                    let data = a.layout.data();
                    a.stats.add(&data, &day, began.elapsed().as_secs());
                    a.note = if failed && restarts == DRIVER_RESTARTS {
                        format!(
                            "{} {DRIVER_RESTARTS} {}",
                            tr("The graphics driver crashed on the game's shaders", "O driver de vídeo travou nos shaders do jogo"),
                            tr("times: update it, then PLAY goes on.", "vezes: atualize o driver, e o JOGAR continua.")
                        )
                    } else if quick {
                        format!("{} ({:#x}).", tr("The game stopped as it started", "O jogo parou ao abrir"), code as u32)
                    } else {
                        tr("The game ended.", "O jogo terminou.").to_owned()
                    };
                });
                post(GAME_ENDED, code as u32 as usize, isize::from(quick));
            });
        }
    }
}

/// `Whiskey.exe --play`: the game started as PLAY starts it, without the window. What stops it is
/// said in a message.
fn quick_play(mut a: App) -> Result<(), String> {
    let found = find::game(&a.options.game_dir, &a.layout.here).ok_or(tr(
        "The game was not found. Open Whiskey and choose its folder.",
        "O jogo não foi encontrado. Abra o Whiskey e escolha a pasta dele.",
    ))?;
    a.options.game_dir = found.to_string_lossy().into_owned();
    a.game = GameState::Found;
    a.pc = Some(system::pc());
    a.check_now();
    let blocking: Vec<&str> = a.checks.iter().flatten().filter(|p| p.blocking).map(|p| p.text.as_str()).collect();
    if !blocking.is_empty() {
        return Err(format!("{}\n\n{}", tr("The game cannot start:", "O jogo não pode abrir:"), blocking.join("\n\n")));
    }
    carry_over(&mut a);
    let child = start_game(&a)?;
    let began = Instant::now();
    let day = saves::stamp().chars().take(10).collect::<String>();
    let again = |_: u32| {
        if !play::driver_crashed(&a.layout) {
            return Err(String::new());
        }
        let _ = std::fs::copy(a.layout.log(), a.layout.logs().join("play-driver-crash.log"));
        start_game(&a)
    };
    let (code, failed, _, last) = wait_for_game(child, &again);
    let data = a.layout.data();
    a.stats.add(&data, &day, began.elapsed().as_secs());
    if failed && last < FAILED_START {
        return Err(format!(
            "{} ({:#x}).\n\n{} {}",
            tr("The game stopped as it started", "O jogo parou ao abrir"),
            code as u32,
            tr("Its log is", "O log está em"),
            a.layout.log().display()
        ));
    }
    Ok(())
}

// --- What a click does ----------------------------------------------------------------------

/// The value after (or, `back`, before) `now` among `values`, around.
fn around<T: PartialEq + Clone>(values: &[T], now: &T, back: bool) -> T {
    let at = values.iter().position(|v| v == now).unwrap_or(0);
    let n = values.len();
    values[if back { (at + n - 1) % n } else { (at + 1) % n }].clone()
}

/// The next (or, `back`, the previous) value of the option `id` shows. Whether it was one of
/// `options.ini`'s.
fn step(o: &mut Options, id: Id, back: bool) -> bool {
    match id {
        Id::Console => o.series_s = !o.series_s,
        Id::Resolution => {
            let mut sizes: Vec<Option<String>> = vec![None];
            sizes.extend(RESOLUTIONS.iter().map(|s| Some((*s).to_owned())));
            o.resolution = around(&sizes, &o.resolution, back);
        }
        Id::Display => o.fullscreen = !o.fullscreen,
        Id::FrameRate => o.frame_rate = around(&FRAME_RATES, &o.frame_rate, back),
        Id::Vsync => o.vsync = !o.vsync,
        Id::Vrr => o.vrr = !o.vrr,
        Id::TriggerStrength => o.trigger_strength = around(&[0, 1, 2], &o.trigger_strength.min(2), back),
        Id::DlssPreset => o.dlss_preset = around(&DLSS_PRESETS, &o.dlss_preset, back),
        Id::RayTracing => o.ray_tracing = around(&RAY_TRACING, &o.ray_tracing, back),
        Id::TextureBudget => {
            let mut budgets: Vec<Option<u64>> = vec![None];
            budgets.extend(STREAM_BUDGETS.iter().map(|&mb| Some(mb)));
            o.stream_budget = around(&budgets, &o.stream_budget, back);
        }
        Id::MipBias => o.mip_bias = around(&[MipBias::Off, MipBias::Soft, MipBias::Auto], &o.mip_bias, back),
        Id::Anisotropy => o.anisotropy = around(&ANISOTROPY, &o.anisotropy, back),
        Id::FastMath => o.fast_math = around(&[0, 1, 2], &o.fast_math.min(2), back),
        Id::ShaderWait => o.shader_wait = around(&[ShaderWait::Auto, ShaderWait::Every, ShaderWait::Needed], &o.shader_wait, back),
        Id::RecordPriority => o.record_priority = !o.record_priority,
        Id::RecordingThreads => o.recording_threads_auto = !o.recording_threads_auto,
        Id::AmdCompatibility => o.amd_compatibility = !o.amd_compatibility,
        Id::Priority => o.priority = around(&[Priority::Normal, Priority::High], &o.priority, back),
        Id::PerformancePanel => o.performance_panel = !o.performance_panel,
        Id::Intro => o.intro = !o.intro,
        Id::AfterLaunch => o.after_launch = around(&[AfterLaunch::Minimize, AfterLaunch::Close, AfterLaunch::Keep], &o.after_launch, back),
        Id::Addons => {
            let mut sets: Vec<Vec<String>> = vec![Vec::new()];
            sets.extend(ADDONS.iter().map(|(n, _, _)| vec![(*n).to_owned()]));
            sets.push(ADDONS.iter().map(|(n, _, _)| (*n).to_owned()).collect());
            o.licenses = around(&sets, &o.licenses, back);
        }
        Id::MouseKeyboard => o.mouse_keyboard = !o.mouse_keyboard,
        Id::AudioThreads => o.audio_threads = !o.audio_threads,
        Id::ModsOn => o.mods = !o.mods,
        Id::ModsUpdate => o.update_mods = !o.update_mods,
        Id::PadSymbols => o.pad_symbols = around(&[PadSymbols::Auto, PadSymbols::Xbox, PadSymbols::PlayStation], &o.pad_symbols, back),
        Id::AdaptiveTriggers => o.adaptive_triggers = !o.adaptive_triggers,
        Id::Haptics => o.haptics = !o.haptics,
        Id::Touchpad => o.touchpad = around(&[Touchpad::On, Touchpad::Map, Touchpad::Split, Touchpad::Off], &o.touchpad, back),
        Id::VibrationFollowsInput => o.vibration_follows_input = !o.vibration_follows_input,
        Id::SwapFaceButtons => o.swap_face_buttons = !o.swap_face_buttons,
        Id::StickCurve => o.stick_curve = around(&[StickCurve::Default, StickCurve::Smooth, StickCurve::SmoothAim], &o.stick_curve, back),
        Id::AutoUpdate => o.check_updates = !o.check_updates,
        Id::Language => o.language = around(&[Language::Auto, Language::English, Language::Portuguese], &o.language, back),
        _ => return false,
    }
    true
}

/// What a click on the part `part` of the row `id` does.
fn act(hwnd: HWND, id: Id, part: Part) {
    let back = part == Part::Back;
    // While the game runs its settings file is F10's (`ui::writes_title_settings`): the row is
    // shown disabled, and a quick option for it does nothing either.
    if ui::writes_title_settings(id) && app(|a| a.running) {
        return;
    }
    // An option of `options.ini`: its next value, saved at once.
    if app(|a| {
        let before = a.options.ray_tracing;
        let stepped = step(&mut a.options, id, back);
        if stepped {
            // Cleared first, so that what the steps below and the save say stays.
            a.note.clear();
            // The game's minimum is in the game's settings: written there, or put back, before
            // the save, which holds what is kept to put back.
            if id == Id::RayTracing {
                a.ray_tracing_now(before);
            }
            a.save();
            lang::set(a.options.language);
            // The cap's step goes to the game's settings, where F10 changes it too.
            if id == Id::FrameRate {
                let fps = options::game_frame_rate(a.options.frame_rate).to_string();
                if let Err(e) = system::set_title_value(&a.layout.data(), a.title_id(), "picture", "frame_rate", &fps) {
                    a.note = e;
                }
            }
        }
        stepped
    }) {
        return;
    }
    // A setting of the game's own.
    if let Some((section, key, values)) = ui::title_values(id) {
        app(|a| {
            let now = a.title.iter().find(|(k, _)| *k == key).map_or("default", |(_, v)| v.as_str());
            // FSR's frame generation makes one picture to each frame: 3x and 4x are NVIDIA's.
            let values = if id == Id::FrameGeneration && !a.pc.as_ref().is_some_and(|p| p.nvidia) {
                &values[..ui::FRAME_GENERATION_ELSEWHERE]
            } else {
                values
            };
            let next = ui::next_title_value(values, now, back);
            let (data, title) = (a.layout.data(), a.title_id());
            match system::set_title_value(&data, title, section, key, next) {
                Ok(()) => a.note.clear(),
                Err(e) => a.note = e,
            }
            a.title_now();
        });
        return;
    }
    match id {
        Id::Preset => app(|a| {
            let now = Preset::of(&a.options, &a.title);
            let next = match now {
                Some(p) => around(&PRESETS, &p, back),
                None => a.preset,
            };
            next.apply(&mut a.options);
            a.save();
            let (data, title) = (a.layout.data(), a.title_id());
            for (section, key, value) in next.title_keys() {
                if let Err(e) = system::set_title_value(&data, title, section, key, value) {
                    a.note = e;
                }
            }
            a.title_now();
        }),
        Id::Shortcut => {
            let made = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
                shortcut::make(&exe, tr("Whiskey - Play", "Whiskey - Jogar"), tr("Starts the game with Whiskey", "Abre o jogo com o Whiskey"))
            });
            app(|a| {
                a.note = match made {
                    Ok(_) => tr("The shortcut is on your desktop.", "O atalho está na sua área de trabalho.").to_owned(),
                    Err(e) => e,
                }
            });
        }
        Id::ExtraArgs => {
            let file = app(|a| {
                a.save();
                a.layout.options()
            });
            open(hwnd, &file, Some("notepad.exe"));
            app(|a| a.note = tr("Edit it with Whiskey closed, or it is written over.", "Edite com o Whiskey fechado, senão ele grava por cima.").to_owned());
        }
        Id::GameFolder => {
            if app(|a| a.running) {
                return;
            }
            if let Some(dir) = pick_game(hwnd) {
                app(|a| {
                    a.options.game_dir = dir.to_string_lossy().into_owned();
                    a.game = GameState::Found;
                    a.save();
                    a.seed_now();
                    a.title_now();
                });
            }
        }
        Id::Bindings => {
            let file = app(|a| a.layout.bindings());
            if !file.is_file() {
                let _ = std::fs::write(&file, play::DEFAULT_BINDINGS);
            }
            open(hwnd, &file, Some("notepad.exe"));
        }
        Id::Mod(i) => mod_action(hwnd, i, part),
        Id::ModsFolder => {
            let dir = app(|a| a.folder("mods"));
            let _ = std::fs::create_dir_all(&dir);
            open(hwnd, &dir, None);
        }
        Id::ImportSaves | Id::Transfer => import_saves(),
        Id::BackupSaves => app(|a| {
            let ours = saves::ours(&a.layout.data(), a.title_id());
            a.note = match saves::backup(&ours, &saves::stamp()) {
                Ok(Some(to)) => format!("{} data\\{}.", tr("Saves copied to", "Saves copiados para"), relative(&to)),
                Ok(None) => tr("There are no saves yet.", "Ainda não há saves.").to_owned(),
                Err(e) => e,
            };
        }),
        Id::OpenSaves => {
            let dir = app(|a| a.layout.data().join(format!("{:08X}", a.title_id())));
            let _ = std::fs::create_dir_all(&dir);
            open(hwnd, &dir, None);
        }
        Id::DriverVersion => {
            let nvidia = app(|a| a.pc.as_ref().is_some_and(|p| p.nvidia));
            open_address(hwnd, if nvidia { "https://www.nvidia.com/Download/index.aspx" } else { "https://www.amd.com/en/support/download/drivers.html" });
        }
        Id::Check => {
            let checks = app(|a| {
                a.check_now();
                a.checks.clone().unwrap_or_default()
            });
            if checks.is_empty() {
                app(|a| a.note = tr("No problem found.", "Nenhum problema encontrado.").to_owned());
            } else {
                let list: Vec<String> = checks
                    .iter()
                    .map(|p| format!("{} {}", if p.blocking { tr("[stops the game]", "[impede o jogo]") } else { "-" }, p.text))
                    .collect();
                message(hwnd, &list.join("\n\n"), MB_ICONINFORMATION);
            }
        }
        Id::Libraries => download_all(),
        Id::DriverSetting => set_driver(),
        Id::Version => match app(|a| a.updates.newer().cloned()) {
            Some(release) => install_version(hwnd, release),
            None => {
                std::thread::spawn(|| ask_github(true));
            }
        },
        Id::Versions => list_versions(),
        Id::Release(i) => {
            let Some(release) = app(|a| a.updates.list.get(i).cloned()) else { return };
            if back || update::package(&release).is_none() {
                open_address(hwnd, &release.page);
            } else {
                install_version(hwnd, release);
            }
        }
        Id::Background => {
            if back {
                app(|a| {
                    picture::clear(&a.layout.here);
                    a.background = None;
                    a.background_number += 1;
                    a.note = tr("Background removed.", "Fundo removido.").to_owned();
                });
            } else if let Some(chosen) = pick_background(hwnd) {
                set_background(chosen);
            }
        }
        Id::Logs => {
            let logs = app(|a| a.layout.logs());
            let _ = std::fs::create_dir_all(&logs);
            open(hwnd, &logs, None);
        }
        Id::OpenFolder => open(hwnd, &app(|a| a.layout.here.clone()), None),
        Id::Cache => {
            let ask = tr(
                "Empty the caches?\n\nThe translated shaders, the compiled pipelines and the decompressed game data are deleted. Nothing of yours is lost, but the next start prepares everything again, which can take 15 to 30 minutes.",
                "Esvaziar os caches?\n\nOs shaders traduzidos, os pipelines compilados e os dados descomprimidos do jogo são apagados. Nada seu se perde, mas a próxima abertura prepara tudo de novo, o que pode levar de 15 a 30 minutos.",
            );
            if message_with(hwnd, ask, MB_YESNO | MB_ICONWARNING) == IDYES {
                let cache = app(|a| {
                    a.cache_mb = None;
                    a.folder("cache")
                });
                std::thread::spawn(move || {
                    let done = std::fs::remove_dir_all(&cache);
                    let mb = folder_mb(&cache);
                    app(|a| {
                        a.cache_mb = Some(mb);
                        a.note = match done {
                            Ok(()) => tr("Caches emptied.", "Caches esvaziados.").to_owned(),
                            Err(e) => format!("{} {e}", tr("The caches could not be emptied:", "Os caches não puderam ser esvaziados:")),
                        };
                    });
                    repaint();
                });
            }
        }
        Id::Exclusions => {
            if back {
                let cache = app(|a| a.folder("cache"));
                let _ = std::fs::create_dir_all(&cache);
                open(hwnd, &cache, None);
            } else {
                open_windows_security(hwnd);
            }
        }
        Id::Report => open_address(hwnd, &format!("{}/issues/new/choose", brand::WEBSITE)),
        Id::Discuss => open_address(hwnd, &format!("{}/discussions", brand::WEBSITE)),
        Id::Source => open_address(hwnd, brand::WEBSITE),
        Id::Credits => {
            let file = app(|a| a.folder("CREDITS.md"));
            if file.is_file() { open(hwnd, &file, Some("notepad.exe")) } else { open_address(hwnd, &format!("{}/blob/main/CREDITS.md", brand::WEBSITE)) }
        }
        Id::Bundle => {
            let made = app(|a| {
                let checks: Vec<String> = a.checks.iter().flatten().map(|p| p.text.clone()).collect();
                support::make(&a.layout, a.pc.as_ref(), update::VERSION, &checks, &saves::stamp())
            });
            match made {
                Ok(zip) => {
                    support::reveal(&zip);
                    app(|a| a.note = tr("The bundle is ready: attach it to your report.", "O pacote está pronto: anexe ao seu relato.").to_owned());
                }
                Err(e) => app(|a| a.note = e),
            }
        }
        _ => {}
    }
}

/// Installs, updates or removes the mod `i` of the catalogue: the mods it needs first. One the
/// launcher does not install itself is opened on its page.
fn mod_action(hwnd: HWND, i: usize, part: Part) {
    let Some(entry) = mods::CATALOG.get(i) else { return };
    if app(|a| a.running || a.mods.busy.is_some()) {
        return;
    }
    let installed = app(|a| a.mods.state(entry).is_installed());
    if !entry.installs() && !installed {
        open_address(hwnd, &entry.page());
        return;
    }
    if installed && part == Part::Back {
        let ask = format!("{} {}?", tr("Remove", "Remover"), entry.name);
        if message(hwnd, &ask, MB_ICONQUESTION) == IDYES {
            app(|a| {
                mods::remove(&a.mods, entry.id, &a.layout.here);
                a.mods.installed.remove(entry.id);
                a.note = match a.mods.write(&a.layout.here) {
                    Ok(()) => format!("{} {}.", entry.name, tr("removed", "removido")),
                    Err(e) => e,
                };
            });
        }
        return;
    }
    if !installed {
        let ask = format!(
            "{} {}?\n\n{}\n\nhttps://github.com/{}",
            tr("Install", "Instalar"),
            entry.name,
            tr(
                "It is another author's program, downloaded from that author's own releases on GitHub. Whiskey does not make or check it: install it only if you trust it.",
                "É um programa de outro autor, baixado dos lançamentos desse autor no GitHub. O Whiskey não faz nem confere esse programa: instale só se você confia.",
            ),
            entry.repository,
        );
        if message(hwnd, &ask, MB_ICONQUESTION) != IDYES {
            return;
        }
    }
    app(|a| a.mods.busy = Some((entry.id, tr("starting", "iniciando").to_owned())));
    repaint();
    // What it needs and is not installed comes first.
    let mut queue: Vec<&'static mods::Entry> = Vec::new();
    for need in entry.needs {
        if let Some(needed) = mods::CATALOG.iter().find(|e| e.id == *need)
            && !app(|a| a.mods.installed.contains_key(needed.id))
        {
            queue.push(needed);
        }
    }
    queue.push(entry);
    std::thread::spawn(move || install_mods(queue));
}

/// Installs the newest release of each mod of `queue`, in turn, stopping at the first that
/// fails; `mods.busy` is set by the caller and cleared here.
fn install_mods(queue: Vec<&'static mods::Entry>) {
    let mut note = String::new();
    for each in queue {
        let progress = |text: String| {
            app(|a| a.mods.busy = Some((each.id, format!("{}: {text}", each.name))));
            repaint();
        };
        progress(tr("asking GitHub", "consultando o GitHub").to_owned());
        let here = app(|a| a.layout.here.clone());
        let done = github::latest(each.repository).and_then(|release| {
            // Read under the lock, installed outside it: a download takes a while.
            let mods = app(|a| mods::Mods { installed: a.mods.installed.clone(), ..Default::default() });
            mods::install(&mods, each, &release, &here, &progress).map(|installed| (release, installed))
        });
        match done {
            Ok((release, installed)) => {
                note = app(|a| {
                    a.mods.installed.insert(each.id.to_owned(), installed);
                    a.mods.latest.insert(each.id.to_owned(), release.clone());
                    match a.mods.write(&a.layout.here) {
                        Ok(()) => format!("{} {} {}.", each.name, release.tag, tr("installed", "instalado")),
                        Err(e) => e,
                    }
                });
            }
            Err(e) => {
                note = format!("{}: {e}", each.name);
                break;
            }
        }
    }
    app(|a| {
        a.mods.busy = None;
        a.note = note;
    });
    repaint();
}

fn click(hwnd: HWND, hit: Hit) {
    match hit {
        Hit::Play => play(hwnd),
        Hit::Nav(page) => app(|a| {
            if a.page != page {
                a.page_from = Some((a.page, Instant::now()));
                a.section = None;
            }
            a.page = page;
            a.note.clear();
            if page == Page::Controller {
                a.pads = pad::connected();
            }
        }),
        // SAFETY: the app's own window.
        Hit::Minimize => unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
        },
        // SAFETY: the app's own window.
        Hit::Maximize => unsafe {
            ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
        },
        // SAFETY: the app's own window; a posted message.
        Hit::Close => unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        },
        Hit::Chip(i) => act(hwnd, ui::CHIP_ROWS[i], Part::Next),
        Hit::Status(0) => act(hwnd, Id::GameFolder, Part::Next),
        Hit::Status(2) => download_all(),
        Hit::Status(3) => set_driver(),
        Hit::Status(4) => act(hwnd, Id::Check, Part::Next),
        Hit::Status(_) => {}
        Hit::Update => {
            if let Some(release) = app(|a| a.updates.newer().cloned()) {
                install_version(hwnd, release);
            }
        }
        Hit::Row(id, part) => {
            app(|a| a.changed = Some((id, part, Instant::now())));
            act(hwnd, id, part);
        }
        Hit::Section(i) => {
            // From where the rows are on the screen, though they are still gliding.
            let (from, to) = with_canvas(|c| app(|a| (ui::scroll_shown(c, a), ui::section_scroll(c, a, i))));
            app(|a| {
                a.glide = Some((from, Instant::now()));
                a.scroll[a.page.index()] = to;
                a.section = Some(i);
            });
        }
        Hit::CloseIntro => close_intro(hwnd),
    }
}

// --- Windows' own boxes ---------------------------------------------------------------------

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn message_with(hwnd: HWND, text: &str, kind: u32) -> i32 {
    let (text, title) = (wide(text), wide(TITLE));
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), kind) }
}

fn message(hwnd: HWND, text: &str, icon: u32) -> i32 {
    message_with(hwnd, text, if icon == MB_ICONQUESTION { MB_YESNO } else { MB_OK } | icon)
}

/// A question with Yes, No and Cancel: the button pressed.
fn ask_three(hwnd: HWND, text: &str) -> i32 {
    message_with(hwnd, text, MB_YESNOCANCEL | MB_ICONQUESTION)
}

/// Opens `what` (a folder, or a file with the program `with`) the way Explorer would.
fn open(hwnd: HWND, what: &Path, with: Option<&str>) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let verb = wide("open");
    let (file, params) = match with {
        Some(program) => (wide(program), Some(wide(&format!("\"{}\"", what.display())))),
        None => (wide(&what.to_string_lossy()), None),
    };
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe {
        ShellExecuteW(hwnd, verb.as_ptr(), file.as_ptr(), params.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()), std::ptr::null(), 1)
    };
}

/// Opens a web address in the user's browser: only an `https://` one.
fn open_address(hwnd: HWND, address: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    if !address.starts_with("https://") {
        return;
    }
    let (verb, address) = (wide("open"), wide(address));
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe { ShellExecuteW(hwnd, verb.as_ptr(), address.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
}

/// Opens Windows Security at its virus and threat protection settings, where the player can add
/// an exclusion by hand. Only this one fixed address: the launcher adds none itself.
fn open_windows_security(hwnd: HWND) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let (verb, address) = (wide("open"), wide("windowsdefender://threatsettings"));
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe { ShellExecuteW(hwnd, verb.as_ptr(), address.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
}

/// Windows' folder box with `title`: the folder chosen.
fn pick_folder(hwnd: HWND, title: &str) -> Option<PathBuf> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
    use windows_sys::Win32::UI::Shell::{BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW};
    let title = wide(title);
    let info = BROWSEINFOW { hwndOwner: hwnd, lpszTitle: title.as_ptr(), ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE, ..Default::default() };
    let mut path = [0u16; 1024];
    // SAFETY: the window's thread; the structure and the buffers it points to outlive the calls;
    // the item list the box returns is freed once read.
    let read = unsafe {
        // The box's newer style needs COM on this thread (a second start only counts one more).
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let list = SHBrowseForFolderW(&info);
        if list.is_null() {
            return None;
        }
        let read = SHGetPathFromIDListW(list, path.as_mut_ptr());
        CoTaskMemFree(Some(list as *const std::ffi::c_void));
        read
    };
    let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    (read != 0 && len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..len])))
}

/// Windows' open-file box with `filter` (pairs of a name and its patterns, each ended by a NUL)
/// and `title`: the file chosen.
fn pick_file(hwnd: HWND, filter: &str, title: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let filter: Vec<u16> = format!("{filter}\0").encode_utf16().collect();
    let title = wide(title);
    let mut file = [0u16; 1024];
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
        // SAFETY: a plain C structure, all its other fields zero (none).
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: the structure and the buffers it points to outlive the call.
    if unsafe { GetOpenFileNameW(&mut ask) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

/// Asks where the game is, showing only its program. Its folder.
fn pick_game(hwnd: HWND) -> Option<PathBuf> {
    let picked = pick_file(hwnd, &format!("{} ({1})\0{1}\0", tr("Game", "Jogo"), find::GAME_EXE), tr("Where is the game?", "Onde está o jogo?"))?;
    picked.parent().filter(|d| find::holds_game(d)).map(Path::to_path_buf)
}

/// Asks for a background picture.
fn pick_background(hwnd: HWND) -> Option<PathBuf> {
    let patterns: Vec<String> = picture::EXTENSIONS.iter().map(|e| format!("*.{e}")).collect();
    pick_file(hwnd, &format!("{}\0{}\0", tr("Pictures", "Imagens"), patterns.join(";")), tr("Choose a background picture", "Escolha uma imagem de fundo"))
}

/// Makes `chosen` the background (copied beside the app) and shows it, on a thread of its own.
fn set_background(chosen: PathBuf) {
    std::thread::spawn(move || {
        let here = app(|a| a.layout.here.clone());
        let done = picture::set(&here, &chosen).and_then(|copy| picture::load(&copy));
        app(|a| match done {
            Ok(p) => {
                a.background = Some(std::sync::Arc::new(p));
                a.background_number += 1;
                a.note = tr("Background set.", "Fundo definido.").to_owned();
            }
            Err(e) => a.note = e,
        });
        repaint();
    });
}

// --- The first start, and what is new -------------------------------------------------------

/// The first start: everything from an earlier install if one is found, and then what is new
/// ([`intro`]); without one, what the app does. The other questions follow the animation
/// ([`more_first_questions`]).
fn first_questions(hwnd: HWND) {
    let earlier = app(|a| a.earlier_found.take().unwrap_or_default());
    let updated = offer_transfer(hwnd, &earlier, false) == Some(true);
    start_intro(hwnd, if updated { intro::Kind::News } else { intro::Kind::Welcome }, true);
}

/// Shows the animation `kind` over the page, its version noted as seen; with `then_questions` the
/// first start's other questions follow it.
fn start_intro(hwnd: HWND, kind: intro::Kind, then_questions: bool) {
    app(|a| {
        intro::mark(&a.layout.data());
        a.intro = Some(Showing { kind, began: Instant::now(), closing: None, then_questions });
        a.hover = None;
    });
    // SAFETY: the app's own window, on its thread.
    unsafe {
        SetTimer(hwnd, INTRO_TIMER, FRAME_MS, None);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

/// Closes the animation (its button, or a key): its card goes out over [`intro::OUT`], then
/// [`finish_intro`].
fn close_intro(hwnd: HWND) {
    let began = app(|a| match a.intro.as_mut() {
        Some(s) if s.closing.is_none() => {
            s.closing = Some(Instant::now());
            true
        }
        _ => false,
    });
    if began {
        // SAFETY: the app's own window, on its thread.
        unsafe { SetTimer(hwnd, INTRO_TIMER, FRAME_MS, None) };
    }
}

/// Ends the animation once its card is gone, and asks the first start's other questions if they
/// follow it.
fn finish_intro(hwnd: HWND) {
    // SAFETY: the app's own window, on its thread.
    unsafe {
        KillTimer(hwnd, INTRO_TIMER);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    let ended = app(|a| {
        a.hover = None;
        a.intro.take()
    });
    if ended.is_some_and(|s| s.then_questions) {
        more_first_questions(hwnd);
    }
}

/// The first start's questions after the welcome: DLSS, Streamline and FSR (those not brought
/// from an earlier install), then NVIDIA's driver setting.
fn more_first_questions(hwnd: HWND) {
    let (absent, driver) = app(|a| (a.absent.clone(), a.driver));
    if !absent.is_empty() {
        let sizes: Vec<String> =
            libraries::SETS.iter().filter(|s| absent.contains(&s.name)).map(|s| format!("  - {} ({})", s.what, s.size)).collect();
        let ask = format!(
            "{}\n\n{}\n\n{}",
            tr(
                "Download NVIDIA's and AMD's upscaling libraries now, from their own GitHub repositories?",
                "Baixar agora as bibliotecas de upscaling da NVIDIA e da AMD, dos repositórios delas no GitHub?",
            ),
            sizes.join("\n"),
            tr(
                "Without them the game uses its own upscaler, with no DLSS or FSR and no frame generation. They can be downloaded later, on the System page.",
                "Sem elas o jogo usa o upscaler próprio, sem DLSS nem FSR e sem geração de quadros. Dá para baixar depois, na página Sistema.",
            ),
        );
        if message(hwnd, &ask, MB_ICONQUESTION) == IDYES {
            download_all();
        }
    }
    if driver == Some(Driver::NeedsAdmin) {
        let ask = tr(
            "Whiskey needs one setting in NVIDIA's driver for its program: a larger heap for shaders.\n\nOnly an administrator can write it, so Windows asks for administrator rights for this one step. Once written it stays with the driver.\n\nWrite it now?",
            "O Whiskey precisa de um ajuste no driver da NVIDIA para o programa dele: um heap maior para shaders.\n\nSó um administrador pode gravar, então o Windows pede direitos de administrador para este único passo. Depois de gravado ele fica no driver.\n\nGravar agora?",
        );
        if message(hwnd, ask, MB_ICONQUESTION) == IDYES {
            set_driver();
        }
    }
}

// --- The window -----------------------------------------------------------------------------

/// The screen's dots an inch, 96 at least.
fn dpi() -> i32 {
    // SAFETY: a plain query.
    (unsafe { GetDpiForSystem() } as i32).max(96)
}

/// A length at 96 dots an inch in the screen's pixels.
fn scaled(v: i32) -> i32 {
    v * dpi() / 96
}

/// A length in the screen's pixels at 96 dots an inch.
fn unscaled(v: i32) -> i32 {
    v * 96 / dpi()
}

thread_local! {
    /// The picture the window is painted into, kept while its size stays, and the background
    /// drawn at that size.
    static SURFACE: std::cell::RefCell<Option<Surface>> = const { std::cell::RefCell::new(None) };
    static BACKDROP: std::cell::RefCell<Option<ui::Backdrop>> = const { std::cell::RefCell::new(None) };
}

/// `f` with a canvas of the window's size, for measuring text and finding what is where.
fn with_canvas<R>(f: impl FnOnce(&mut Canvas) -> R) -> R {
    SURFACE.with(|cell| {
        let mut held = cell.borrow_mut();
        let surface = held.get_or_insert_with(|| Surface::new(1, 1).expect("a picture to draw into"));
        f(&mut surface.canvas(dpi() as f32 / 96.0))
    })
}

/// Paints the page `a` shows into a picture `w` x `h` pixels and has `shown` take it.
fn paint_into(w: i32, h: i32, a: &App, shown: impl FnOnce(&Surface)) {
    SURFACE.with(|cell| {
        let mut held = cell.borrow_mut();
        if held.as_ref().is_none_or(|s| s.w != w || s.h != h) {
            *held = Surface::new(w, h);
        }
        let Some(surface) = held.as_mut() else { return };
        let scale = w as f32 / a.size.0.max(1) as f32;
        {
            let mut c = surface.canvas(scale);
            BACKDROP.with(|cell| {
                let mut backdrop = cell.borrow_mut();
                let key = (a.background_number, w, h);
                if backdrop.as_ref().is_none_or(|b| b.key != key) {
                    *backdrop = Some(ui::Backdrop::draw(&mut c, key, a.size, a.background.as_deref()));
                }
                if let Some(b) = backdrop.as_ref() {
                    // The home page's holds its whiskey; the others' do not.
                    c.copy(b.of(a.page));
                    ui::paint(&mut c, a, b.of(a.page));
                }
            });
        }
        shown(surface);
    });
}

/// `Whiskey.exe --screenshot <page> <file.bmp> [width height]`: the page drawn into a file with
/// this PC's parts and a game as found, for the project's pictures and for checking a change to
/// the pages without clicking through them.
fn screenshot(mut a: App, args: &[String]) -> Result<(), String> {
    let page = args.first().map(String::as_str).unwrap_or("home");
    let file = args.get(1).ok_or("--screenshot <page> <file.bmp> [width height]")?;
    let number = |i: usize, or: i32| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
    a.size = (number(2, ui::FIRST_SIZE.0), number(3, ui::FIRST_SIZE.1));
    a.page = match page {
        "graphics" => Page::Graphics,
        "game" => Page::Game,
        "controller" => Page::Controller,
        "mods" => Page::Mods,
        "saves" => Page::Saves,
        "system" => Page::System,
        "help" => Page::Help,
        _ => Page::Home,
    };
    let pc = system::pc();
    a.preset = Preset::for_pc(pc.vram_mb, pc.ram_mb);
    a.pc = Some(pc);
    a.check_now();
    a.game = GameState::Found;
    if a.options.game_dir.is_empty() {
        a.options.game_dir = "D:\\Games\\Title".to_owned();
    }
    a.driver = Some(if a.pc.as_ref().is_some_and(|p| p.nvidia) { Driver::Set } else { Driver::NotNvidia });
    a.pads = pad::connected();
    a.cache_mb = Some(folder_mb(&a.folder("cache")));
    a.updates.checked = true;
    if let Some(picture) = picture::file(&a.layout.here).and_then(|f| picture::load(&f).ok()) {
        a.background = Some(std::sync::Arc::new(picture));
    }
    if page == "welcome" {
        a.intro = Some(Showing { kind: intro::Kind::Welcome, began: Instant::now() - Duration::from_secs(10), closing: None, then_questions: false });
    }
    let (w, h) = (scaled(a.size.0), scaled(a.size.1));
    let mut written = Err("the page could not be drawn".to_owned());
    paint_into(w, h, &a, |surface| written = std::fs::write(file, surface.bmp()).map_err(|e| format!("{file}: {e}")));
    written
}

/// The window's outer size for a client area of `client` at 96 dots an inch, in pixels.
fn outer(client: (i32, i32)) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: scaled(client.0), bottom: scaled(client.1) };
    // SAFETY: a plain computation on our rectangle.
    unsafe { AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, 0) };
    // The page takes the title bar's place: only the frame at the sides and the bottom is added.
    (r.right - r.left, scaled(client.1) + r.bottom - scaled(client.1))
}

/// The frame's thickness where the window is sized by its edge, in pixels.
fn frame() -> (i32, i32) {
    // SAFETY: plain queries.
    unsafe {
        let pad = GetSystemMetrics(SM_CXPADDEDBORDER);
        (GetSystemMetrics(SM_CXSIZEFRAME) + pad, GetSystemMetrics(SM_CYSIZEFRAME) + pad)
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = || ((lparam & 0xFFFF) as i16 as i32, (lparam >> 16 & 0xFFFF) as i16 as i32);
    // SAFETY: the window's own procedure, on its thread.
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
            // The page takes the title bar's place: the frame Windows keeps is the one at the
            // sides and the bottom (where the window is sized), and none at the top. Maximized,
            // the window reaches past the screen by its frame all round, the top too.
            WM_NCCALCSIZE if wparam != 0 => {
                let params = lparam as *mut NCCALCSIZE_PARAMS;
                let top = (*params).rgrc[0].top;
                let answer = DefWindowProcW(hwnd, msg, wparam, lparam);
                (*params).rgrc[0].top = top + if IsZoomed(hwnd) != 0 { frame().1 } else { 0 };
                return answer;
            }
            WM_NCHITTEST => {
                let answer = DefWindowProcW(hwnd, msg, wparam, lparam);
                if answer != HTCLIENT as isize {
                    return answer;
                }
                let (x, y) = point();
                let mut at = POINT { x, y };
                ScreenToClient(hwnd, &mut at);
                let mut client: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut client);
                // The top edge sizes the window, as the frame's other edges do.
                if IsZoomed(hwnd) == 0 && at.y < frame().1 {
                    let corner = frame().0 * 2;
                    return if at.x < corner {
                        HTTOPLEFT
                    } else if at.x >= client.right - corner {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    } as isize;
                }
                // The bar drags the window (and a double click maximizes it), but for its buttons.
                if with_canvas(|c| app(|a| ui::on_caption(c, a, unscaled(at.x), unscaled(at.y)))) {
                    return HTCAPTION as isize;
                }
                return HTCLIENT as isize;
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut client: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut client);
                let (w, h) = (client.right.max(1), client.bottom.max(1));
                // Drawn off screen and copied over, so nothing flickers.
                let guard = APP.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(a) = guard.as_ref() {
                    paint_into(w, h, a, |surface| surface.show(dc));
                }
                drop(guard);
                EndPaint(hwnd, &ps);
                return 0;
            }
            WM_SIZE => {
                let (w, h) = point();
                if w > 0 && h > 0 {
                    app(|a| {
                        a.size = (unscaled(w), unscaled(h));
                        a.maximized = wparam == 2;
                    });
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                return 0;
            }
            WM_GETMINMAXINFO => {
                let info = lparam as *mut MINMAXINFO;
                if !info.is_null() {
                    let (w, h) = outer(ui::LEAST_SIZE);
                    (*info).ptMinTrackSize.x = w;
                    (*info).ptMinTrackSize.y = h;
                }
                return 0;
            }
            WM_DROPFILES => {
                let drop = wparam as HDROP;
                let mut name = [0u16; 1024];
                let len = DragQueryFileW(drop, 0, name.as_mut_ptr(), name.len() as u32) as usize;
                DragFinish(drop);
                if len > 0 {
                    set_background(PathBuf::from(String::from_utf16_lossy(&name[..len.min(name.len())])));
                }
                return 0;
            }
            // A pad plugged in or taken away: the Controller page's list is read again.
            WM_DEVICECHANGE => {
                if app(|a| a.page == Page::Controller) {
                    std::thread::spawn(|| {
                        // Windows lists a new device a moment after it says one came.
                        std::thread::sleep(Duration::from_millis(600));
                        let pads = pad::connected();
                        app(|a| a.pads = pads);
                        repaint();
                    });
                }
            }
            REPAINT => {
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            RESTART => {
                let here = app(|a| a.layout.here.clone());
                match update::restart(&here) {
                    Ok(()) => {
                        DestroyWindow(hwnd);
                    }
                    Err(e) => {
                        app(|a| {
                            a.updates.working = None;
                            a.note = e;
                        });
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                return 0;
            }
            WM_TIMER if wparam == MOTION_TIMER => {
                if !app(|a| ui::moving(a)) {
                    KillTimer(hwnd, MOTION_TIMER);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            // A setting of Windows' changed: its animations may have been turned on or off.
            WM_SETTINGCHANGE => {
                app(|a| a.motion = ui::motion_on());
            }
            WM_TIMER if wparam == HOVER_TIMER => {
                if app(|a| a.hover.is_none() || a.hover_since.elapsed() >= ui::HOVER) {
                    KillTimer(hwnd, HOVER_TIMER);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            WM_TIMER if wparam == INTRO_TIMER => {
                // Gone once closed and [`intro::OUT`] later; still moving until it is all in.
                let (gone, moving) = app(|a| match &a.intro {
                    None => (true, false),
                    Some(s) => match s.closing {
                        Some(closed) => (closed.elapsed() >= intro::OUT, true),
                        None => (false, s.began.elapsed() < intro::settled_by(intro::content(s.kind).3.len())),
                    },
                });
                if gone {
                    finish_intro(hwnd);
                } else {
                    // Settled, it waits for its button with no timer: one last paint, all in.
                    if !moving {
                        KillTimer(hwnd, INTRO_TIMER);
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                return 0;
            }
            // Enter, Space or Escape close the animation as its button does.
            WM_KEYDOWN if matches!(wparam, 0x0D | 0x20 | 0x1B) && app(|a| a.intro.is_some()) => {
                close_intro(hwnd);
                return 0;
            }
            FIRST_QUESTIONS => {
                first_questions(hwnd);
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            SAVES_FOUND => {
                offer_saves(hwnd);
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            GAME_ENDED => {
                InvalidateRect(hwnd, std::ptr::null(), 0);
                let closed = app(|a| a.options.after_launch == AfterLaunch::Close);
                if lparam == 1 {
                    ShowWindow(hwnd, if closed { SW_SHOW } else { SW_RESTORE });
                    SetForegroundWindow(hwnd);
                    let ask = format!(
                        "{} ({:#x}).\n\n{}",
                        tr("The game stopped as it started", "O jogo parou ao abrir"),
                        wparam as u32,
                        tr("Open its log?", "Abrir o log?")
                    );
                    if message(hwnd, &ask, MB_ICONQUESTION) == IDYES {
                        let log = app(|a| a.layout.log());
                        open(hwnd, &log, Some("notepad.exe"));
                    }
                } else if closed {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_MOUSEWHEEL => {
                let notches = (wparam >> 16 & 0xFFFF) as i16 as i32;
                let (room, shown) = with_canvas(|c| app(|a| (ui::scroll_room(c, a), ui::scroll_shown(c, a))));
                app(|a| {
                    if a.intro.is_none() {
                        let at = &mut a.scroll[a.page.index()];
                        // From where the rows are shown, should they be gliding.
                        let shown = a.glide.map_or(*at, |_| shown);
                        *at = (shown - notches * 58 / 120).clamp(0, room);
                        a.glide = None;
                        a.section = None;
                        a.hover = None;
                    }
                });
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            // 0x02A3 is WM_MOUSELEAVE.
            WM_MOUSEMOVE | 0x02A3 => {
                let (x, y) = if msg == WM_MOUSEMOVE { point() } else { (-1, -1) };
                let changed = with_canvas(|c| {
                    app(|a| {
                        let over = ui::hit_at(c, a, unscaled(x), unscaled(y));
                        let changed = a.hover != over;
                        if changed {
                            a.hover = over;
                            a.hover_since = Instant::now();
                        }
                        changed
                    })
                });
                if msg == WM_MOUSEMOVE {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut track);
                }
                if changed {
                    SetTimer(hwnd, HOVER_TIMER, FRAME_MS, None);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                return 0;
            }
            WM_SETCURSOR => {
                // Over the client area (HTCLIENT) and something a click acts on: a hand.
                if (lparam & 0xFFFF) == 1 && app(|a| a.hover.is_some()) {
                    SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
                    return 1;
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = point();
                let (x, y) = (unscaled(x), unscaled(y));
                if let Some(hit) = with_canvas(|c| app(|a| ui::hit_at(c, a, x, y))) {
                    click(hwnd, hit);
                    // What the click set moving is carried, frame by frame, until it is still.
                    if app(|a| ui::moving(a)) {
                        SetTimer(hwnd, MOTION_TIMER, FRAME_MS, None);
                    }
                    if WINDOW.load(Ordering::Relaxed) != 0 {
                        with_canvas(|c| app(|a| a.hover = ui::hit_at(c, a, x, y)));
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                return 0;
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                return 0;
            }
            WM_DESTROY => {
                WINDOW.store(0, Ordering::Relaxed);
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

/// Shows the window and runs its messages until it is closed: the page over its whole area, the
/// bar along its top in the title bar's place; resizable and maximizable, first at
/// [`ui::FIRST_SIZE`] (or most of a smaller screen). A picture dropped on it becomes the
/// background. `updated`: it was started by an update, and says what is new.
fn window(updated: bool) {
    // SAFETY: a window of our own class on this thread, with its message loop.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("WhiskeyLauncher");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            hInstance: instance,
            // The program's icon (`build.rs`), on the taskbar.
            hIcon: LoadIconW(instance, ICON as usize as *const u16),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let (screen_w, screen_h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let first = (
            ui::FIRST_SIZE.0.min(unscaled(screen_w) * 9 / 10).max(ui::LEAST_SIZE.0),
            ui::FIRST_SIZE.1.min(unscaled(screen_h) * 85 / 100).max(ui::LEAST_SIZE.1),
        );
        app(|a| a.size = first);
        let (w, h) = outer(first);
        let (x, y) = ((screen_w - w) / 2, (screen_h - h) / 2);
        let title = wide(TITLE);
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x.max(0),
            y.max(0),
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            message(std::ptr::null_mut(), &format!("The window could not be made: {}", std::io::Error::last_os_error()), MB_ICONERROR);
            return;
        }
        WINDOW.store(hwnd as usize, Ordering::Relaxed);
        // A dark frame, as the page is, in the page's own colour where Windows takes one
        // (Windows 11; 34 is DWMWA_BORDER_COLOR).
        let dark: i32 = 1;
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, std::ptr::from_ref(&dark).cast(), size_of::<i32>() as u32);
        let border: u32 = brand::RAISED.colorref();
        DwmSetWindowAttribute(hwnd, 34, std::ptr::from_ref(&border).cast(), size_of::<u32>() as u32);
        // The frame worked out again, now without its title bar.
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        // An install updated in place shows what is new once; a first start shows it, or the
        // welcome, after its question (`first_questions`).
        if app(|a| !a.first_start && (updated || intro::seen(&a.layout.data()).as_deref() != Some(intro::RELEASE))) {
            start_intro(hwnd, intro::Kind::News, false);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each option a row steps through comes back to where it began, both ways, and every value
    /// on the way is one `options.ini` takes.
    #[test]
    fn every_row_cycles_through_its_values() {
        for id in [
            Id::Console,
            Id::Resolution,
            Id::Display,
            Id::FrameRate,
            Id::Vsync,
            Id::Vrr,
            Id::TriggerStrength,
            Id::DlssPreset,
            Id::RayTracing,
            Id::TextureBudget,
            Id::MipBias,
            Id::Anisotropy,
            Id::FastMath,
            Id::ShaderWait,
            Id::RecordPriority,
            Id::RecordingThreads,
            Id::AmdCompatibility,
            Id::Priority,
            Id::PerformancePanel,
            Id::Intro,
            Id::AfterLaunch,
            Id::Addons,
            Id::MouseKeyboard,
            Id::AudioThreads,
            Id::ModsOn,
            Id::ModsUpdate,
            Id::PadSymbols,
            Id::AdaptiveTriggers,
            Id::Haptics,
            Id::Touchpad,
            Id::VibrationFollowsInput,
            Id::SwapFaceButtons,
            Id::StickCurve,
            Id::AutoUpdate,
            Id::Language,
        ] {
            let start = Options::default();
            let mut o = start.clone();
            let mut seen = Vec::new();
            loop {
                seen.push(o.clone());
                assert!(step(&mut o, id, false), "{id:?} is an option");
                assert!(seen.len() <= 12, "{id:?} comes back");
                if o == start {
                    break;
                }
            }
            for _ in 0..seen.len() {
                step(&mut o, id, true);
            }
            assert_eq!(o, start, "{id:?} comes back going the other way");
            assert!(seen.len() >= 2, "{id:?} has more than one value");
            for v in &seen {
                assert_eq!(Options::parse(&v.write_into("")).as_ref(), Ok(v), "{id:?}");
            }
        }
        assert!(!step(&mut Options::default(), Id::Logs, false), "an action is no option");
    }
}
