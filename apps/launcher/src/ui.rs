//! The launcher's pages: where everything is, what a click there does, and how it is drawn.
//!
//! The window is one picture ([`crate::canvas`]) and, in the brand's terms, a glass: a bar along
//! the top with the mark, the pages as tabs (the one shown underlined in amber, as whiskey meets
//! the air) and the window's own buttons; under it the page. The home page holds the whiskey: its
//! lower part is filled amber, and PLAY and the quick options stand in it, with the name and this
//! PC's state above. Every other page is a column of rows, each one option with what it does and
//! a control at its right, grouped in sections that an index at its left jumps to; the rows scroll
//! where the window is short. Every place is worked out from the window's size at 96 dots an inch
//! ([`App::size`]), so the window can be any size from [`LEAST_SIZE`] up.
//!
//! Things move only in answer to a click (a page coming in, a switch going over, the rows gliding
//! to a section), each for a fifth of a second or so, and not at all where Windows' animations are
//! off ([`motion_on`]); once still, nothing is painted until something changes.

use crate::brand::*;
use crate::game_settings::{Page as MenuPage, SETTINGS, Setting, choice_portuguese, portuguese};
use crate::canvas::{Canvas, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_PATH_ELLIPSIS, DT_RIGHT, DT_WORDBREAK, Paint, Rgb};
use crate::lang::tr;
use crate::options::{ADDONS, AfterLaunch, Language, MipBias, PadSymbols, Priority, RayTracing, ShaderWait, StickCurve, Touchpad};
use crate::system::{Driver, Preset};
use crate::{App, GameState, intro, mods, play, update};
use std::time::{Duration, Instant};

/// The window's client area at its first showing, and the least it can be made.
pub const FIRST_SIZE: (i32, i32) = (1180, 730);
pub const LEAST_SIZE: (i32, i32) = (960, 620);
/// The bar along the top: the mark, the pages and the window's buttons.
pub const BAR_H: i32 = 56;
/// A window button's width.
const BUTTON_W: i32 = 46;
/// The space at the left and right of everything under the bar.
const MARGIN: i32 = 56;

/// Windows' symbols used (Segoe MDL2 Assets).
mod symbol {
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const LEFT: char = '\u{E76B}';
    pub const RIGHT: char = '\u{E76C}';
    pub const PLAY: char = '\u{F5B0}';
    pub const UP: char = '\u{E896}';
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Graphics,
    Game,
    Controller,
    Mods,
    Saves,
    System,
    Help,
}

pub const PAGES: [Page; 8] =
    [Page::Home, Page::Graphics, Page::Game, Page::Controller, Page::Mods, Page::Saves, Page::System, Page::Help];

impl Page {
    pub fn index(self) -> usize {
        PAGES.iter().position(|p| *p == self).unwrap_or(0)
    }

    fn name(self) -> &'static str {
        match self {
            Page::Home => tr("Home", "Início"),
            Page::Graphics => tr("Graphics", "Gráficos"),
            Page::Game => tr("Game", "Jogo"),
            Page::Controller => tr("Controller", "Controle"),
            Page::Mods => "Mods",
            Page::Saves => "Saves",
            Page::System => tr("System", "Sistema"),
            Page::Help => tr("Help", "Ajuda"),
        }
    }

    fn about(self) -> &'static str {
        match self {
            Page::Home => "",
            Page::Graphics => tr(
                "The picture, its quality and what it costs. Saved at once; the game's own menu is F10.",
                "A imagem, a qualidade e o custo. Salvo na hora; o menu do próprio jogo é o F10.",
            ),
            Page::Game => tr("How the game starts, where it is, and its sound.", "Como o jogo abre, onde ele está, e o som."),
            Page::Controller => tr(
                "Pads are found by themselves. These choose how they look and feel.",
                "Os controles são reconhecidos sozinhos. Aqui você escolhe a aparência e a resposta.",
            ),
            Page::Mods => tr(
                "Installed and kept up to date by the launcher, each from its author's own releases.",
                "Instalados e atualizados pelo launcher, cada um direto dos lançamentos do autor.",
            ),
            Page::Saves => tr("Bring your saves from another launcher, and keep copies.", "Traga seus saves de outro launcher e guarde cópias."),
            Page::System => tr("This PC, the libraries, versions and the launcher itself.", "Este PC, as bibliotecas, versões e o próprio launcher."),
            Page::Help => tr("Something wrong, or an idea? The community is here.", "Algo errado, ou uma ideia? A comunidade está aqui."),
        }
    }
}

/// A row of a page: which option or action it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Preset,
    Console,
    Resolution,
    Display,
    FrameRate,
    Vsync,
    Vrr,
    Upscaler,
    UpscalerMode,
    Sharpening,
    FrameGeneration,
    Reflex,
    DlssPreset,
    /// An option of the game's own menu (F10), by its place in the layer's table
    /// (`whiskey_game::settings::SETTINGS`): the section "In the game (F10)".
    Title(usize),
    RayTracing,
    TextureBudget,
    MipBias,
    Anisotropy,
    FastMath,
    RecordPriority,
    RecordingThreads,
    ShaderWait,
    AmdCompatibility,
    Priority,
    PerformancePanel,
    Intro,
    AfterLaunch,
    Shortcut,
    ExtraArgs,
    GameFolder,
    Addons,
    MouseKeyboard,
    Bindings,
    AudioThreads,
    PadSymbols,
    AdaptiveTriggers,
    TriggerStrength,
    Haptics,
    Touchpad,
    VibrationFollowsInput,
    SwapFaceButtons,
    StickCurve,
    Pads,
    ModsOn,
    ModsUpdate,
    Mod(usize),
    ModsFolder,
    ImportSaves,
    Transfer,
    BackupSaves,
    OpenSaves,
    Card,
    DriverVersion,
    Check,
    Libraries,
    DriverSetting,
    Version,
    AutoUpdate,
    Versions,
    Release(usize),
    Language,
    Background,
    OpenFolder,
    Logs,
    /// The Help page's Defender row: the cache's folder (quiet), Windows Security (main).
    Exclusions,
    Cache,
    Report,
    Discuss,
    Bundle,
    Source,
    Credits,
}

/// Which part of a row a click was on: its control's left or right half, or the one button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Back,
    Next,
}

/// What a row has at its right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// A value among several: a click on its left half goes back one, on its right half on one.
    Cycle(String),
    Switch(bool),
    Button(String),
    /// A quiet button and the main one (`Part::Back` and `Part::Next`).
    Buttons(String, String),
    /// Only a value to read.
    Value(String),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: Id,
    pub name: String,
    pub hint: String,
    pub control: Control,
    /// Whether it asks for attention (something to do).
    pub alert: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug)]
pub enum Item {
    Heading(&'static str),
    Row(Row),
    Text(String),
}

fn row(id: Id, name: &str, hint: impl Into<String>, control: Control) -> Item {
    Item::Row(Row { id, name: name.to_owned(), hint: hint.into(), control, alert: false, enabled: true })
}

fn cycle(id: Id, name: &str, hint: impl Into<String>, value: impl Into<String>) -> Item {
    row(id, name, hint, Control::Cycle(value.into()))
}

fn switch(id: Id, name: &str, hint: impl Into<String>, on: bool) -> Item {
    row(id, name, hint, Control::Switch(on))
}

fn button(id: Id, name: &str, hint: impl Into<String>, label: &str) -> Item {
    row(id, name, hint, Control::Button(label.to_owned()))
}

fn value(id: Id, name: &str, hint: impl Into<String>, what: impl Into<String>) -> Item {
    row(id, name, hint, Control::Value(what.into()))
}

fn on_off(on: bool) -> &'static str {
    if on { tr("On", "Ligado") } else { tr("Off", "Desligado") }
}

/// A setting of the game's own (`settings.ini`) in words: `default` is the layer's choice.
fn title_word(value: &str) -> String {
    match value {
        "default" | "" => tr("Automatic", "Automático").to_owned(),
        "off" => tr("Off", "Desligado").to_owned(),
        "on" => tr("On", "Ligado").to_owned(),
        "dlss" => "DLSS".to_owned(),
        "fsr" => "FSR".to_owned(),
        "native" => tr("Native (DLAA)", "Nativo (DLAA)").to_owned(),
        "quality" => tr("Quality", "Qualidade").to_owned(),
        "balanced" => tr("Balanced", "Equilibrado").to_owned(),
        "performance" => tr("Performance", "Desempenho").to_owned(),
        "ultra performance" => tr("Ultra performance", "Ultra desempenho").to_owned(),
        "boost" => tr("On + boost", "Ligado + boost").to_owned(),
        other => other.to_owned(),
    }
}

/// The output size the game takes where none is chosen: the console's own, 1920x1080 as a Series S
/// and 3840x2160 as a Series X, the sizes the stock back-buffer budgets of the two are made for
/// (the layer's `hooks.rs`). A size the game saved from an earlier run is taken in its place.
pub fn console_output(series_s: bool) -> (u32, u32) {
    if series_s { (1920, 1080) } else { (3840, 2160) }
}

/// The output size a start asks for: the one chosen, else the console's own.
pub fn output_of(o: &crate::options::Options) -> (u32, u32) {
    o.resolution
        .as_deref()
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or_else(|| console_output(o.series_s))
}

/// The render size DLSS or FSR takes for an `output` at `scale` of it: each side to the nearest
/// line of the game's grid of 16 pixels that is not past the output's, as the layer works it out
/// (`whiskey_gpu::dlss::render_size`; the scale as an `f32`, as it keeps it).
pub fn render_size(output: (u32, u32), scale: f64) -> (u32, u32) {
    const GRID: f64 = 16.0;
    let scale = f64::from(scale as f32);
    let side = |out: u32| {
        let lines = (f64::from(out) * scale / GRID + 0.5).floor() as u32;
        lines.min(out / 16).max(1) * 16
    };
    (side(output.0), side(output.1))
}

/// The render scale of an upscaler mode as `settings.ini` writes it (`default`: the layer's own,
/// performance), from the layer's table.
pub fn mode_scale(mode: &str) -> Option<f64> {
    let s = crate::game_settings::SETTINGS.iter().find(|s| s.key == "upscaler_mode")?;
    let mode = if mode == "default" { s.target.layer_default()? } else { mode };
    s.choices.iter().find(|c| c.text == mode).map(|c| c.value)
}

/// What an upscaler mode gives an `output`, by height, for its row's hint: "1440p → 960p", the
/// output and the size DLSS or FSR renders at. (The control's value is too narrow for it.)
fn mode_sizes(mode: &str, output: (u32, u32)) -> Option<String> {
    mode_scale(mode).map(|scale| format!("{}p \u{2192} {}p", output.1, render_size(output, scale).1))
}

/// The values a setting of the game's own goes through in the launcher, the layer's choice
/// first: its section, key and values as `settings.ini` writes them.
pub fn title_values(id: Id) -> Option<(&'static str, &'static str, &'static [&'static str])> {
    Some(match id {
        Id::Upscaler => ("picture", "upscaler", &["default", "dlss", "fsr", "off"]),
        Id::UpscalerMode => ("picture", "upscaler_mode", &["default", "native", "quality", "balanced", "performance", "ultra performance"]),
        Id::Sharpening => ("picture", "upscaler_sharpening", &["default", "off", "0.2", "0.4", "0.6", "0.8", "1"]),
        // The layer's default is off. 3x and 4x on an NVIDIA card alone ([`FRAME_GENERATION_ELSEWHERE`]):
        // DLSS's on an RTX 50 makes them; the layer gives any other card the most it makes.
        Id::FrameGeneration => ("picture", "frame_generation", &["off", "2x", "3x", "4x"]),
        Id::Reflex => ("picture", "reflex", &["default", "off", "on", "boost"]),
        Id::Title(i) => ("picture", SETTINGS.get(i)?.key, menu_values(i)?),
        _ => return None,
    })
}

/// The keys of the game's menu's options the launcher has rows of its own for, by another name
/// or with more said (the output size is given at the start, not in the menu); the menu's
/// language follows the launcher's own (System › Language).
const OWN_ROWS: [&str; 7] = ["frame_rate", "upscaler", "upscaler_mode", "upscaler_sharpening", "frame_generation", "reflex", "language"];

/// The rows of the section "In the game (F10)": every option of the Picture page of the game's
/// own menu the launcher has no row of its own for, in the menu's order, made from the layer's
/// table so that the two hold the same options. The menu's Untested page stays in the menu.
pub fn menu_rows() -> impl Iterator<Item = Id> {
    SETTINGS
        .iter()
        .enumerate()
        .filter(|(_, s)| s.page == MenuPage::Picture && !s.at_launch() && !OWN_ROWS.contains(&s.key))
        .map(|(i, _)| Id::Title(i))
}

/// The values the option `i` of the layer's table goes through in the launcher: the game's own
/// (or the layer's) first, then its choices as `settings.ini` writes them.
fn menu_values(i: usize) -> Option<&'static [&'static str]> {
    static ALL: std::sync::OnceLock<Vec<Vec<&'static str>>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| SETTINGS.iter().map(|s| std::iter::once("default").chain(s.choices.iter().map(|c| c.text)).collect()).collect());
    all.get(i).map(Vec::as_slice)
}

/// A value of the option `s`, as `settings.ini` writes it, in the language shown.
fn menu_word(s: &Setting, value: &str) -> String {
    if value == "default" || value.is_empty() {
        return if s.target.in_block() { tr("Game's own", "O do jogo") } else { tr("Automatic", "Automático") }.to_owned();
    }
    let text = s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(value)).map_or(value, |c| c.text);
    let shown = match text {
        "dlss" => "DLSS",
        "fsr" => "FSR",
        _ => tr(text, choice_portuguese(text)),
    };
    let mut chars = shown.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// The first part of what an option does, up to its first colon, semicolon or full stop: a row's
/// hint has one line.
fn first_part(about: &str) -> &str {
    let end = [": ", "; ", ". "].iter().filter_map(|m| about.find(m)).min().unwrap_or(about.len());
    about[..end].trim_end_matches('.')
}

/// How many of frame generation's values a card other than NVIDIA's goes through: off and 2x,
/// all FSR's frame generation makes.
pub const FRAME_GENERATION_ELSEWHERE: usize = 2;

/// Whether frame generation, as `settings.ini` has it, is on.
pub fn frame_generation_on(value: &str) -> bool {
    !matches!(value.to_ascii_lowercase().as_str(), "" | "off" | "default" | "0")
}

/// A value of `settings.ini` as a number, where it is one: `off` is 0.
fn number(value: &str) -> Option<f64> {
    if value.eq_ignore_ascii_case("off") { Some(0.0) } else { value.trim().parse().ok() }
}

/// The value after (or, `back`, before) `now` among `values`, around. A value the launcher does
/// not list (the menu in the game, F10, offers finer steps) goes on from where it is: to the
/// least listed number above it, or the greatest below, never back to the first.
pub fn next_title_value<'a>(values: &[&'a str], now: &str, back: bool) -> &'a str {
    let n = values.len();
    let same = |v: &&str| v.eq_ignore_ascii_case(now) || number(v).zip(number(now)).is_some_and(|(a, b)| (a - b).abs() < 1e-6);
    if let Some(at) = values.iter().position(same) {
        return values[if back { (at + n - 1) % n } else { (at + 1) % n }];
    }
    let Some(x) = number(now) else { return values[if back { n - 1 } else { 1 % n }] };
    let numbers = values.iter().filter_map(|v| number(v).map(|k| (*v, k)));
    let found = if back {
        numbers.filter(|&(_, k)| k < x).max_by(|a, b| a.1.total_cmp(&b.1))
    } else {
        numbers.filter(|&(_, k)| k > x).min_by(|a, b| a.1.total_cmp(&b.1))
    };
    found.map_or(values[if back { n - 1 } else { 0 }], |(v, _)| v)
}

/// The rows of `page`, in order.
pub fn items(a: &App, page: Page) -> Vec<Item> {
    let o = &a.options;
    let vram = a.pc.as_ref().map(|p| p.vram_mb);
    let amd = a.pc.as_ref().is_some_and(|p| p.amd);
    let mut all = Vec::new();
    let title = |id: Id| a.title.iter().find(|(k, _)| Some(*k) == title_values(id).map(|v| v.1)).map_or("default", |(_, v)| v.as_str());
    match page {
        Page::Home => {}
        Page::Graphics => {
            all.push(Item::Heading(tr("Profile", "Perfil")));
            all.push(cycle(
                Id::Preset,
                tr("Preset", "Predefinição"),
                format!("{} {}", tr("For this PC:", "Para este PC:"), a.preset.name()),
                Preset::of(o, &a.title).map_or_else(|| tr("Custom", "Personalizado").to_owned(), |p| p.name().to_owned()),
            ));
            all.push(cycle(
                Id::Console,
                tr("Console the game sees", "Console que o jogo enxerga"),
                tr("Series S takes less memory", "Series S usa menos memória"),
                if o.series_s { "Series S" } else { "Series X" },
            ));
            all.push(Item::Heading(tr("Picture", "Imagem")));
            all.push(cycle(
                Id::Resolution,
                tr("Output size", "Resolução de saída"),
                tr(
                    "Any console at any size; the game's is the console's, or one it saved",
                    "Qualquer console em qualquer tamanho; a do jogo é a do console, ou uma que ele salvou",
                ),
                o.resolution.clone().unwrap_or_else(|| {
                    let (w, h) = console_output(o.series_s);
                    // "Game's own" with a 4K size is wider than the value's box.
                    format!("{} ({w}\u{d7}{h})", tr("Game's", "A do jogo"))
                }),
            ));
            all.push(cycle(
                Id::Display,
                tr("Display", "Exibição"),
                tr("Alt+Enter switches in the game", "Alt+Enter alterna dentro do jogo"),
                if o.fullscreen { tr("Full screen", "Tela cheia") } else { tr("Window", "Janela") },
            ));
            all.push(cycle(
                Id::FrameRate,
                tr("Frame-rate cap", "Limite de quadros"),
                if o.frame_rate == 50 {
                    tr("The game at 60, held at 50 until it is closed", "O jogo a 60, segurado em 50 até ser fechado")
                } else {
                    tr("30 is the game's own; F10 changes it in the game too", "30 é o do próprio jogo; o F10 também muda no jogo")
                },
                format!("{} fps", o.frame_rate),
            ));
            all.push(switch(
                Id::Vsync,
                "VSync",
                tr("Off for G-Sync and FreeSync screens; on stops tearing on the others", "Desligado para telas G-Sync e FreeSync; ligado tira o tearing das outras"),
                o.vsync,
            ));
            all.push(switch(
                Id::Vrr,
                "G-Sync / FreeSync",
                tr("Keeps the frame rate just under the screen's, inside its variable range", "Mantém os quadros logo abaixo da taxa da tela, dentro da faixa variável"),
                o.vrr,
            ));
            all.push(cycle(
                Id::Upscaler,
                tr("Upscaler", "Upscaler"),
                tr("DLSS on RTX cards, FSR on any", "DLSS nas RTX, FSR em qualquer placa"),
                title_word(title(Id::Upscaler)),
            ));
            all.push(cycle(
                Id::UpscalerMode,
                tr("Upscaler mode", "Modo do upscaler"),
                match mode_sizes(title(Id::UpscalerMode), output_of(o)) {
                    Some(sizes) => format!(
                        "{sizes}: {}",
                        tr("the output, then the size DLSS or FSR renders at", "a saída, e o tamanho em que o DLSS ou FSR renderiza")
                    ),
                    None => tr("Quality is sharper, performance is faster", "Qualidade é mais nítido, desempenho é mais rápido").to_owned(),
                },
                title_word(title(Id::UpscalerMode)),
            ));
            all.push(cycle(
                Id::Sharpening,
                tr("Sharpening", "Nitidez"),
                tr("After the upscaler", "Depois do upscaler"),
                title_word(title(Id::Sharpening)),
            ));
            all.push(cycle(
                Id::FrameGeneration,
                tr("Frame generation", "Geração de quadros"),
                if a.pc.as_ref().is_some_and(|p| p.nvidia) {
                    tr("Best above 30 fps; 3x and 4x on RTX 50 cards; F10 changes it in the game", "Melhor acima de 30 fps; 3x e 4x nas RTX 50; o F10 muda no jogo")
                } else {
                    tr("Best above 30 fps; F10 changes it in the game", "Melhor acima de 30 fps; o F10 muda no jogo")
                },
                if frame_generation_on(title(Id::FrameGeneration)) { title(Id::FrameGeneration).to_owned() } else { tr("Off", "Desligada").to_owned() },
            ));
            all.push(cycle(
                Id::Reflex,
                "NVIDIA Reflex",
                tr("Less delay between the pad and the picture", "Menos atraso entre o controle e a imagem"),
                title_word(title(Id::Reflex)),
            ));
            all.push(cycle(
                Id::DlssPreset,
                tr("DLSS model", "Modelo do DLSS"),
                tr("K is lighter on the card, M is the newer", "K pesa menos na placa, M é o mais novo"),
                o.dlss_preset.map_or_else(|| tr("Automatic", "Automático").to_owned(), |p| p.to_ascii_uppercase().to_string()),
            ));
            all.push(Item::Heading(tr("Quality", "Qualidade")));
            // The value short enough for its control; what it trades in the hint. The minimum is
            // less than the console's, and says so where the player chooses it, untested first:
            // at the least width a hint's end is cut.
            let (traced, what) = match o.ray_tracing {
                RayTracing::On => (
                    tr("On", "Ligado"),
                    tr("As on the console; off only where the card stops answering in the game", "Como no console; desligue só se a placa parar de responder no jogo"),
                ),
                RayTracing::GameMinimum => (
                    tr("Game's minimum", "O mínimo do jogo"),
                    tr(
                        "Untested: less detail than the console, lighter; the card still traces",
                        "Não testado: menos detalhe que o console, mais leve; o RT da placa segue ligado",
                    ),
                ),
                RayTracing::Off => (
                    tr("Off", "Desligado"),
                    tr("For a card that stops answering in the game; its ray-traced effects are not drawn", "Se a placa parar de responder no jogo; os efeitos de ray tracing não aparecem"),
                ),
            };
            all.push(cycle(Id::RayTracing, tr("Ray tracing", "Ray tracing"), what, traced));
            all.push(cycle(
                Id::TextureBudget,
                tr("Texture budget", "Orçamento de texturas"),
                tr("Automatic keeps an 8 GB card under its memory", "Automático mantém uma placa de 8 GB dentro da memória"),
                match (o.stream_budget, play::stream_budget(o, vram, frame_generation_on(title(Id::FrameGeneration)))) {
                    (Some(mb), _) => format!("{mb} MB"),
                    (None, Some(mb)) => format!("{} ({mb} MB)", tr("Automatic", "Automático")),
                    (None, None) => tr("Game's own", "O do jogo").to_owned(),
                },
            ));
            all.push(cycle(
                Id::MipBias,
                tr("Texture sharpness", "Nitidez das texturas"),
                tr("Finer textures under DLSS and FSR; can shimmer", "Texturas mais finas com DLSS e FSR; pode cintilar"),
                match o.mip_bias {
                    MipBias::Off => tr("Game's own", "A do jogo"),
                    MipBias::Soft => tr("Soft", "Suave"),
                    MipBias::Auto => tr("Sharp", "Nítida"),
                },
            ));
            all.push(cycle(
                Id::Anisotropy,
                tr("Anisotropic filtering", "Filtro anisotrópico"),
                tr("Sharper roads and floors at a slant", "Ruas e pisos mais nítidos em ângulo"),
                if o.anisotropy == 0 { tr("Game's own", "O do jogo").to_owned() } else { format!("{}x", o.anisotropy) },
            ));
            all.push(Item::Heading(tr("Performance", "Desempenho")));
            all.push(cycle(
                Id::FastMath,
                tr("Fast shader math", "Matemática rápida nos shaders"),
                tr("Less work for the card; shaders are prepared again once", "Menos trabalho para a placa; os shaders são refeitos uma vez"),
                [tr("Off", "Desligada"), tr("On", "Ligada"), tr("Maximum", "Máxima")][usize::from(o.fast_math.min(2))],
            ));
            // The value short enough for its control; what it does in the hint.
            let (wait, what) = match o.shader_wait {
                ShaderWait::Auto => (
                    tr("Automatic", "Automático"),
                    tr("All at the first start, then only those needed", "Todos no 1º início, depois só os necessários"),
                ),
                ShaderWait::Every => (
                    tr("All, every start", "Todos, sempre"),
                    tr("All at every start: long starts, no pause in play", "Todos em todo início: aberturas longas, sem pausas no jogo"),
                ),
                ShaderWait::Needed => (
                    tr("Needed only", "Só os necessários"),
                    tr("Only those needed: short starts, a late one pauses briefly", "Só os necessários: aberturas curtas, um atrasado pausa um instante"),
                ),
            };
            all.push(cycle(Id::ShaderWait, tr("Shaders at the start", "Shaders ao abrir"), what, wait));
            all.push(switch(
                Id::RecordPriority,
                tr("Busy scenes: drawing first", "Cenas cheias: desenho primeiro"),
                tr("The game's drawing threads ahead of other work; for 6- and 8-core processors", "As threads de desenho do jogo na frente do resto; para processadores de 6 e 8 núcleos"),
                o.record_priority,
            ));
            all.push(cycle(
                Id::RecordingThreads,
                tr("Busy scenes: drawing threads", "Cenas cheias: threads de desenho"),
                tr("Automatic sizes them to your processor", "Automático ajusta ao seu processador"),
                if o.recording_threads_auto { tr("Automatic", "Automático") } else { tr("Most (8)", "Máximo (8)") },
            ));
            if amd {
                all.push(switch(
                    Id::AmdCompatibility,
                    tr("AMD compatibility", "Compatibilidade AMD"),
                    tr("Shaders made the way AMD's driver takes them", "Shaders feitos do jeito que o driver da AMD aceita"),
                    o.amd_compatibility,
                ));
            }
            all.push(cycle(
                Id::Priority,
                tr("Game priority", "Prioridade do jogo"),
                tr("High puts the game ahead of this PC's other programs", "Alta põe o jogo à frente dos outros programas"),
                if o.priority == Priority::High { tr("High", "Alta") } else { tr("Normal", "Normal") },
            ));
            all.push(switch(
                Id::PerformancePanel,
                tr("Performance panel at the start", "Painel de desempenho ao abrir"),
                tr("In the game F9 goes compact, detailed, hidden", "No jogo o F9 alterna compacto, detalhado, escondido"),
                o.performance_panel,
            ));
            all.push(Item::Heading(tr("In the game (F10)", "No jogo (F10)")));
            all.push(Item::Text(
                tr(
                    "The Picture page of the menu in the game, F10: changed here or there, the last change is kept. Its untested options are in the menu only.",
                    "A página Imagem do menu do jogo, o F10: mudado aqui ou lá, vale a última mudança. As opções não testadas ficam só no menu.",
                )
                .to_owned(),
            ));
            let fixed = play::reaching(&a.layout, o, amd);
            for id in menu_rows() {
                let Id::Title(i) = id else { continue };
                let s = &SETTINGS[i];
                let pt = portuguese(s.key);
                let name = tr(s.label, pt.map_or(s.label, |w| w.label));
                let hint = first_part(tr(s.about, pt.map_or(s.about, |w| w.about)));
                let mut item = match s.env.filter(|var| fixed.iter().any(|n| n == var)) {
                    // A variable that wins over the file, as the menu says too: not changed here.
                    Some(var) => Row {
                        id,
                        name: name.to_owned(),
                        hint: format!("{var} {}", tr("is set for the game", "está definida para o jogo")),
                        control: Control::Value(tr("Set by the environment", "Definida pelo ambiente").to_owned()),
                        alert: false,
                        enabled: false,
                    },
                    None => Row { id, name: name.to_owned(), hint: hint.to_owned(), control: Control::Cycle(menu_word(s, title(id))), alert: false, enabled: true },
                };
                // The menu writes the whole file while the game runs: a change here would be lost.
                if a.running {
                    item.enabled = false;
                }
                all.push(Item::Row(item));
            }
        }
        Page::Game => {
            all.push(Item::Heading(tr("Launch", "Abertura")));
            all.push(cycle(
                Id::Intro,
                tr("Intro video", "Vídeo de introdução"),
                "",
                if o.intro { tr("Play", "Mostrar") } else { tr("Skip", "Pular") },
            ));
            all.push(cycle(
                Id::AfterLaunch,
                tr("Once the game has started", "Depois que o jogo abrir"),
                tr("What the launcher does", "O que o launcher faz"),
                match o.after_launch {
                    AfterLaunch::Minimize => tr("Minimize", "Minimizar"),
                    AfterLaunch::Close => tr("Close", "Fechar"),
                    AfterLaunch::Keep => tr("Stay open", "Ficar aberto"),
                },
            ));
            all.push(button(
                Id::Shortcut,
                tr("Play from the desktop", "Jogar direto da área de trabalho"),
                tr("A shortcut that starts the game without this window", "Um atalho que abre o jogo sem esta janela"),
                tr("Create shortcut", "Criar atalho"),
            ));
            all.push(button(
                Id::ExtraArgs,
                tr("Advanced options", "Opções avançadas"),
                tr("options.ini, with every option explained", "options.ini, com cada opção explicada"),
                tr("Open", "Abrir"),
            ));
            all.push(Item::Heading(tr("The game", "O jogo")));
            all.push(button(
                Id::GameFolder,
                tr("Game folder", "Pasta do jogo"),
                if o.game_dir.is_empty() { tr("Not found yet", "Ainda não encontrada").to_owned() } else { o.game_dir.clone() },
                tr("Choose", "Escolher"),
            ));
            all.push(cycle(
                Id::Addons,
                tr("Add-ons you own", "Complementos que você tem"),
                tr("Only those on your own account", "Só os da sua própria conta"),
                match o.licenses.len() {
                    0 => tr("None", "Nenhum").to_owned(),
                    n if n == ADDONS.len() => tr("All", "Todos").to_owned(),
                    _ => o.licenses.join(", "),
                },
            ));
            all.push(Item::Heading(tr("Keyboard and mouse", "Teclado e mouse")));
            all.push(switch(
                Id::MouseKeyboard,
                tr("Mouse and keyboard", "Mouse e teclado"),
                tr("Played as a pad, with a 1:1 aim", "Jogados como um controle, com mira 1:1"),
                o.mouse_keyboard,
            ));
            all.push(button(
                Id::Bindings,
                tr("Key bindings", "Teclas"),
                tr("bindings.ini, in Notepad", "bindings.ini, no Bloco de Notas"),
                tr("Edit", "Editar"),
            ));
            all.push(Item::Heading(tr("Audio", "Áudio")));
            all.push(switch(
                Id::AudioThreads,
                tr("Audio decoding on threads (experimental)", "Decodificação de áudio em threads (experimental)"),
                tr(
                    "Can help if the radio or the sound stutters in heavy scenes; not verified in the game",
                    "Pode ajudar se o rádio ou o som engasgar em cenas pesadas; não verificado no jogo",
                ),
                o.audio_threads,
            ));
        }
        Page::Controller => {
            all.push(Item::Heading(tr("Connected now", "Conectados agora")));
            if a.pads.is_empty() {
                all.push(value(
                    Id::Pads,
                    tr("No pad found", "Nenhum controle encontrado"),
                    tr("Plug one in, or pair it by Bluetooth: it is taken at once", "Conecte um, ou pareie por Bluetooth: ele é reconhecido na hora"),
                    "",
                ));
            }
            for pad in &a.pads {
                all.push(value(Id::Pads, pad, "", tr("Ready", "Pronto")));
            }
            all.push(Item::Heading(tr("Button symbols", "Símbolos dos botões")));
            all.push(cycle(
                Id::PadSymbols,
                tr("Symbols in the game", "Símbolos no jogo"),
                tr("Automatic follows the pad last used", "Automático segue o último controle usado"),
                match o.pad_symbols {
                    PadSymbols::Auto => tr("Automatic", "Automático"),
                    PadSymbols::Xbox => "Xbox",
                    PadSymbols::PlayStation => "PlayStation",
                },
            ));
            all.push(Item::Heading(tr("Vibration", "Vibração")));
            all.push(switch(
                Id::VibrationFollowsInput,
                tr("Only on the pad in use", "Só no controle em uso"),
                tr(
                    "A pad left aside is still while you play on the keyboard and the mouse",
                    "Um controle deixado de lado fica parado enquanto você joga no teclado e mouse",
                ),
                o.vibration_follows_input,
            ));
            all.push(Item::Heading(tr("Accessibility", "Acessibilidade")));
            all.push(switch(
                Id::SwapFaceButtons,
                tr("Swap A/B and X/Y", "Trocar A/B e X/Y"),
                tr("As on a Nintendo pad; a PlayStation pad keeps its own", "Como num controle Nintendo; o de PlayStation fica como é"),
                o.swap_face_buttons,
            ));
            all.push(cycle(
                Id::StickCurve,
                tr("Stick response", "Resposta dos analógicos"),
                tr("Smooth eases small moves in play; menus are left alone", "Suave amacia toques leves no jogo; os menus não mudam"),
                match o.stick_curve {
                    StickCurve::Default => tr("Default", "Padrão"),
                    StickCurve::Smooth => tr("Smooth", "Suave"),
                    StickCurve::SmoothAim => tr("Smooth aim only", "Suave só na mira"),
                },
            ));
            all.push(Item::Heading("DualSense (PS5)"));
            all.push(switch(
                Id::AdaptiveTriggers,
                tr("Adaptive triggers", "Gatilhos adaptáveis"),
                tr("The game's own PS5 trigger effects, the light bar and the PS5's rumble", "Os efeitos de gatilho do PS5, a barra de luz e a vibração do PS5"),
                o.adaptive_triggers,
            ));
            all.push(cycle(
                Id::TriggerStrength,
                tr("Trigger strength", "Força dos gatilhos"),
                tr("Strong is the game's own", "Forte é a do próprio jogo"),
                [tr("Strong", "Forte"), tr("Medium", "Média"), tr("Weak", "Fraca")][usize::from(o.trigger_strength.min(2))],
            ));
            all.push(switch(
                Id::Haptics,
                tr("Haptic feedback", "Resposta háptica"),
                tr("The game's haptics on the pad; needs the USB cable", "A resposta háptica do jogo no controle; precisa do cabo USB"),
                o.haptics,
            ));
            all.push(cycle(
                Id::Touchpad,
                "Touchpad",
                tr("Its click is always View", "O clique é sempre o View"),
                match o.touchpad {
                    Touchpad::On => tr("Map and swipes", "Mapa e gestos"),
                    Touchpad::Map => tr("Map only", "Só no mapa"),
                    Touchpad::Split => tr("Right half is Menu", "Metade direita é Menu"),
                    Touchpad::Off => tr("Click only", "Só o clique"),
                },
            ));
            all.push(Item::Text(
                tr(
                    "Xbox pads work as they are, with their trigger rumble. A DualSense or DualShock 4 is read directly, by cable or Bluetooth, with no other program: close Steam Input and DS4Windows for the game, or they hide the pad from it.",
                    "Controles de Xbox funcionam direto, com a vibração dos gatilhos. DualSense e DualShock 4 são lidos diretamente, por cabo ou Bluetooth, sem outro programa: feche o Steam Input e o DS4Windows para o jogo, senão eles escondem o controle.",
                )
                .to_owned(),
            ));
        }
        Page::Mods => {
            all.push(switch(
                Id::ModsOn,
                tr("Load mods with the game", "Carregar mods com o jogo"),
                tr("Off plays the game as it is, without removing anything", "Desligado joga o jogo como ele é, sem remover nada"),
                o.mods,
            ));
            all.push(switch(
                Id::ModsUpdate,
                tr("Update mods by themselves", "Atualizar os mods sozinho"),
                tr("A new version of a mod installed here is installed when it is found", "A versão nova de um mod instalado aqui é instalada quando aparece"),
                o.update_mods,
            ));
            all.push(Item::Heading(tr("From their authors", "Dos autores")));
            for (i, entry) in mods::CATALOG.iter().enumerate() {
                let state = a.mods.state(entry);
                let mut item = Row {
                    id: Id::Mod(i),
                    name: entry.name.to_owned(),
                    hint: state.line(entry),
                    control: state.control(),
                    alert: state.update_ready(),
                    enabled: !a.running && a.mods.busy.is_none(),
                };
                if a.mods.busy.as_ref().is_some_and(|(id, _)| *id == entry.id) {
                    item.control = Control::Value(a.mods.busy.as_ref().map(|(_, p)| p.clone()).unwrap_or_default());
                }
                all.push(Item::Row(item));
            }
            all.push(Item::Heading(tr("Yours", "Seus")));
            all.push(button(
                Id::ModsFolder,
                tr("Mods folder", "Pasta de mods"),
                tr("Mods you add by hand go here", "Mods que você mesmo adicionar ficam aqui"),
                tr("Open", "Abrir"),
            ));
            all.push(Item::Text(
                tr(
                    "Mods are other people's programs, not made or checked by Whiskey: each is downloaded from its author's own page on GitHub when you ask for it. Use them in story mode, and install only what you trust.",
                    "Mods são programas de outras pessoas, não feitos nem conferidos pelo Whiskey: cada um é baixado da página do próprio autor no GitHub quando você pede. Use no modo história, e instale só o que você confia.",
                )
                .to_owned(),
            ));
        }
        Page::Saves => {
            all.push(Item::Heading(tr("Bring", "Trazer")));
            all.push(button(
                Id::ImportSaves,
                tr("Saves from another launcher", "Saves de outro launcher"),
                tr("Found on this PC, or in a folder you choose; yours are copied aside first", "Achados neste PC, ou numa pasta que você escolher; os seus são guardados antes"),
                tr("Search", "Procurar"),
            ));
            all.push(button(
                Id::Transfer,
                tr("Everything from an earlier install", "Tudo de uma instalação anterior"),
                tr("Options, saves, bindings, libraries and caches", "Opções, saves, teclas, bibliotecas e caches"),
                tr("Search", "Procurar"),
            ));
            all.push(Item::Heading(tr("Keep", "Guardar")));
            all.push(button(
                Id::BackupSaves,
                tr("Back up my saves now", "Fazer backup dos saves agora"),
                tr("A dated copy beside them", "Uma cópia datada ao lado deles"),
                tr("Back up", "Fazer backup"),
            ));
            all.push(button(Id::OpenSaves, tr("Saves folder", "Pasta dos saves"), tr("With every copy made", "Com todas as cópias feitas"), tr("Open", "Abrir")));
        }
        Page::System => {
            all.push(Item::Heading(tr("This PC", "Este PC")));
            match a.pc.as_ref() {
                None => all.push(value(Id::Card, tr("Graphics card", "Placa de vídeo"), "", tr("Reading...", "Lendo..."))),
                Some(p) => {
                    all.push(value(
                        Id::Card,
                        if p.card.is_empty() { tr("Graphics card", "Placa de vídeo") } else { &p.card },
                        format!("{:.0} GB {} \u{b7} {:.0} GB RAM", p.vram_mb as f64 / 1024.0, tr("of video memory", "de memória de vídeo"), p.ram_mb as f64 / 1024.0),
                        "",
                    ));
                    let (maker, page) = if p.nvidia {
                        ("NVIDIA", true)
                    } else if p.amd {
                        ("AMD", true)
                    } else {
                        ("", false)
                    };
                    let name = format!("{} {maker}", tr("Driver", "Driver"));
                    let hint = if p.driver.is_empty() { tr("Version not read", "Versão não lida").to_owned() } else { format!("{} {}", tr("Version", "Versão"), p.driver) };
                    all.push(if page {
                        button(Id::DriverVersion, name.trim(), hint, tr("Get the newest", "Baixar o mais novo"))
                    } else {
                        value(Id::DriverVersion, name.trim(), hint, "")
                    });
                }
            }
            let problems = a.checks.as_deref().unwrap_or(&[]);
            let mut check = Row {
                id: Id::Check,
                name: tr("Check", "Verificação").to_owned(),
                hint: match (a.checks.is_some(), problems) {
                    (false, _) => tr("Checking the install...", "Verificando a instalação...").to_owned(),
                    (true, []) => tr("No problem found", "Nenhum problema encontrado").to_owned(),
                    (true, [one]) => one.text.clone(),
                    (true, [first, rest @ ..]) => format!("{} (+{})", first.text, rest.len()),
                },
                control: Control::Button(tr("Check again", "Verificar de novo").to_owned()),
                alert: !problems.is_empty(),
                enabled: true,
            };
            if problems.len() > 1 {
                check.control = Control::Button(tr("See all", "Ver tudo").to_owned());
            }
            all.push(Item::Row(check));
            all.push(Item::Heading(tr("Libraries and driver", "Bibliotecas e driver")));
            all.push(Item::Row(Row {
                id: Id::Libraries,
                name: "DLSS, Streamline, FSR".to_owned(),
                hint: match (&a.downloading, a.absent.is_empty()) {
                    (Some(p), _) => format!("{} {p}", tr("Downloading", "Baixando")),
                    (None, true) => tr("Ready, from NVIDIA's and AMD's own repositories", "Prontas, dos repositórios da própria NVIDIA e AMD").to_owned(),
                    (None, false) => format!("{} {}", tr("Missing:", "Faltando:"), a.absent.join(", ")),
                },
                control: if a.absent.is_empty() { Control::Value(tr("Ready", "Prontas").to_owned()) } else { Control::Button(tr("Download", "Baixar").to_owned()) },
                alert: !a.absent.is_empty() && a.downloading.is_none(),
                enabled: a.downloading.is_none(),
            }));
            let needs = matches!(a.driver, Some(Driver::NeedsAdmin | Driver::Failed));
            all.push(Item::Row(Row {
                id: Id::DriverSetting,
                name: tr("Driver setting for the game", "Ajuste do driver para o jogo").to_owned(),
                hint: driver_line(a),
                control: if needs { Control::Button(tr("Set it", "Aplicar").to_owned()) } else { Control::Value(String::new()) },
                alert: needs,
                enabled: true,
            }));
            all.push(Item::Heading(tr("Versions", "Versões")));
            let u = &a.updates;
            let newer = u.newer();
            all.push(Item::Row(Row {
                id: Id::Version,
                name: format!("Whiskey {}", update::VERSION),
                hint: match (&u.working, &newer, u.checked, u.error.is_empty()) {
                    (Some(what), ..) => what.clone(),
                    (None, Some(r), ..) => format!("{} {} ({})", tr("New version:", "Nova versão:"), r.tag, r.day),
                    (None, None, _, false) => u.error.clone(),
                    (None, None, true, true) => tr("This is the newest version", "Esta é a versão mais nova").to_owned(),
                    (None, None, false, true) => tr("Not checked yet", "Ainda não verificado").to_owned(),
                },
                control: Control::Button(if newer.is_some() { tr("Update now", "Atualizar agora") } else { tr("Check", "Verificar") }.to_owned()),
                alert: newer.is_some(),
                enabled: u.working.is_none() && !a.running,
            }));
            all.push(switch(
                Id::AutoUpdate,
                tr("Look for updates at the start", "Procurar atualizações ao abrir"),
                tr("Of the launcher and of the mods it installed; nothing of yours is sent", "Do launcher e dos mods que ele instalou; nada seu é enviado"),
                o.check_updates,
            ));
            all.push(button(
                Id::Versions,
                tr("Other versions", "Outras versões"),
                tr("Go back to an earlier one, or try a test version", "Volte para uma anterior, ou experimente uma de teste"),
                if u.list.is_empty() { tr("Show", "Mostrar") } else { tr("Refresh", "Atualizar lista") },
            ));
            for (i, r) in u.list.iter().enumerate() {
                let this = r.tag == update::tag();
                let mut item = Row {
                    id: Id::Release(i),
                    name: format!("{}{}", r.tag, if r.prerelease { tr("  (test)", "  (teste)") } else { "" }),
                    hint: r.day.clone(),
                    control: if this {
                        Control::Value(tr("Installed", "Instalada").to_owned())
                    } else {
                        Control::Buttons(tr("Notes", "Notas").to_owned(), tr("Install", "Instalar").to_owned())
                    },
                    alert: false,
                    enabled: u.working.is_none() && !a.running,
                };
                if update::package(r).is_none() && !this {
                    item.control = Control::Button(tr("Notes", "Notas").to_owned());
                }
                all.push(Item::Row(item));
            }
            all.push(Item::Heading("Launcher"));
            all.push(cycle(
                Id::Language,
                tr("Language", "Idioma"),
                "",
                match o.language {
                    Language::Auto => tr("Windows' own", "O do Windows"),
                    Language::English => "English",
                    Language::Portuguese => "Português (Brasil)",
                },
            ));
            all.push(row(
                Id::Background,
                tr("Background picture", "Imagem de fundo"),
                tr("Or drop a picture on the window", "Ou solte uma imagem na janela"),
                if a.background.is_some() {
                    Control::Buttons(tr("Remove", "Remover").to_owned(), tr("Change", "Trocar").to_owned())
                } else {
                    Control::Button(tr("Choose", "Escolher").to_owned())
                },
            ));
            all.push(button(Id::Logs, "Logs", tr("The last run's is play.log; earlier ones are in sessions", "O da última sessão é o play.log; os anteriores ficam em sessions"), tr("Open", "Abrir")));
            all.push(button(Id::OpenFolder, tr("Whiskey's folder", "Pasta do Whiskey"), a.layout.here.display().to_string(), tr("Open", "Abrir")));
            all.push(Item::Row(Row {
                id: Id::Cache,
                name: tr("Shader and game caches", "Caches de shaders e do jogo").to_owned(),
                hint: match a.cache_mb {
                    None => tr("Measuring...", "Medindo...").to_owned(),
                    Some(mb) if mb >= 1024 => format!("{:.1} GB. {}", mb as f64 / 1024.0, tr("Emptied, the next start prepares everything again", "Vazios, a próxima abertura prepara tudo de novo")),
                    Some(mb) => format!("{mb} MB"),
                },
                control: Control::Button(tr("Empty", "Esvaziar").to_owned()),
                alert: false,
                enabled: !a.running && a.cache_mb.is_some_and(|mb| mb > 0),
            }));
        }
        Page::Help => {
            all.push(Item::Heading(tr("Community", "Comunidade")));
            all.push(button(
                Id::Report,
                tr("Report a problem", "Relatar um problema"),
                tr("A crash, a graphics fault, a slow scene", "Um travamento, um defeito gráfico, uma cena lenta"),
                tr("Open GitHub", "Abrir o GitHub"),
            ));
            all.push(button(
                Id::Discuss,
                tr("Ideas and questions", "Ideias e dúvidas"),
                tr("Talk to who makes and plays it", "Converse com quem faz e com quem joga"),
                tr("Discussions", "Discussões"),
            ));
            all.push(button(
                Id::Bundle,
                tr("Support bundle", "Pacote de suporte"),
                tr("Logs, options and this PC's parts in one zip, without your name. Nothing is sent", "Logs, opções e as peças deste PC num zip, sem o seu nome. Nada é enviado"),
                tr("Make", "Gerar"),
            ));
            // The first start after a restart: what Defender scans, and the folders a player
            // may exclude by hand. Only those two: `images` holds the program made from the
            // game's, which is best left scanned; the launcher never adds an exclusion itself.
            let cache = a.layout.here.join("cache");
            all.push(Item::Heading(tr("Slow first start", "Abertura lenta")));
            all.push(Item::Text(format!(
                "{} {}\\shaders {} {}\\pipelines. {}",
                tr(
                    "The first start after the PC restarts is slower than the next: the cache's many small files are read from the drive again, and Microsoft Defender scans each of them once more. If you wish, exclude from its scan the two folders of the cache that only Whiskey writes,",
                    "A primeira abertura depois de reiniciar o PC é mais lenta que as seguintes: os muitos arquivos pequenos do cache são lidos do disco de novo, e o Microsoft Defender verifica cada um outra vez. Se quiser, exclua da verificação as duas pastas do cache que só o Whiskey grava,",
                ),
                cache.display(),
                tr("and", "e"),
                cache.display(),
                tr(
                    "Not the whole cache, nor the game's folder: the images folder holds the program made from the game's own. Whiskey never adds an exclusion by itself.",
                    "Não o cache inteiro, nem a pasta do jogo: a pasta images guarda o programa feito a partir do próprio jogo. O Whiskey nunca adiciona uma exclusão sozinho.",
                ),
            )));
            all.push(row(
                Id::Exclusions,
                tr("Exclude from Defender (optional)", "Excluir do Defender (opcional)"),
                tr("Virus & threat protection, then Exclusions", "Vírus e ameaças, depois Exclusões"),
                Control::Buttons(tr("Cache folder", "Pasta do cache").to_owned(), tr("Windows Security", "Segurança do Windows").to_owned()),
            ));
            all.push(Item::Heading(tr("The project", "O projeto")));
            all.push(button(
                Id::Source,
                tr("Source code", "Código-fonte"),
                tr("Free software, under the GNU GPL version 3 or later", "Software livre, sob a GNU GPL versão 3 ou posterior"),
                "GitHub",
            ));
            all.push(button(
                Id::Credits,
                tr("Credits", "Créditos"),
                tr("Everyone whose work is in Whiskey", "Todos cujo trabalho está no Whiskey"),
                tr("Read", "Ler"),
            ));
            all.push(Item::Text(
                tr(
                    "Whiskey holds no game files, code or assets: you need your own copy of the game. It is not affiliated with or endorsed by the game's developer or publisher, nor by Microsoft, Sony, NVIDIA, AMD or Intel.",
                    "O Whiskey não contém arquivos, código ou conteúdo do jogo: você precisa da sua própria cópia. Não é afiliado nem endossado pela desenvolvedora ou publicadora do jogo, nem por Microsoft, Sony, NVIDIA, AMD ou Intel.",
                )
                .to_owned(),
            ));
        }
    }
    // The game's settings file is the F10 menu's while the game runs, which writes it whole: a
    // change made here then would be lost, and the cap's would come back at the game's close.
    if a.running {
        for item in &mut all {
            if let Item::Row(row) = item
                && writes_title_settings(row.id)
            {
                row.enabled = false;
            }
        }
    }
    all
}

/// Whether the row `id` writes the game's own settings file (`settings.ini`), which the F10 menu
/// writes while the game runs.
pub fn writes_title_settings(id: Id) -> bool {
    // A preset sets the game's frame rate, textures, shadows, mirrors and render size; ray
    // tracing, its five ray-tracing settings going into the game's minimum and out of it. That row
    // waits for the game's close whole, on and off too, rather than half of it.
    id == Id::FrameRate || id == Id::Preset || id == Id::RayTracing || title_values(id).is_some()
}

/// What the driver row says.
fn driver_line(a: &App) -> String {
    match a.driver {
        None => tr("Checking...", "Verificando...").to_owned(),
        Some(Driver::Set) => tr("NVIDIA's shader heap setting is set", "O ajuste de heap de shaders da NVIDIA está aplicado").to_owned(),
        Some(Driver::NeedsAdmin) => tr("Needed: one administrator prompt writes it", "Necessário: um pedido de administrador grava").to_owned(),
        Some(Driver::Failed) => tr("Not read: try as administrator", "Não lido: tente como administrador").to_owned(),
        Some(Driver::NotNvidia) => match a.pc.as_ref() {
            Some(p) if p.amd && a.options.amd_compatibility => {
                tr("AMD card: shaders made the way its driver takes them", "Placa AMD: shaders feitos do jeito que o driver aceita").to_owned()
            }
            Some(p) if p.amd => tr("AMD card: AMD's own waves (compatibility off)", "Placa AMD: ondas da própria AMD (compatibilidade desligada)").to_owned(),
            _ => tr("Not an NVIDIA card: nothing to set", "Não é uma placa NVIDIA: nada a ajustar").to_owned(),
        },
    }
}

// --- Places ---------------------------------------------------------------------------------

/// What the pointer is over: what a click there does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Nav(Page),
    Minimize,
    Maximize,
    Close,
    Play,
    /// A quick option beside PLAY.
    Chip(usize),
    /// A line of the home page's state.
    Status(usize),
    /// The offer of a newer version, on the bar.
    Update,
    Row(Id, Part),
    /// An entry of a page's index: the rows glide to that section.
    Section(usize),
    /// The animation's button ([`intro`]): closes it.
    CloseIntro,
}

fn inside(at: [i32; 4], x: i32, y: i32) -> bool {
    x >= at[0] && x < at[2] && y >= at[1] && y < at[3]
}

/// The window's own buttons, right to left: close, maximize, minimize.
fn window_buttons(w: i32) -> [(Hit, [i32; 4]); 3] {
    let at = |i: i32| [w - BUTTON_W * (i + 1), 0, w - BUTTON_W * i, BAR_H - 16];
    [(Hit::Close, at(0)), (Hit::Maximize, at(1)), (Hit::Minimize, at(2))]
}

/// The glass on the bar.
fn mark_place() -> [i32; 4] {
    [22, 16, 22 + Canvas::mark_width(&MARK, 24), 40]
}

/// A page's count of things to do, shown on its tab.
fn badge(a: &App, page: Page) -> usize {
    match page {
        Page::Mods => a.mods.updates(),
        Page::System => usize::from(a.updates.newer().is_some()) + a.checks.as_ref().map_or(0, |p| p.iter().filter(|p| p.blocking).count()),
        _ => 0,
    }
}

fn badges(a: &App) -> [usize; PAGES.len()] {
    PAGES.map(|page| badge(a, page))
}

/// The space either side of a tab's name.
const TAB_PAD: i32 = 11;

/// Each page's tab along the bar, as wide as its name (and its count, where it has one).
fn tabs(c: &Canvas, badges: &[usize; PAGES.len()]) -> Vec<(Page, [i32; 4])> {
    tabs_named(c, badges, &PAGES.map(Page::name))
}

fn tabs_named(c: &Canvas, badges: &[usize; PAGES.len()], names: &[&str; PAGES.len()]) -> Vec<(Page, [i32; 4])> {
    let mut x = mark_place()[2] + 18;
    PAGES
        .iter()
        .zip(badges)
        .zip(names)
        .map(|((&page, &n), name)| {
            let count = if n > 0 { c.text_width(&n.to_string(), 11, 700).max(8) + 18 } else { 0 };
            let w = c.text_width(name, 14, 600) + 2 * TAB_PAD + count;
            let at = [x, 0, x + w, BAR_H];
            x += w + 2;
            (page, at)
        })
        .collect()
}

/// What the bar's right side says, and where: the version, or an offer (`true`) of the newer one,
/// `tag`, said whole where the tabs leave room and by its name alone where they do not.
fn version_line(c: &Canvas, w: i32, tabs_end: i32, tag: Option<&str>, words: &str) -> (String, bool, [i32; 4]) {
    match tag {
        Some(tag) => {
            let whole = format!("{words} {tag}");
            let at = version_place(c, w, &whole, true);
            if at[0] >= tabs_end + 12 { (whole, true, at) } else { (tag.to_owned(), true, version_place(c, w, tag, true)) }
        }
        None => {
            let text = format!("Whiskey {}", update::VERSION);
            let at = version_place(c, w, &text, false);
            (text, false, at)
        }
    }
}

/// [`version_line`] for the window as it is.
fn version_now(c: &Canvas, a: &App, tabs: &[(Page, [i32; 4])]) -> (String, bool, [i32; 4]) {
    let end = tabs.last().map_or(0, |(_, at)| at[2]);
    version_line(c, a.size.0, end, a.updates.newer().map(|r| r.tag.as_str()), tr("Update to", "Atualizar para"))
}

/// Where that is, left of the window's buttons.
fn version_place(c: &Canvas, w: i32, text: &str, offer: bool) -> [i32; 4] {
    let right = w - 3 * BUTTON_W - 14;
    let wide = if offer { c.text_width(text, 12, 600) + 42 } else { c.text_width(text, 12, 400) };
    [right - wide, 13, right, 43]
}

/// Whether `(x, y)` is on the bar where the window is dragged by: not on a tab or a button.
pub fn on_caption(c: &Canvas, a: &App, x: i32, y: i32) -> bool {
    if y >= BAR_H || x >= a.size.0 - 3 * BUTTON_W {
        return false;
    }
    let tabs = tabs(c, &badges(a));
    let (_, offer, at) = version_now(c, a, &tabs);
    !tabs.iter().any(|(_, at)| inside(*at, x, y)) && !(offer && inside(at, x, y))
}

/// Where things are on the home page.
struct Home {
    wordmark: [i32; 4],
    tagline: [i32; 4],
    played: [i32; 4],
    /// The state's heading and its lines.
    state: [i32; 4],
    rows: [[i32; 4]; 5],
    /// Where the whiskey's surface is.
    liquid: i32,
    play: [i32; 4],
    quick: [[i32; 4]; 4],
    note: [i32; 4],
}

const STATE_LINE: i32 = 42;

fn home(w: i32, h: i32) -> Home {
    // The name and PLAY grow with the window, so a large screen is not a small corner of type.
    let big = ((h - FIRST_SIZE.1).max(0) as f32 / (2160 - FIRST_SIZE.1) as f32).min(1.0);
    let grow = |v: i32, by: f32| (v as f32 * (1.0 + by * big)).round() as i32;
    // Two fingers of whiskey: about a third of the window, never less than PLAY and its line need.
    // PLAY gives the quick options room in a narrow window.
    let (play_h, play_w) = (grow(72, 0.6), grow(292, 0.5).min((w - 2 * MARGIN) * 3 / 10));
    // On a wide screen the page keeps together at the left, and the glass has the right.
    let right = (w - MARGIN).min(MARGIN + grow(1240, 0.6));
    let held = play_h + 20 + 22;
    let liquid_h = (h * 32 / 100).max(held + 84);
    let liquid = h - liquid_h;
    let top = liquid + ((liquid_h - held) / 2).max(36) - 6;
    let play = [MARGIN, top, MARGIN + play_w, top + play_h];
    let left = play[2] + 32;
    let column = (right - left) / 4;
    let quick = std::array::from_fn(|i| [left + column * i as i32, play[1], left + column * (i as i32 + 1), play[3]]);
    let note = [MARGIN, play[3] + 20, right, play[3] + 42];
    // Above it: the name at the left, this PC's state at the right, both in the middle of the air.
    let state_w = grow(430, 0.4).min((right - MARGIN) / 2 - 24);
    let sx = right - state_w;
    let state_h = 30 + 5 * STATE_LINE;
    let sy = BAR_H + ((liquid - BAR_H - state_h) / 2).max(16);
    let state = [sx, sy, right, sy + 24];
    let rows = std::array::from_fn(|i| {
        let y = sy + 30 + i as i32 * STATE_LINE;
        [sx, y, right, y + STATE_LINE]
    });
    let word_h = grow(84, 1.0);
    let title_h = word_h + 14 + 26 + 22 + 32;
    let ty = BAR_H + ((liquid - BAR_H - title_h) / 2).max(16);
    let text_right = sx - 24;
    let wordmark = [MARGIN - 2, ty, text_right, ty + word_h];
    let tagline = [MARGIN, wordmark[3] + 14, text_right, wordmark[3] + 40];
    let played = [MARGIN, tagline[3] + 22, text_right, tagline[3] + 54];
    Home { wordmark, tagline, played, state, rows, liquid, play, quick, note }
}

/// The quick options beside PLAY: what each is, and what it is now.
fn chips(a: &App) -> [(&'static str, String); 4] {
    let o = &a.options;
    [
        (tr("Resolution", "Resolução"), o.resolution.clone().unwrap_or_else(|| tr("Game's own", "A do jogo").to_owned())),
        (tr("Frame-rate cap", "Limite de quadros"), format!("{} fps", o.frame_rate)),
        (tr("Display", "Exibição"), if o.fullscreen { tr("Full screen", "Tela cheia") } else { tr("Window", "Janela") }.to_owned()),
        (tr("Preset", "Predefinição"), Preset::of(o, &a.title).map_or_else(|| tr("Custom", "Personalizado").to_owned(), |p| p.name().to_owned())),
    ]
}

/// What a quick option changes: the row it stands for.
pub const CHIP_ROWS: [Id; 4] = [Id::Resolution, Id::FrameRate, Id::Display, Id::Preset];

/// Where things are on a page of rows: its title and what it is for, the index of its sections,
/// and the part the rows scroll in. The rows keep to a width the eye can follow from a row's name
/// to its control, and on a wide screen the whole stands in the middle.
struct Column {
    title: [i32; 4],
    about: [i32; 4],
    index: [i32; 4],
    view: [i32; 4],
}

const INDEX_W: i32 = 168;
const INDEX_LINE: i32 = 38;
const ROWS_W: i32 = 880;

fn column(w: i32, h: i32) -> Column {
    let left = MARGIN.max((w - (INDEX_W + 32 + ROWS_W)) / 2);
    let top = BAR_H + 116;
    let x = left + INDEX_W + 32;
    Column {
        title: [left, BAR_H + 20, w - MARGIN, BAR_H + 72],
        about: [left, BAR_H + 74, w - MARGIN, BAR_H + 98],
        index: [left, top, left + INDEX_W, h - 24],
        view: [x, top, (w - MARGIN - 8).min(x + ROWS_W), h - 10],
    }
}

const HEADING_H: i32 = 60;
const ROW_H: i32 = 64;
/// A cycle's width (its two arrows and its value between), and a control's height.
const CONTROL_W: i32 = 248;
const CONTROL_H: i32 = 34;
const ARROW_W: i32 = 32;

/// An item of a page of rows where it is drawn (already scrolled).
struct Laid {
    item: Item,
    at: [i32; 4],
}

/// The items of the page shown, a section's heading in front where it starts without one, each
/// with its place from the top of all of them and its height, and their height in all.
fn stack(c: &Canvas, a: &App) -> (Vec<(Item, i32, i32)>, i32) {
    let view = column(a.size.0, a.size.1).view;
    let mut list = items(a, a.page);
    if !matches!(list.first(), Some(Item::Heading(_))) {
        list.insert(0, Item::Heading(tr("General", "Geral")));
    }
    let mut y = 0;
    let mut all = Vec::with_capacity(list.len());
    for item in list {
        let height = match &item {
            // The first heading sits at the top, the others well below the group before them.
            Item::Heading(_) if y == 0 => HEADING_H - 24,
            Item::Heading(_) => HEADING_H,
            Item::Row(_) => ROW_H,
            Item::Text(text) => c.text_height(text, (view[2] - view[0] - 8).min(720), 13, 400) + 30,
        };
        all.push((item, y, height));
        y += height;
    }
    (all, y)
}

/// How far the rows of the page shown are scrolled now: where they were asked to be, or on their
/// way there from a section chosen in the index.
fn shown_scroll(a: &App, room: i32) -> i32 {
    let to = a.scroll[a.page.index()].clamp(0, room);
    match a.glide {
        Some((from, since)) => {
            let k = eased(a, since, GLIDE);
            (from as f32 + (to - from) as f32 * k).round() as i32
        }
        None => to,
    }
}

/// The rows of the page shown, each where it is, and how tall they are in all.
fn laid(c: &Canvas, a: &App) -> (Vec<Laid>, i32) {
    let view = column(a.size.0, a.size.1).view;
    let (all, tall) = stack(c, a);
    let scroll = shown_scroll(a, (tall - (view[3] - view[1])).max(0));
    let laid = all.into_iter().map(|(item, top, height)| Laid { item, at: [view[0], view[1] + top - scroll, view[2], view[1] + top + height - scroll] }).collect();
    (laid, tall)
}

/// How far the page shown can scroll: its rows' height past the view's.
pub fn scroll_room(c: &Canvas, a: &App) -> i32 {
    if a.page == Page::Home {
        return 0;
    }
    let view = column(a.size.0, a.size.1).view;
    (stack(c, a).1 - (view[3] - view[1])).max(0)
}

/// The sections of the page shown: each one's name and where it starts among the rows.
fn sections(c: &Canvas, a: &App) -> Vec<(&'static str, i32)> {
    stack(c, a)
        .0
        .into_iter()
        .filter_map(|(item, top, _)| match item {
            Item::Heading(name) => Some((name, top)),
            _ => None,
        })
        .collect()
}

/// How far the rows are scrolled on the screen now, gliding or not.
pub fn scroll_shown(c: &Canvas, a: &App) -> i32 {
    shown_scroll(a, scroll_room(c, a))
}

/// Where the rows scroll to for section `i`: its heading at the top, or as near as they go.
pub fn section_scroll(c: &Canvas, a: &App, i: usize) -> i32 {
    sections(c, a).get(i).map_or(0, |(_, top)| *top).min(scroll_room(c, a))
}

/// The section the reader is in: the one chosen in the index until the rows are scrolled by
/// hand, else the last one begun above the top of the view, or, scrolled to the end, the last one
/// that shows.
fn section_now(c: &Canvas, a: &App) -> usize {
    let all = sections(c, a);
    // The one chosen in the index, though the rows end before its heading reaches the top.
    if let Some(chosen) = a.section {
        return chosen.min(all.len().saturating_sub(1));
    }
    let view = column(a.size.0, a.size.1).view;
    let room = scroll_room(c, a);
    let scroll = shown_scroll(a, room);
    let reach = if room > 0 && scroll >= room { scroll + (view[3] - view[1]) - HEADING_H } else { scroll + 24 };
    all.iter().rposition(|(_, top)| *top <= reach).unwrap_or(0)
}

fn index_place(column: &Column, i: usize) -> [i32; 4] {
    // Level with the first heading's letters.
    let y = column.index[1] - 6 + i as i32 * INDEX_LINE;
    [column.index[0], y, column.index[2], y + INDEX_LINE]
}

/// A row's control: each part a click can be on.
fn control_places(c: &Canvas, row: &Row, at: [i32; 4]) -> Vec<(Part, [i32; 4])> {
    let right = at[2] - 18;
    let mid = (at[1] + at[3]) / 2;
    let (top, bottom) = (mid - CONTROL_H / 2, mid + CONTROL_H / 2);
    let button = |label: &str, right: i32| {
        let w = (c.text_width(label, 13, 600) + 36).max(98);
        [right - w, top, right, bottom]
    };
    match &row.control {
        // Either half of it: the left goes back one, the right on one, as its arrows say.
        Control::Cycle(_) => {
            let left = right - CONTROL_W;
            vec![(Part::Back, [left, top, left + CONTROL_W / 2, bottom]), (Part::Next, [left + CONTROL_W / 2, top, right, bottom])]
        }
        Control::Switch(_) => vec![(Part::Next, [right - 150, top - 4, right, bottom + 4])],
        Control::Button(label) => vec![(Part::Next, button(label, right))],
        Control::Buttons(quiet, main) => {
            let main = button(main, right);
            vec![(Part::Back, button(quiet, main[0] - 8)), (Part::Next, main)]
        }
        Control::Value(_) => Vec::new(),
    }
}

/// Where each thing a click acts on is.
fn targets(c: &Canvas, a: &App) -> Vec<(Hit, [i32; 4])> {
    let (w, h) = a.size;
    let mut t: Vec<(Hit, [i32; 4])> = window_buttons(w).to_vec();
    let tabs = tabs(c, &badges(a));
    let (_, offer, at) = version_now(c, a, &tabs);
    for (page, at) in tabs {
        t.push((Hit::Nav(page), at));
    }
    if offer {
        t.push((Hit::Update, at));
    }
    if a.page == Page::Home {
        let g = home(w, h);
        t.push((Hit::Play, g.play));
        for (i, at) in g.quick.iter().enumerate() {
            t.push((Hit::Chip(i), *at));
        }
        for (i, r) in g.rows.iter().enumerate() {
            if home_row_acts(a, i) {
                t.push((Hit::Status(i), *r));
            }
        }
    } else {
        let col = column(w, h);
        for i in 0..sections(c, a).len() {
            t.push((Hit::Section(i), index_place(&col, i)));
        }
        let view = col.view;
        for l in laid(c, a).0 {
            let Item::Row(row) = &l.item else { continue };
            if !row.enabled || l.at[3] <= view[1] || l.at[1] >= view[3] {
                continue;
            }
            for (part, at) in control_places(c, row, l.at) {
                // Only the part of it in the view.
                let at = [at[0], at[1].max(view[1]), at[2], at[3].min(view[3])];
                if at[1] < at[3] {
                    t.push((Hit::Row(row.id, part), at));
                }
            }
        }
    }
    t
}

/// Whether a click on line `i` of the home page's state does something now.
fn home_row_acts(a: &App, i: usize) -> bool {
    match i {
        0 => a.game != GameState::Searching && !a.running,
        2 => !a.absent.is_empty() && a.downloading.is_none(),
        3 => matches!(a.driver, Some(Driver::NeedsAdmin | Driver::Failed)),
        4 => a.checks.is_some(),
        _ => false,
    }
}

pub fn hit_at(c: &Canvas, a: &App, x: i32, y: i32) -> Option<Hit> {
    // Under the animation only its button and the window's own are clicked.
    if let Some(showing) = &a.intro {
        return window_buttons(a.size.0)
            .into_iter()
            .chain([(Hit::CloseIntro, intro_place(a, showing).1)])
            .find(|(_, at)| inside(*at, x, y))
            .map(|(hit, _)| hit);
    }
    targets(c, a).into_iter().find(|(_, at)| inside(*at, x, y)).map(|(hit, _)| hit)
}

// --- Motion ---------------------------------------------------------------------------------

/// How long a thing takes to light up under the pointer.
pub const HOVER: Duration = Duration::from_millis(130);
/// A page coming in: the line under the tabs slides to its tab, and the page shows through.
pub const PAGE_IN: Duration = Duration::from_millis(220);
/// A switch's knob going over, a value giving way to the next.
pub const TOGGLE: Duration = Duration::from_millis(160);
/// The rows gliding to a section chosen in the index.
pub const GLIDE: Duration = Duration::from_millis(280);

/// How far a movement begun at `since` and lasting `length` has gone, eased out (quick, then
/// settling, as a thing set down does): 1 once it is over, and at once where Windows' own
/// animations are off.
fn eased(a: &App, since: Instant, length: Duration) -> f32 {
    if !a.motion {
        return 1.0;
    }
    let t = (since.elapsed().as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// Whether something is still on its way: while it is the window is painted at each frame, and
/// once it is not, no more.
pub fn moving(a: &App) -> bool {
    a.motion
        && (a.page_from.is_some_and(|(_, since)| since.elapsed() < PAGE_IN)
            || a.changed.is_some_and(|(_, _, since)| since.elapsed() < TOGGLE)
            || a.glide.is_some_and(|(_, since)| since.elapsed() < GLIDE))
}

/// Whether Windows' own animations are on (Accessibility, Visual effects, Animation effects).
pub fn motion_on() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: i32 = 1;
    // SAFETY: a plain query that writes one BOOL into ours.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    read == 0 || on != 0
}

/// How much a thing under the pointer is lit: 0 to 1, rising over a moment from when the
/// pointer came.
fn lit(a: &App, hit: Hit) -> f32 {
    if a.hover != Some(hit) {
        return 0.0;
    }
    if !a.motion {
        return 1.0;
    }
    let t = (a.hover_since.elapsed().as_secs_f32() / HOVER.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

fn alpha(from: u8, to: u8, k: f32) -> u8 {
    (f32::from(from) + (f32::from(to) - f32::from(from)) * k.clamp(0.0, 1.0)).round() as u8
}

fn lerp(from: i32, to: i32, k: f32) -> i32 {
    (from as f32 + (to - from) as f32 * k).round() as i32
}

// --- Drawing --------------------------------------------------------------------------------

/// The background at one size, drawn once and copied at each paint: the user's picture (or the
/// brand's dark field with the glass held up to a warm light) under the shades that keep text
/// legible, and the same with the home page's whiskey. Both are made together, so going to the
/// home page and back is a copy, not a drawing.
pub struct Backdrop {
    pub key: (u64, i32, i32),
    pub pixels: Vec<u32>,
    pub home: Vec<u32>,
}

impl Backdrop {
    /// Draws both into `c` (the whole canvas) for a window of `size` units.
    pub fn draw(c: &mut Canvas, key: (u64, i32, i32), size: (i32, i32), picture: Option<&crate::picture::Picture>) -> Backdrop {
        draw_backdrop(c, size, picture);
        let pixels = c.pixels().to_vec();
        draw_liquid(c, size, picture.is_some());
        Backdrop { key, pixels, home: c.pixels().to_vec() }
    }

    /// The one for `page`.
    pub fn of(&self, page: Page) -> &[u32] {
        if page == Page::Home { &self.home } else { &self.pixels }
    }
}

/// Draws the background into `c` (the whole canvas) for a window of `size` units.
fn draw_backdrop(c: &mut Canvas, size: (i32, i32), picture: Option<&crate::picture::Picture>) {
    let (w, h) = size;
    match picture {
        Some(p) => {
            c.stretch(&p.bgra, p.width, p.height, crate::picture::cover(p.width, p.height, c.w as u32, c.h as u32));
            // A picture is shaded well down: any may be bright where the text stands, and the
            // quiet text (the state's names, the index) must still read on it at 4.5:1.
            c.fade([0, 0, w, h], BLACK, 196, 196, true);
            c.fade([0, BAR_H, w * 3 / 5, h], BLACK, 40, 0, false);
        }
        None => {
            c.fill([0, 0, w, h], 0, Paint::Down(INK_HIGH, INK), 255);
            // The glass, large, at the right, held up to a warm light behind it.
            let tall = ((h - BAR_H) * 4 / 5).min(620);
            let wide = Canvas::mark_width(&MARK, tall);
            let (gx, gy) = (w - wide + wide / 6, BAR_H + 10);
            c.light(gx + wide / 2, gy + tall / 2, wide * 3 / 4, AMBER, 26);
            c.light(-w / 6, h, w * 2 / 3, COPPER, 30);
            c.mark(&MARK, gx, gy, tall, CREAM, 11);
        }
    }
    // The bar is darker, whatever is behind it.
    c.fade([0, 0, w, BAR_H + 24], BLACK, 150, 0, true);
    if picture.is_none() {
        c.grain(2);
    }
}

/// The home page's whiskey over the background already in `c`.
fn draw_liquid(c: &mut Canvas, size: (i32, i32), picture: bool) {
    let (w, h) = size;
    {
        let surface = home(w, h).liquid;
        let opaque = if picture { 236 } else { 255 };
        // Lighter just under its surface, darker toward the foot of the glass.
        let bend = surface + (h - surface) * 2 / 5;
        c.fill([0, surface, w, bend], 0, Paint::Down(LIQUID_TOP, LIQUID_MID), opaque);
        c.fill([0, bend, w, h], 0, Paint::Down(LIQUID_MID, LIQUID_FOOT), opaque);
        // Light through the glass, caught where PLAY stands.
        c.clip([0, surface, w, h]);
        c.light(w / 5, surface, w * 2 / 5, AMBER_HOT, 30);
        c.unclip();
        // The surface: a bright line with a glow above it.
        c.fade([0, surface - 18, w, surface], AMBER, 0, 46, true);
        c.fill([0, surface - 1, w, surface + 1], 0, AMBER_HOT, 235);
        // Its own grain, so its long blend shows no bands.
        if !picture {
            c.clip([0, surface + 1, w, h]);
            c.grain(2);
            c.unclip();
        }
    }
}

/// Draws the page into `c`, over the background already there; `backdrop` is that background,
/// shown through a page as it comes in.
pub fn paint(c: &mut Canvas, a: &App, backdrop: &[u32]) {
    let (w, h) = a.size;
    if a.page == Page::Home {
        paint_home(c, a);
    } else {
        paint_rows(c, a);
    }
    // A page coming in: the background shows through it less and less.
    if let Some((_, since)) = a.page_from {
        let k = eased(a, since, PAGE_IN);
        if k < 1.0 {
            c.veil(backdrop, [0, BAR_H, w, h], alpha(255, 0, k));
        }
    }
    paint_bar(c, a);
    if let Some(showing) = &a.intro {
        paint_intro(c, a, showing);
    }
}

/// The bar: the glass, the pages, the version (or a newer one) and the window's buttons.
fn paint_bar(c: &mut Canvas, a: &App) {
    let w = a.size.0;
    let m = mark_place();
    c.mark(&MARK, m[0], m[1], m[3] - m[1], CREAM, 240);
    let counts = badges(a);
    let tabs = tabs(c, &counts);
    for (i, (page, at)) in tabs.iter().enumerate() {
        let (here, k) = (a.page == *page, lit(a, Hit::Nav(*page)));
        let colour = if here { CREAM } else { DIM.mix(CREAM, 0.35 + 0.65 * k) };
        let count = counts[i];
        let text_right = if count > 0 { at[2] - TAB_PAD - (c.text_width(&count.to_string(), 11, 700).max(8) + 12) - 6 } else { at[2] - TAB_PAD };
        c.text(page.name(), [at[0] + TAB_PAD, at[1], text_right, at[3] - 2], 14, if here { 600 } else { 400 }, colour, DT_LEFT);
        if count > 0 {
            let text = count.to_string();
            let bw = c.text_width(&text, 11, 700).max(8) + 12;
            let pill = [at[2] - TAB_PAD - bw, BAR_H / 2 - 10, at[2] - TAB_PAD, BAR_H / 2 + 8];
            c.fill(pill, 9, AMBER, 255);
            c.text(&text, pill, 11, 700, ON_AMBER, DT_CENTER);
        }
    }
    // The line under the page shown: whiskey's surface, sliding from the tab left as a page comes.
    if let Some(&(_, to)) = tabs.iter().find(|(p, _)| *p == a.page) {
        let from = a.page_from.and_then(|(from, _)| tabs.iter().find(|(p, _)| *p == from)).map_or(to, |(_, at)| *at);
        let k = a.page_from.map_or(1.0, |(_, since)| eased(a, since, PAGE_IN));
        let (left, right) = (lerp(from[0], to[0], k) + TAB_PAD, lerp(from[2], to[2], k) - TAB_PAD);
        let line = [left, BAR_H - 12, right, BAR_H - 9];
        c.shadow(line, 2, 10, 0, AMBER, 70);
        c.fill(line, 2, Paint::Down(AMBER_HOT, AMBER), 255);
    }
    let (text, offer, at) = version_now(c, a, &tabs);
    let end = tabs.last().map_or(0, |(_, t)| t[2]);
    if offer {
        let k = lit(a, Hit::Update);
        c.fill(at, 15, AMBER, alpha(36, 70, k));
        c.outline(at, 15, 1.0, AMBER, 150);
        c.icon(symbol::UP, [at[0] + 8, at[1], at[0] + 30, at[3]], 12, AMBER_HOT);
        c.text(&text, [at[0] + 30, at[1], at[2] - 12, at[3]], 12, 600, CREAM, DT_LEFT | DT_END_ELLIPSIS);
    } else if at[0] > end + 16 {
        c.text(&text, at, 12, 400, DIM, DT_RIGHT);
    }
    for (hit, at) in window_buttons(w) {
        let k = lit(a, hit);
        let (colour, symbol) = match hit {
            Hit::Close => (BAD, symbol::CLOSE),
            Hit::Maximize => (CREAM, if a.maximized { symbol::RESTORE } else { symbol::MAXIMIZE }),
            _ => (CREAM, symbol::MINIMIZE),
        };
        if k > 0.0 {
            c.fill(at, 0, colour, alpha(0, if hit == Hit::Close { 230 } else { 30 }, k));
        }
        c.icon(symbol, at, 10, if hit == Hit::Close && k > 0.5 { WHITE } else { SOFT });
    }
}

/// What PLAY says, and whether it can be pressed.
fn play_label(a: &App) -> (&'static str, bool) {
    if a.running {
        (tr("RUNNING", "EM JOGO"), false)
    } else if a.updates.working.is_some() {
        (tr("UPDATING...", "ATUALIZANDO..."), false)
    } else if a.downloading.is_some() {
        (tr("DOWNLOADING...", "BAIXANDO..."), false)
    } else {
        match a.game {
            GameState::Searching => (tr("SEARCHING...", "PROCURANDO..."), false),
            GameState::NotFound => (tr("GAME NOT FOUND", "JOGO NÃO ENCONTRADO"), false),
            GameState::Found => (tr("PLAY", "JOGAR"), true),
        }
    }
}

/// The home page's state: each line's name, what it says, its colour and whether it asks for
/// something.
fn home_rows(a: &App) -> [(&'static str, String, Rgb, bool); 5] {
    let pc = a.pc.as_ref();
    [
        (
            tr("Game", "Jogo"),
            match a.game {
                GameState::Searching => tr("Looking for the game on this PC...", "Procurando o jogo neste PC...").to_owned(),
                GameState::Found => a.options.game_dir.clone(),
                GameState::NotFound => tr("Not found: click to choose its program", "Não encontrado: clique para escolher o programa").to_owned(),
            },
            match a.game {
                GameState::Searching => DIM,
                GameState::Found => GOOD,
                GameState::NotFound => WARN,
            },
            a.game == GameState::NotFound,
        ),
        (
            tr("This PC", "Este PC"),
            pc.map_or_else(
                || tr("Reading the graphics card...", "Lendo a placa de vídeo...").to_owned(),
                |p| {
                    // The card's name without its maker's, which the line has no room for.
                    let card = ["NVIDIA GeForce ", "NVIDIA ", "AMD Radeon ", "AMD ", "Intel(R) "]
                        .iter()
                        .find_map(|maker| p.card.strip_prefix(maker))
                        .unwrap_or(if p.card.is_empty() { tr("Graphics card", "Placa de vídeo") } else { &p.card });
                    format!("{card}, {:.0} GB {}, {:.0} GB RAM", p.vram_mb as f64 / 1024.0, tr("video", "de vídeo"), p.ram_mb as f64 / 1024.0)
                },
            ),
            if pc.is_some() { GOOD } else { DIM },
            false,
        ),
        (
            "DLSS / FSR",
            match (&a.downloading, a.absent.is_empty()) {
                (Some(p), _) => format!("{} {p}", tr("Downloading", "Baixando")),
                (None, true) => tr("DLSS, Streamline and FSR ready", "DLSS, Streamline e FSR prontos").to_owned(),
                (None, false) => format!("{} {}: {}", tr("Missing", "Faltando"), a.absent.join(", "), tr("click to download", "clique para baixar")),
            },
            if a.absent.is_empty() { GOOD } else { WARN },
            !a.absent.is_empty(),
        ),
        (
            "Driver",
            driver_line(a),
            match a.driver {
                None => DIM,
                Some(Driver::NeedsAdmin | Driver::Failed) => WARN,
                _ => GOOD,
            },
            matches!(a.driver, Some(Driver::NeedsAdmin | Driver::Failed)),
        ),
        (
            tr("Check", "Verificação"),
            match a.checks.as_deref() {
                None => tr("Checking the install...", "Verificando a instalação...").to_owned(),
                Some([]) => tr("No problem found", "Nenhum problema encontrado").to_owned(),
                Some([one]) => one.text.clone(),
                Some([first, rest @ ..]) => format!("{}  (+{})", first.text, rest.len()),
            },
            match a.checks.as_deref() {
                None => DIM,
                Some([]) => GOOD,
                Some(p) if p.iter().any(|p| p.blocking) => BAD,
                Some(_) => WARN,
            },
            a.checks.as_ref().is_some_and(|p| !p.is_empty()),
        ),
    ]
}

fn paint_home(c: &mut Canvas, a: &App) {
    let (w, h) = a.size;
    let g = home(w, h);
    // The name, and what Whiskey is for.
    c.mark(&WORDMARK, g.wordmark[0], g.wordmark[1], g.wordmark[3] - g.wordmark[1], CREAM, 255);
    c.text(tr("Play it your way, on the PC you have.", "Jogue do seu jeito, no PC que você tem."), g.tagline, 18, 400, SOFT, DT_LEFT | DT_END_ELLIPSIS);
    if let Some(played) = a.stats.played() {
        let size = 24;
        let wide = c.display_width(&played, size);
        c.display(&played, [g.played[0], g.played[1], g.played[0] + wide + 2, g.played[3]], size, CREAM, DT_LEFT);
        c.text(tr("played", "de jogo"), [g.played[0] + wide + 8, g.played[1] + 3, g.played[2], g.played[3]], 13, 400, DIM, DT_LEFT);
    }

    // This PC's state: a line each, its mark coloured as it stands.
    c.text(tr("This PC now", "Este PC agora"), g.state, 13, 600, DIM, DT_LEFT);
    for (i, (label, text, mark, alert)) in home_rows(a).iter().enumerate() {
        let r = g.rows[i];
        let k = lit(a, Hit::Status(i));
        c.fill([r[0], r[1], r[2], r[1] + 1], 0, CREAM, 18);
        if i == 4 {
            c.fill([r[0], r[3] - 1, r[2], r[3]], 0, CREAM, 18);
        }
        if k > 0.0 {
            c.fill([r[0] - 10, r[1] + 3, r[2] + 10, r[3] - 3], 8, CREAM, alpha(0, 16, k));
        }
        let mid = (r[1] + r[3]) / 2;
        c.fill([r[0] + 1, mid - 4, r[0] + 9, mid + 4], 2, *mark, 255);
        c.text(label, [r[0] + 22, r[1], r[0] + 118, r[3]], 12, 600, DIM, DT_LEFT | DT_END_ELLIPSIS);
        let acts = home_row_acts(a, i);
        let right = if acts { r[2] - 24 } else { r[2] };
        // The game's line is its folder once found, shortened in its middle as a path is.
        let format = if i == 0 && a.game == GameState::Found { DT_LEFT | DT_PATH_ELLIPSIS } else { DT_LEFT | DT_END_ELLIPSIS };
        let colour = if *alert { AMBER_HOT.mix(CREAM, 0.15 * (1.0 - k)) } else { CREAM };
        c.text(text, [r[0] + 122, r[1], right, r[3]], 13, 400, colour, format);
        if acts {
            c.icon(symbol::RIGHT, [r[2] - 20, r[1], r[2], r[3]], 9, DIM.mix(AMBER_HOT, k));
        }
    }

    // In the whiskey: PLAY, dark as the glass's foot, and the quick options.
    let (label, ready) = play_label(a);
    let k = if ready { lit(a, Hit::Play) } else { 0.0 };
    let tall = g.play[3] - g.play[1];
    c.shadow(g.play, 16, 28, 10, Rgb(24, 10, 0), alpha(120, 160, k));
    c.fill(g.play, 16, Paint::Down(INK_HIGH.mix(RAISED, k), INK), if ready { 255 } else { 190 });
    c.outline(g.play, 16, 1.0, CREAM, alpha(16, 40, k));
    let room = g.play[2] - g.play[0] - 40;
    // The label as large as PLAY allows, smaller where a long one has to fit.
    let mut size = tall * 38 / 72;
    while size > 14 && c.display_width(label, size) + if ready { size + 14 } else { 0 } > room {
        size -= 1;
    }
    let text_w = c.display_width(label, size);
    if ready {
        let mid = (g.play[0] + g.play[2] + size * 2 / 3 + 14) / 2;
        let icon = [mid - text_w / 2 - size - 10, g.play[1], mid - text_w / 2 - 8, g.play[3]];
        c.icon(symbol::PLAY, icon, size * 3 / 5, AMBER.mix(AMBER_HOT, k));
        c.display(label, [mid - text_w / 2, g.play[1], g.play[2], g.play[3]], size, CREAM, DT_LEFT);
    } else {
        c.display(label, g.play, size, SOFT, DT_CENTER);
    }
    let on_liquid = CREAM.mix(LIQUID_TOP, 0.22);
    for (i, ((name, value), at)) in chips(a).iter().zip(g.quick).enumerate() {
        let k = lit(a, Hit::Chip(i));
        if k > 0.0 {
            c.fill([at[0] + 4, at[1], at[2] - 4, at[3]], 12, CREAM, alpha(0, 26, k));
        }
        c.fill([at[0], at[1] + 8, at[0] + 1, at[3] - 8], 0, CREAM, 56);
        let tall = at[3] - at[1];
        // As large as the column lets the value be read whole.
        let mut value_size = (tall * 26 / 72).max(20);
        while value_size > 16 && c.display_width(value, value_size) > at[2] - at[0] - 26 {
            value_size -= 1;
        }
        let block = 18 + value_size + 6;
        let top = at[1] + (tall - block) / 2;
        c.text(name, [at[0] + 18, top, at[2] - 8, top + 18], 12, 600, on_liquid, DT_LEFT | DT_END_ELLIPSIS);
        c.display(value, [at[0] + 18, top + 18, at[2] - 8, top + 18 + value_size + 8], value_size, CREAM, DT_LEFT | DT_END_ELLIPSIS);
    }
    let note = if !a.note.is_empty() {
        a.note.as_str()
    } else if ready {
        tr(
            "Ready. The first start prepares the game's shaders; later ones are quick.",
            "Pronto. A primeira abertura prepara os shaders do jogo; as próximas são rápidas.",
        )
    } else {
        ""
    };
    c.text(note, g.note, 13, 400, on_liquid, DT_LEFT | DT_END_ELLIPSIS);
}

fn paint_rows(c: &mut Canvas, a: &App) {
    let (w, h) = a.size;
    let col = column(w, h);
    let view = col.view;
    c.display(a.page.name(), col.title, 40, CREAM, DT_LEFT);
    c.text(a.page.about(), col.about, 14, 400, SOFT, DT_LEFT | DT_END_ELLIPSIS);

    // The index: each section, the one read now marked by the amber line.
    let now = section_now(c, a);
    let all = sections(c, a);
    if let (Some(first), Some(last)) = (all.first().map(|_| index_place(&col, 0)), all.len().checked_sub(1).map(|i| index_place(&col, i))) {
        c.fill([first[0], first[1] + 6, first[0] + 2, last[3] - 6], 0, CREAM, 22);
    }
    for (i, (name, _)) in all.iter().enumerate() {
        let at = index_place(&col, i);
        let k = lit(a, Hit::Section(i));
        let here = i == now;
        if here {
            c.fill([at[0], at[1] + 6, at[0] + 2, at[3] - 6], 1, AMBER, 255);
        }
        let colour = if here { CREAM } else { DIM.mix(CREAM, k) };
        c.text(name, [at[0] + 16, at[1], at[2], at[3]], 14, if here { 600 } else { 400 }, colour, DT_LEFT | DT_END_ELLIPSIS);
    }

    let (laid, tall) = laid(c, a);
    let room = (tall - (view[3] - view[1])).max(0);
    let scroll = shown_scroll(a, room);
    c.clip(view);
    // The rows of a section stand together on one surface, a hairline between each two.
    let mut i = 0;
    while i < laid.len() {
        if !matches!(laid[i].item, Item::Row(_)) {
            i += 1;
            continue;
        }
        let first = i;
        while i < laid.len() && matches!(laid[i].item, Item::Row(_)) {
            i += 1;
        }
        let (top, bottom) = (laid[first].at[1], laid[i - 1].at[3]);
        if bottom <= view[1] || top >= view[3] {
            continue;
        }
        let group = [view[0], top, view[2], bottom];
        c.fill(group, 14, PANEL, 226);
        c.outline(group, 14, 1.0, CREAM, 16);
        for l in &laid[first + 1..i] {
            c.fill([view[0] + 20, l.at[1], view[2] - 20, l.at[1] + 1], 0, CREAM, 13);
        }
    }
    for l in &laid {
        if l.at[3] <= view[1] || l.at[1] >= view[3] {
            continue;
        }
        let at = l.at;
        match &l.item {
            Item::Heading(text) => {
                c.display(text, [at[0] + 2, at[3] - 36, at[2], at[3] - 10], 21, CREAM, DT_LEFT);
            }
            Item::Text(text) => {
                let right = (at[2] - 4).min(at[0] + 2 + 720);
                c.text(text, [at[0] + 2, at[1] + 14, right, at[3]], 13, 400, SOFT, DT_LEFT | DT_WORDBREAK);
            }
            Item::Row(row) => paint_row(c, a, row, at),
        }
    }
    c.unclip();
    // Where more rows follow, they go under a shade at the foot.
    if scroll < room {
        c.fade([0, view[3] - 30, w, view[3]], INK, 0, 220, true);
    }
    // How far down the rows are: a narrow glass, the amber in it where the view is.
    if tall > view[3] - view[1] {
        let length = view[3] - view[1] - 16;
        let tube = [view[2] + 14, view[1], view[2] + 19, view[1] + length];
        c.fill(tube, 3, CREAM, 16);
        let thumb = (length * (view[3] - view[1]) / tall).max(30);
        let top = tube[1] + (length - thumb) * scroll / room.max(1);
        c.fill([tube[0], top, tube[2], top + thumb], 3, Paint::Down(AMBER_HOT, COPPER), 235);
    }
    // What was just done, at the foot of the page.
    if !a.note.is_empty() {
        let text_w = c.text_width(&a.note, 13, 600).min(view[2] - view[0] - 80);
        let mid = (view[0] + view[2]) / 2;
        let at = [mid - text_w / 2 - 34, h - 62, mid + text_w / 2 + 22, h - 24];
        c.shadow(at, 19, 22, 8, BLACK, 170);
        c.fill(at, 19, RAISED, 252);
        c.outline(at, 19, 1.0, AMBER, 70);
        c.fill([at[0] + 16, (at[1] + at[3]) / 2 - 4, at[0] + 24, (at[1] + at[3]) / 2 + 4], 2, AMBER, 255);
        c.text(&a.note, [at[0] + 34, at[1], at[2] - 16, at[3]], 13, 600, CREAM, DT_LEFT | DT_END_ELLIPSIS);
    }
}

fn paint_row(c: &mut Canvas, a: &App, row: &Row, at: [i32; 4]) {
    let places = control_places(c, row, at);
    let over = places.iter().any(|(part, _)| a.hover == Some(Hit::Row(row.id, *part)));
    if over {
        c.fill([at[0] + 6, at[1] + 5, at[2] - 6, at[3] - 5], 10, CREAM, 8);
    }
    let left = places.iter().map(|(_, p)| p[0]).min().unwrap_or(at[2] - 18);
    let text_right = match &row.control {
        Control::Value(v) if !v.is_empty() => at[2] - 18 - c.text_width(v, 13, 600) - 16,
        Control::Value(_) => at[2] - 18,
        _ => left - 18,
    };
    let (name, hint) = if row.enabled { (CREAM, DIM) } else { (DIM, FAINT) };
    if row.alert {
        let mid = (at[1] + at[3]) / 2;
        c.fill([at[0] + 7, mid - 3, at[0] + 13, mid + 3], 2, AMBER, 255);
    }
    if row.hint.is_empty() {
        c.text(&row.name, [at[0] + 20, at[1], text_right, at[3]], 14, 600, name, DT_LEFT | DT_END_ELLIPSIS);
    } else {
        c.text(&row.name, [at[0] + 20, at[1] + 11, text_right, at[1] + 33], 14, 600, name, DT_LEFT | DT_END_ELLIPSIS);
        let format = if matches!(row.id, Id::GameFolder | Id::OpenFolder) { DT_PATH_ELLIPSIS } else { DT_END_ELLIPSIS };
        c.text(&row.hint, [at[0] + 20, at[1] + 33, text_right, at[1] + 53], 12, 400, hint, DT_LEFT | format);
    }
    let k = |part: Part| lit(a, Hit::Row(row.id, part));
    let place = |part: Part| places.iter().find(|(p, _)| *p == part).map(|(_, at)| *at);
    // A value just changed: which way, and how far it has come.
    let change = a.changed.filter(|(id, ..)| *id == row.id).map(|(_, part, since)| (part, eased(a, since, TOGGLE)));
    let draw_button = |c: &mut Canvas, label: &str, at: [i32; 4], k: f32, main: bool| {
        if main && row.alert && row.enabled {
            c.fill(at, 10, Paint::Down(AMBER_HOT.mix(WHITE, 0.08 * k), AMBER), 255);
            c.text(label, at, 13, 600, ON_AMBER, DT_CENTER);
        } else if main {
            c.fill(at, 10, AMBER, if row.enabled { alpha(24, 56, k) } else { 10 });
            c.outline(at, 10, 1.0, AMBER, if row.enabled { 150 } else { 50 });
            c.text(label, at, 13, 600, if row.enabled { AMBER.mix(AMBER_HOT, k) } else { FAINT }, DT_CENTER);
        } else {
            c.fill(at, 10, CREAM, alpha(8, 24, k));
            c.outline(at, 10, 1.0, CREAM, 30);
            c.text(label, at, 13, 600, if row.enabled { SOFT.mix(CREAM, k) } else { FAINT }, DT_CENTER);
        }
    };
    match &row.control {
        Control::Cycle(value) => {
            let (Some(back), Some(next)) = (place(Part::Back), place(Part::Next)) else { return };
            let (l, r) = (back[0], next[2]);
            let (t, b) = (back[1], back[3]);
            let arrows = [(Part::Back, [l, t, l + ARROW_W, b], symbol::LEFT), (Part::Next, [r - ARROW_W, t, r, b], symbol::RIGHT)];
            for (part, at, symbol) in arrows {
                let k = if row.enabled { k(part) } else { 0.0 };
                c.fill(at, 9, CREAM, alpha(10, 30, k));
                c.icon(symbol, at, 9, if row.enabled { SOFT.mix(AMBER_HOT, k) } else { FAINT });
            }
            let field = [l + ARROW_W + 6, t, r - ARROW_W - 6, b];
            c.fill(field, 9, BLACK, 80);
            c.outline(field, 9, 1.0, CREAM, if over { 34 } else { 22 });
            // The new value comes in from the side its arrow points to.
            let shift = change.map_or(0, |(part, k)| ((1.0 - k) * if part == Part::Back { -12.0 } else { 12.0 }).round() as i32);
            let view = column(a.size.0, a.size.1).view;
            c.clip([field[0], field[1].max(view[1]), field[2], field[3].min(view[3])]);
            c.text(value, [field[0] + 8 + shift, t, field[2] - 8 + shift, b], 13, 600, if row.enabled { CREAM } else { DIM }, DT_CENTER | DT_END_ELLIPSIS);
            c.clip(view);
        }
        Control::Switch(on) => {
            let Some(whole) = place(Part::Next) else { return };
            let mid = (whole[1] + whole[3]) / 2;
            let track = [whole[2] - 46, mid - 13, whole[2], mid + 13];
            // How far over the knob is: 1 at on, sliding there from where it was.
            let at_on = match change {
                Some((_, k)) if *on => k,
                Some((_, k)) => 1.0 - k,
                None if *on => 1.0,
                None => 0.0,
            };
            let hover = k(Part::Next);
            let lit_track: u8 = if row.enabled { 255 } else { 110 };
            c.fill(track, 13, BLACK, 100);
            c.outline(track, 13, 1.0, CREAM, alpha(44, 90, hover));
            if at_on > 0.0 {
                c.fill(track, 13, Paint::Down(AMBER_HOT, AMBER), (f32::from(lit_track) * at_on) as u8);
            }
            let x = lerp(track[0] + 4, track[2] - 22, at_on);
            c.fill([x, mid - 9, x + 18, mid + 9], 9, DIM.mix(ON_AMBER, at_on), 255);
            let colour = if *on && row.enabled { CREAM } else { DIM };
            c.text(on_off(*on), [whole[0], whole[1], track[0] - 12, whole[3]], 12, 600, colour, DT_RIGHT);
        }
        Control::Button(label) => {
            if let Some(at) = place(Part::Next) {
                draw_button(c, label, at, k(Part::Next), true);
            }
        }
        Control::Buttons(quiet, main) => {
            if let Some(at) = place(Part::Back) {
                draw_button(c, quiet, at, k(Part::Back), false);
            }
            if let Some(at) = place(Part::Next) {
                draw_button(c, main, at, k(Part::Next), true);
            }
        }
        Control::Value(value) => {
            c.text(value, [text_right + 8, at[1], at[2] - 18, at[3]], 13, 600, SOFT, DT_RIGHT | DT_END_ELLIPSIS);
        }
    }
}

/// The height of a line of the animation's card, and of its foot.
const INTRO_ROW: i32 = 50;
const INTRO_FOOT: i32 = 84;

/// Where the animation's card sits once risen, and its button.
pub fn intro_place(a: &App, showing: &crate::Showing) -> ([i32; 4], [i32; 4]) {
    let (pw, ph) = a.size;
    let lines = intro::content(showing.kind).3.len() as i32;
    let w = 640.min(pw - 96);
    let h = 132 + lines * INTRO_ROW + 16 + INTRO_FOOT;
    let (x, y) = ((pw - w) / 2, (ph - h) / 2);
    let foot = y + h - INTRO_FOOT;
    ([x, y, x + w, y + h], [x + w - 32 - 168, foot + 18, x + w - 32, foot + INTRO_FOOT - 18])
}

/// The animation over the page ([`intro`]) where it is now: the page dimmed, the card risen into
/// place with whiskey in its foot, its heading, its lines coming in one after the other, and its
/// button standing in the whiskey.
fn paint_intro(c: &mut Canvas, a: &App, showing: &crate::Showing) {
    let (pw, ph) = a.size;
    let (_, title, subtitle, items) = intro::content(showing.kind);
    // The version it is about, beside the title, in place of a label above it.
    let kicker = format!("v{}", update::VERSION);
    let ms = |since: Instant| since.elapsed().as_secs_f32() * 1000.0;
    let k = intro::look(ms(showing.began), items.len(), showing.closing.map(ms));
    if k.dim <= 0.0 {
        return;
    }
    let ink = |colour: Rgb, share: f32| PANEL.mix(colour, share);
    // The card rises 24 into place.
    let rise = ((1.0 - k.card) * 24.0).round() as i32;
    let ([x, y, right, bottom], button) = intro_place(a, showing);
    let (w, h, y) = (right - x, bottom - y, y + rise);
    let button = [button[0], button[1] + rise, button[2], button[3] + rise];
    c.fill([0, 0, pw, ph], 0, BLACK, (k.dim * 180.0) as u8);
    let card = [x, y, x + w, y + h];
    let opaque = |v: f32| (k.card * v) as u8;
    c.shadow(card, 18, 44, 14, BLACK, opaque(160.0));
    c.fill(card, 18, PANEL, opaque(252.0));
    // The foot: whiskey, with its bright surface, filling the card's lower corners.
    let surface = y + h - INTRO_FOOT;
    c.fill([x, surface, x + w, y + h], 18, Paint::Down(LIQUID_TOP, LIQUID_FOOT), opaque(255.0));
    // Its top corners square, in the same blend.
    let corner = LIQUID_TOP.mix(LIQUID_FOOT, 18.0 / (INTRO_FOOT - 1) as f32);
    c.fill([x, surface, x + w, surface + 18], 0, Paint::Down(LIQUID_TOP, corner), opaque(255.0));
    c.fade([x, surface - 12, x + w, surface], AMBER, 0, opaque(40.0), true);
    c.fill([x, surface - 1, x + w, surface + 1], 0, AMBER_HOT, opaque(230.0));
    c.outline(card, 18, 1.0, CREAM, opaque(22.0));
    // The heading settles 10 down into place.
    let lift = ((1.0 - k.heading) * 10.0).round() as i32;
    let left = DT_LEFT | DT_END_ELLIPSIS;
    let chip_w = c.text_width(&kicker, 12, 600) + 22;
    let chip = [x + w - 32 - chip_w, y + 36 + lift, x + w - 32, y + 60 + lift];
    c.outline(chip, 12, 1.0, ink(AMBER, k.heading * 0.8), 255);
    c.text(&kicker, chip, 12, 600, ink(AMBER, k.heading), DT_CENTER);
    c.display(title, [x + 34, y + 26 + lift, chip[0] - 12, y + 70 + lift], 32, ink(CREAM, k.heading), left);
    c.text(subtitle, [x + 34, y + 74 + lift, x + w - 32, y + 96 + lift], 14, 400, ink(SOFT, k.heading), left);
    for (i, (item, &share)) in items.iter().zip(&k.items).enumerate() {
        if share <= 0.0 {
            continue;
        }
        let top = y + 124 + i as i32 * INTRO_ROW;
        // Each line slides 16 in from the left as it comes.
        let dx = ((1.0 - share) * 16.0).round() as i32;
        c.fill([x + 35 + dx, top + 8, x + 43 + dx, top + 16], 2, ink(AMBER, share), 255);
        c.text(item.title, [x + 56 + dx, top, x + w - 32, top + 24], 15, 600, ink(CREAM, share), left);
        c.text(item.line, [x + 56 + dx, top + 23, x + w - 32, top + 43], 13, 400, ink(SOFT, share), left);
    }
    // The button that closes it, last, once the lines are in: dark in the whiskey, as PLAY is.
    if k.button > 0.0 {
        let hot = lit(a, Hit::CloseIntro);
        let shown = (k.button * 255.0) as u8;
        c.shadow(button, 14, 20, 6, Rgb(24, 10, 0), (k.button * 120.0) as u8);
        c.fill(button, 14, Paint::Down(INK_HIGH.mix(RAISED, hot), INK), shown);
        c.outline(button, 14, 1.0, CREAM, alpha(0, 30, k.button * (0.5 + 0.5 * hot)));
        c.display(tr("Continue", "Continuar"), button, 18, LIQUID_MID.mix(CREAM, k.button), DT_CENTER);
        let hint = [x + 34, button[1], button[0] - 16, button[3]];
        c.text(tr("or press Enter", "ou aperte Enter"), hint, 12, 400, LIQUID_MID.mix(CREAM.mix(LIQUID_TOP, 0.25), k.button), DT_LEFT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Surface;

    /// From the least size to a 4K screen's, everything of the home page is under the bar and in
    /// the window, the name's column runs into nothing of the state's, and PLAY, its options and
    /// its line stand in the whiskey.
    #[test]
    fn the_home_page_fits_from_the_least_size_up() {
        let inside = |r: [i32; 4], w: i32, h: i32| r[0] >= 0 && r[1] >= BAR_H && r[2] <= w && r[3] <= h && r[0] < r[2] && r[1] < r[3];
        let apart = |a: [i32; 4], b: [i32; 4]| a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
        for (w, h) in [LEAST_SIZE, FIRST_SIZE, (1280, 1024), (1920, 1080), (3840, 2160)] {
            let g = home(w, h);
            let state = [g.state[0], g.state[1], g.state[2], g.rows[4][3]];
            for r in [g.wordmark, g.tagline, g.played, state, g.play, g.note].into_iter().chain(g.quick) {
                assert!(inside(r, w, h), "{r:?} in {w}x{h}");
            }
            for r in [g.wordmark, g.tagline, g.played] {
                assert!(apart(r, state), "{r:?} clear of the state at {w}x{h}");
                assert!(r[3] <= g.liquid, "{r:?} above the whiskey at {w}x{h}");
            }
            assert!(state[3] <= g.liquid, "the state above the whiskey at {w}x{h}");
            for r in [g.play, g.note].into_iter().chain(g.quick) {
                assert!(r[1] > g.liquid, "{r:?} in the whiskey at {w}x{h}");
            }
            assert!(g.play[2] - g.play[0] >= 240, "PLAY is wide enough at {w}x{h}");
            assert!(g.quick.iter().all(|q| q[2] - q[0] >= 135), "the quick options have room at {w}x{h}");
            assert!(g.quick.iter().all(|q| q[2] - q[0] >= 120 && q[0] >= g.play[2]), "the quick options have room at {w}x{h}");
            let col = column(w, h);
            assert!(inside(col.view, w, h) && col.view[3] - col.view[1] >= 5 * ROW_H, "the rows show a few at {w}x{h}");
            assert!(col.view[2] - col.view[0] >= 560 && col.index[2] < col.view[0], "the rows beside the index at {w}x{h}");
            assert!(index_place(&col, 5)[3] <= h - 24, "the index holds six sections at {w}x{h}");
        }
    }

    /// In both languages, with counts on two tabs and a newer version offered, every page's tab
    /// is on the bar of the narrowest window, clear of the offer (said shorter if it must be) and
    /// of the window's buttons.
    #[test]
    fn the_bar_holds_every_page_in_both_languages() {
        let mut surface = Surface::new(1, 1).unwrap();
        let c = surface.canvas(1.0);
        // The names as each language has them, measured without changing the one shown (other
        // tests run beside this one).
        let english = ["Home", "Graphics", "Game", "Controller", "Mods", "Saves", "System", "Help"];
        let portuguese = ["Início", "Gráficos", "Jogo", "Controle", "Mods", "Saves", "Sistema", "Ajuda"];
        for (language, names, words) in [("English", english, "Update to"), ("Portuguese", portuguese, "Atualizar para")] {
            let tabs = tabs_named(&c, &[0, 0, 0, 0, 3, 0, 12, 0], &names);
            assert_eq!(tabs.len(), PAGES.len());
            let last = tabs.last().unwrap().1;
            let (_, _, offer) = version_line(&c, LEAST_SIZE.0, last[2], Some("v10.10.10"), words);
            assert!(last[2] + 12 <= offer[0], "{language:?}: {last:?} clear of {offer:?}");
            assert!(offer[2] <= LEAST_SIZE.0 - 3 * BUTTON_W, "{language:?}");
            assert!(tabs.windows(2).all(|t| t[0].1[2] < t[1].1[0]), "{language:?}: the tabs one after the other");
        }
        for (i, page) in PAGES.iter().enumerate() {
            assert_eq!(page.index(), i);
        }
    }

    #[test]
    fn the_games_own_settings_cycle_from_the_layers_choice() {
        for id in [Id::Upscaler, Id::UpscalerMode, Id::Sharpening, Id::Reflex] {
            let (section, key, values) = title_values(id).unwrap();
            assert_eq!((section, values[0]), ("picture", "default"), "{key}");
            assert!(values.len() > 2);
        }
        // Frame generation's default is off, its first value; every value one the layer takes.
        let (section, key, values) = title_values(Id::FrameGeneration).unwrap();
        assert_eq!((section, key, values[0]), ("picture", "frame_generation", "off"));
        let layer = crate::game_settings::SETTINGS.iter().find(|s| s.key == key).unwrap();
        assert!(values.iter().all(|v| layer.choices.iter().any(|c| c.text == *v)));
        assert_eq!(&values[..FRAME_GENERATION_ELSEWHERE], ["off", "2x"]);
        // From the layer's default either way, and a 3x the menu chose goes on to 4x.
        assert_eq!(next_title_value(values, "default", false), "2x");
        assert_eq!(next_title_value(values, "3x", false), "4x");
        assert!(frame_generation_on("3x") && !frame_generation_on("default") && !frame_generation_on("off"));
        assert!(title_values(Id::Preset).is_none());
    }

    /// The section "In the game (F10)" holds every option of the menu's Picture page the launcher
    /// has no row of its own for, from the layer's table, and none of its Untested page; each row
    /// goes through the game's own value and every choice, both ways, and comes back.
    #[test]
    fn the_menus_picture_page_is_in_the_launcher() {
        let keys: Vec<&str> = menu_rows()
            .map(|id| match id {
                Id::Title(i) => SETTINGS[i].key,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            keys,
            ["frame_generator", "texture_detail", "scaling_mode", "taa", "motion_blur", "motion_blur_limit", "motion_blur_scale", "gamma", "sync_interval"]
        );
        // With the launcher's own rows, the whole Picture page but the output size (given at the
        // start) is in the launcher.
        let picture = SETTINGS.iter().filter(|s| s.page == MenuPage::Picture && !s.at_launch()).count();
        assert_eq!(keys.len() + OWN_ROWS.len(), picture);
        for id in menu_rows() {
            let (section, key, values) = title_values(id).unwrap();
            let s = SETTINGS.iter().find(|s| s.key == key).unwrap();
            assert_eq!((section, values[0]), ("picture", "default"), "{key}");
            assert_eq!(values.len(), s.choices.len() + 1, "{key}");
            assert!(portuguese(key).is_some_and(|w| !w.label.is_empty() && !first_part(w.about).is_empty()), "{key}");
            let mut now = "default";
            for _ in 0..values.len() {
                now = next_title_value(values, now, false);
                assert!(!menu_word(s, now).is_empty(), "{key}: {now}");
            }
            assert_eq!(now, "default", "{key} comes back");
            for _ in 0..values.len() {
                now = next_title_value(values, now, true);
            }
            assert_eq!(now, "default", "{key} comes back the other way");
        }
        assert_eq!(first_part("The title's motion blur."), "The title's motion blur");
        assert_eq!(first_part("Display refreshes a frame; it sets"), "Display refreshes a frame");
    }

    /// A sharpening the menu in the game (F10) wrote between the launcher's steps goes on to the
    /// next step either way, not back to the layer's choice; a listed one as before.
    #[test]
    fn a_value_from_the_games_menu_goes_on_from_where_it_is() {
        let (_, _, values) = title_values(Id::Sharpening).unwrap();
        assert_eq!(next_title_value(values, "0.3", false), "0.4");
        assert_eq!(next_title_value(values, "0.3", true), "0.2");
        assert_eq!(next_title_value(values, "0.1", true), "off");
        assert_eq!(next_title_value(values, "0.9", false), "1");
        assert_eq!(next_title_value(values, "0.40", false), "0.6", "the same number written otherwise");
        assert_eq!(next_title_value(values, "1", false), "default", "around from the last");
        assert_eq!(next_title_value(values, "default", false), "off");
        assert_eq!(next_title_value(values, "default", true), "1");
        assert_eq!(next_title_value(values, "OFF", false), "0.2");
    }

    /// The size shown beside each upscaler mode is the one the layer renders at: its scale from
    /// the layer's own table, on the game's grid of 16.
    #[test]
    fn each_upscaler_mode_shows_the_size_the_layer_renders() {
        assert_eq!(mode_scale("default"), mode_scale("performance"), "the layer's own is performance");
        assert_eq!(render_size((2560, 1440), mode_scale("quality").unwrap()), (1712, 960));
        assert_eq!(render_size((1920, 1080), mode_scale("performance").unwrap()), (960, 544));
        assert_eq!(render_size((3840, 2160), mode_scale("ultra performance").unwrap()), (1280, 720));
        assert_eq!(render_size((3840, 2160), mode_scale("balanced").unwrap()), (2224, 1248));
        assert_eq!(mode_scale("nonsense"), None);
        // Native: the output's own size, which DLSS takes as DLAA (a ratio of 1).
        assert_eq!(render_size((3840, 2160), mode_scale("native").unwrap()), (3840, 2160));
        assert_eq!(render_size((2560, 1080), mode_scale("native").unwrap()), (2560, 1072), "the grid, never past the output");
        // Every mode the row goes through is one of the layer's.
        let (_, _, modes) = title_values(Id::UpscalerMode).unwrap();
        assert!(modes.iter().all(|m| mode_scale(m).is_some()), "{modes:?}");
        assert_eq!(mode_sizes("quality", (2560, 1440)).as_deref(), Some("1440p \u{2192} 960p"));
    }

    /// The game's own output size is the console's, whichever the console; one chosen is taken
    /// as it is, independent of the console.
    #[test]
    fn the_output_is_the_consoles_unless_one_is_chosen() {
        let s = crate::options::Options { series_s: true, ..Default::default() };
        assert_eq!(output_of(&s), (1920, 1080));
        assert_eq!(output_of(&crate::options::Options::default()), (3840, 2160));
        let s4k = crate::options::Options { resolution: Some("3840x2160".to_owned()), ..s };
        assert_eq!(output_of(&s4k), (3840, 2160));
        let x1440 = crate::options::Options { resolution: Some("2560x1440".to_owned()), ..Default::default() };
        assert_eq!(output_of(&x1440), (2560, 1440));
    }

    /// The rows that write the game's settings file, F10's while the game runs: a preset writes
    /// its frame rate, textures and render size there too.
    #[test]
    fn a_preset_writes_the_games_settings_as_its_rows_do() {
        for id in [Id::Preset, Id::FrameRate, Id::UpscalerMode, Id::Upscaler, Id::RayTracing] {
            assert!(writes_title_settings(id), "{id:?}");
        }
        assert!(!writes_title_settings(Id::Console));
    }

    /// The eased movements start still and arrive, and nothing is left moving once they have.
    #[test]
    fn a_movement_eases_out_and_ends() {
        let k = |t: f32| 1.0 - (1.0 - t).powi(4);
        assert_eq!((k(0.0), k(1.0)), (0.0, 1.0));
        assert!(k(0.5) > 0.9, "most of the way at half the time");
        assert_eq!((lerp(10, 20, 0.0), lerp(10, 20, 1.0), lerp(10, 20, 0.5)), (10, 20, 15));
        assert_eq!((alpha(0, 200, 0.5), alpha(0, 200, 2.0)), (100, 200));
    }
}
