//! The launcher's pages: where everything is, what a click there does, and how it is drawn.
//!
//! The window is one picture ([`crate::canvas`]): a bar along the top with the brand's mark and
//! the window's own buttons, a rail of pages down the left, and the page. The home page is the
//! background picture with the name, PLAY and this PC's state over it; every other page is a
//! panel of rows, each one option with what it does and a control at its right, that scrolls
//! where the window is short. Every place is worked out from the window's size at 96 dots an
//! inch ([`App::size`]), so the window can be any size from [`LEAST_SIZE`] up.

use crate::brand::*;
use crate::canvas::{Canvas, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_PATH_ELLIPSIS, DT_RIGHT, DT_WORDBREAK, Paint, Rgb};
use crate::lang::tr;
use crate::options::{ADDONS, AfterLaunch, Language, MipBias, PadSymbols, Priority, Touchpad};
use crate::system::{Driver, Preset};
use crate::{App, GameState, intro, mods, play, update};

/// The window's client area at its first showing, and the least it can be made.
pub const FIRST_SIZE: (i32, i32) = (1180, 730);
pub const LEAST_SIZE: (i32, i32) = (960, 620);
/// The bar along the top, and the rail of pages.
pub const BAR_H: i32 = 46;
pub const RAIL_W: i32 = 208;
/// A window button's width.
const BUTTON_W: i32 = 46;

/// Windows' symbols used (Segoe MDL2 Assets).
mod symbol {
    pub const HOME: char = '\u{E80F}';
    pub const PICTURE: char = '\u{E7F4}';
    pub const BOLT: char = '\u{E945}';
    pub const PAD: char = '\u{E7FC}';
    pub const PUZZLE: char = '\u{EA86}';
    pub const SAVE: char = '\u{E74E}';
    pub const GEAR: char = '\u{E713}';
    pub const HELP: char = '\u{E897}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const LEFT: char = '\u{E76B}';
    pub const RIGHT: char = '\u{E76C}';
    pub const PLAY: char = '\u{E768}';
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
            Page::Game => tr("How the game starts, and where it is.", "Como o jogo abre, e onde ele está."),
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

    fn symbol(self) -> char {
        match self {
            Page::Home => symbol::HOME,
            Page::Graphics => symbol::PICTURE,
            Page::Game => symbol::BOLT,
            Page::Controller => symbol::PAD,
            Page::Mods => symbol::PUZZLE,
            Page::Saves => symbol::SAVE,
            Page::System => symbol::GEAR,
            Page::Help => symbol::HELP,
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
    PadSymbols,
    AdaptiveTriggers,
    TriggerStrength,
    Haptics,
    Touchpad,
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
        "quality" => tr("Quality", "Qualidade").to_owned(),
        "balanced" => tr("Balanced", "Equilibrado").to_owned(),
        "performance" => tr("Performance", "Desempenho").to_owned(),
        "ultra performance" => tr("Ultra performance", "Ultra desempenho").to_owned(),
        "boost" => tr("On + boost", "Ligado + boost").to_owned(),
        other => other.to_owned(),
    }
}

/// The values a setting of the game's own goes through in the launcher, the layer's choice
/// first: its section, key and values as `settings.ini` writes them.
pub fn title_values(id: Id) -> Option<(&'static str, &'static str, &'static [&'static str])> {
    Some(match id {
        Id::Upscaler => ("picture", "upscaler", &["default", "dlss", "fsr", "off"]),
        Id::UpscalerMode => ("picture", "upscaler_mode", &["default", "quality", "balanced", "performance", "ultra performance"]),
        Id::Sharpening => ("picture", "upscaler_sharpening", &["default", "off", "0.2", "0.4", "0.6", "0.8", "1"]),
        Id::Reflex => ("picture", "reflex", &["default", "off", "on", "boost"]),
        _ => return None,
    })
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
                Preset::of(o).map_or_else(|| tr("Custom", "Personalizado").to_owned(), |p| p.name().to_owned()),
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
                tr("Smaller costs the card less; the wide ones are for ultrawide screens", "Menor pesa menos na placa; as largas são para telas ultrawide"),
                o.resolution.clone().unwrap_or_else(|| tr("Game's own", "A do jogo").to_owned()),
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
                tr("30 is the game's own; steady beats high", "30 é o do próprio jogo; estável vale mais que alto"),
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
                tr("Quality is sharper, performance is faster", "Qualidade é mais nítido, desempenho é mais rápido"),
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
                tr("Best above 30 fps; F10 turns it on or off in the game", "Melhor acima de 30 fps; o F10 liga e desliga no jogo"),
                if o.frame_generation { tr("On at start", "Ligada ao abrir") } else { tr("Off", "Desligada") },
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
            all.push(switch(
                Id::RayTracing,
                tr("Ray tracing", "Ray tracing"),
                tr("Off where the card stops answering in the game", "Desligue se a placa parar de responder no jogo"),
                o.ray_tracing,
            ));
            all.push(cycle(
                Id::TextureBudget,
                tr("Texture budget", "Orçamento de texturas"),
                tr("Automatic keeps an 8 GB card under its memory", "Automático mantém uma placa de 8 GB dentro da memória"),
                match (o.stream_budget, play::stream_budget(o, vram, o.frame_generation)) {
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
            all.push(cycle(
                Id::ShaderWait,
                tr("Shaders at the start", "Shaders ao abrir"),
                tr("All: no pause in play. Needed: a shorter first start", "Todos: sem pausas no jogo. Necessários: primeira abertura mais curta"),
                if o.shader_wait_needed { tr("Needed only", "Só os necessários") } else { tr("All", "Todos") },
            ));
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
            all.push(button(Id::Logs, "Logs", tr("The last run's is play.log", "O da última sessão é o play.log"), tr("Open", "Abrir")));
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
    all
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
    /// A quick option under PLAY.
    Chip(usize),
    /// A line of the home page's card.
    Status(usize),
    /// The line under the rail that says a new version is there.
    Update,
    Row(Id, Part),
    /// The animation's button ([`intro`]): closes it.
    CloseIntro,
}

fn inside(at: [i32; 4], x: i32, y: i32) -> bool {
    x >= at[0] && x < at[2] && y >= at[1] && y < at[3]
}

/// The window's own buttons, right to left: close, maximize, minimize.
fn window_buttons(w: i32) -> [(Hit, [i32; 4]); 3] {
    let at = |i: i32| [w - BUTTON_W * (i + 1), 0, w - BUTTON_W * i, BAR_H - 10];
    [(Hit::Close, at(0)), (Hit::Maximize, at(1)), (Hit::Minimize, at(2))]
}

/// Whether `(x, y)` is on the bar where the window is dragged by: not on its buttons.
pub fn on_caption(a: &App, x: i32, y: i32) -> bool {
    y < BAR_H && x < a.size.0 - 3 * BUTTON_W
}

fn rail_item(i: usize) -> [i32; 4] {
    let y = BAR_H + 18 + i as i32 * 44;
    [12, y, RAIL_W - 12, y + 40]
}

/// Where things are on the home page.
struct Home {
    wordmark: [i32; 4],
    tagline: [i32; 4],
    play: [i32; 4],
    chips: [i32; 4],
    note: [i32; 4],
    card: [i32; 4],
    rows: [[i32; 4]; 5],
    played: [i32; 4],
}

fn home(w: i32, h: i32) -> Home {
    let x = RAIL_W + 44;
    let bottom = h - 30;
    let card_w = 420.min((w - RAIL_W) / 2 - 40);
    let card = [w - 30 - card_w, bottom - 196, w - 30, bottom];
    let rows = std::array::from_fn(|i| {
        let y = card[1] + 13 + i as i32 * 34;
        [card[0] + 18, y, card[2] - 18, y + 34]
    });
    let right = card[0] - 24;
    let note = [x, bottom - 22, right, bottom];
    let chips = [x, note[1] - 44, right, note[1] - 14];
    // The name and PLAY grow with the window, so a large screen is not a small corner of type.
    let big = (h - FIRST_SIZE.1).max(0) as f32 / (2160 - FIRST_SIZE.1) as f32;
    let grow = |v: i32, by: f32| (v as f32 * (1.0 + by * big.min(1.0))).round() as i32;
    let play = [x, chips[1] - 18 - grow(64, 0.5), x + grow(286, 0.6).min(right - x), chips[1] - 18];
    let tagline = [x, play[1] - 48, right, play[1] - 24];
    let wordmark = [x - 2, tagline[1] - 10 - grow(60, 1.2), right, tagline[1] - 10];
    Home { wordmark, tagline, play, chips, note, card, rows, played: [RAIL_W + 44, BAR_H + 14, w - 30, BAR_H + 40] }
}

/// The quick options under PLAY: each one's text.
fn chips(a: &App) -> Vec<String> {
    let o = &a.options;
    vec![
        o.resolution.clone().unwrap_or_else(|| tr("Game's size", "Resolução do jogo").to_owned()),
        format!("{} fps", o.frame_rate),
        if o.fullscreen { tr("Full screen", "Tela cheia") } else { tr("Window", "Janela") }.to_owned(),
        Preset::of(o).map_or_else(|| tr("Custom", "Personalizado").to_owned(), |p| p.name().to_owned()),
    ]
}

/// What a chip changes: the row it stands for.
pub const CHIP_ROWS: [Id; 4] = [Id::Resolution, Id::FrameRate, Id::Display, Id::Preset];

/// Each chip's place, as wide as its text, as many as fit.
fn chip_places(c: &Canvas, a: &App) -> Vec<(usize, String, [i32; 4])> {
    let g = home(a.size.0, a.size.1);
    let mut x = g.chips[0];
    let mut all = Vec::new();
    for (i, text) in chips(a).into_iter().enumerate() {
        let w = c.text_width(&text, 12, 600) + 26;
        if x + w > g.chips[2] {
            break;
        }
        all.push((i, text, [x, g.chips[1], x + w, g.chips[3]]));
        x += w + 8;
    }
    all
}

/// The column of a page of rows (its title, and under it the rows), and the part of it the rows
/// scroll in. The column keeps to a width the eye can follow from a row's name to its control.
fn panel(w: i32, h: i32) -> ([i32; 4], [i32; 4]) {
    let left = RAIL_W + 44;
    let p = [left, BAR_H + 6, (w - 44).min(left + 920), h - 12];
    (p, [p[0], p[1] + 104, p[2], p[3]])
}

const HEADING_H: i32 = 58;
const ROW_H: i32 = 62;
/// A control's width, and height.
const CONTROL_W: i32 = 236;
const CONTROL_H: i32 = 34;

/// An item of a page of rows where it is drawn (already scrolled), and its control's parts.
struct Laid {
    item: Item,
    at: [i32; 4],
}

/// The rows of the page shown, each where it is, and how tall they are in all.
fn laid(c: &Canvas, a: &App) -> (Vec<Laid>, i32) {
    let (_, view) = panel(a.size.0, a.size.1);
    let mut y = 0;
    let mut all = Vec::new();
    for item in items(a, a.page) {
        let height = match &item {
            // The first heading sits at the top, the others well below the group before them.
            Item::Heading(_) if y == 0 => HEADING_H - 18,
            Item::Heading(_) => HEADING_H,
            Item::Row(_) => ROW_H,
            Item::Text(text) => c.text_height(text, view[2] - view[0] - 8, 13, 400) + 26,
        };
        all.push((item, y, height));
        y += height;
    }
    let scroll = a.scroll[a.page.index()].clamp(0, (y - (view[3] - view[1])).max(0));
    let laid = all
        .into_iter()
        .map(|(item, top, height)| Laid { item, at: [view[0], view[1] + top - scroll, view[2], view[1] + top + height - scroll] })
        .collect();
    (laid, y)
}

/// How far the page shown can scroll: its rows' height past the view's.
pub fn scroll_room(c: &Canvas, a: &App) -> i32 {
    if a.page == Page::Home {
        return 0;
    }
    let (_, view) = panel(a.size.0, a.size.1);
    (laid(c, a).1 - (view[3] - view[1])).max(0)
}

/// A row's control: its whole place, and each part a click can be on.
fn control_places(c: &Canvas, row: &Row, at: [i32; 4]) -> Vec<(Part, [i32; 4])> {
    let right = at[2] - 18;
    let mid = (at[1] + at[3]) / 2;
    let (top, bottom) = (mid - CONTROL_H / 2, mid + CONTROL_H / 2);
    let button = |label: &str, right: i32| {
        let w = (c.text_width(label, 13, 600) + 34).max(96);
        [right - w, top, right, bottom]
    };
    match &row.control {
        Control::Cycle(_) => {
            let left = right - CONTROL_W;
            vec![(Part::Back, [left, top, left + CONTROL_W / 2, bottom]), (Part::Next, [left + CONTROL_W / 2, top, right, bottom])]
        }
        Control::Switch(_) => vec![(Part::Next, [right - 150, top, right, bottom])],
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
    for (i, page) in PAGES.iter().enumerate() {
        t.push((Hit::Nav(*page), rail_item(i)));
    }
    if a.updates.newer().is_some() {
        t.push((Hit::Update, [10, h - 86, RAIL_W - 10, h - 46]));
    }
    if a.page == Page::Home {
        let g = home(w, h);
        t.push((Hit::Play, g.play));
        for (i, _, at) in chip_places(c, a) {
            t.push((Hit::Chip(i), at));
        }
        for (i, r) in g.rows.iter().enumerate() {
            if home_row_acts(a, i) {
                t.push((Hit::Status(i), *r));
            }
        }
    } else {
        let (_, view) = panel(w, h);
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

/// Whether a click on line `i` of the home page's card does something now.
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

// --- Drawing --------------------------------------------------------------------------------

/// The background at one size, drawn once and copied at each paint: the user's picture (or the
/// brand's dark field with its amber light) under the shades that keep text legible.
pub struct Backdrop {
    pub key: (u64, i32, i32),
    pub pixels: Vec<u32>,
}

/// Draws the background into `c` (the whole canvas) for a window of `size` units.
pub fn draw_backdrop(c: &mut Canvas, size: (i32, i32), picture: Option<&crate::picture::Picture>) {
    let (w, h) = size;
    match picture {
        Some(p) => {
            c.stretch(&p.bgra, p.width, p.height, crate::picture::cover(p.width, p.height, c.w as u32, c.h as u32));
            // A picture is shaded more: any may be bright where the text stands.
            c.fade([0, 0, w, h], BLACK, 70, 70, true);
            c.fade([RAIL_W, h * 2 / 5, w, h], BLACK, 0, 215, true);
            c.fade([RAIL_W, BAR_H, RAIL_W + (w - RAIL_W) * 3 / 5, h], BLACK, 130, 0, false);
        }
        None => {
            c.fill([0, 0, w, h], 0, Paint::Down(INK_HIGH, INK), 255);
            c.light(RAIL_W + 150, h + 40, (w / 2).max(520), COPPER, 58);
            c.light(w + 60, -80, w / 2, AMBER, 20);
            // The glass, large, held up to a warm light: the amber glows where the whiskey would
            // stand in it, and the glass itself is a faint line of cream around that light.
            let tall = (h * 3 / 4).min(600);
            let wide = Canvas::mark_width(&MARK, tall);
            let (gx, gy) = (w - wide + wide / 7, BAR_H + (h - BAR_H - tall) / 3);
            c.light(gx + wide * 9 / 20, gy + tall * 5 / 8, wide * 7 / 10, AMBER, 40);
            c.light(gx + wide * 9 / 20, gy + tall * 5 / 8, wide * 3 / 8, AMBER_HOT, 14);
            c.mark(&MARK, gx, gy, tall, CREAM, 15);
            c.grain(2);
        }
    }
    // The bar and the rail are darker, whatever is behind them.
    c.fade([0, 0, w, BAR_H + 30], BLACK, 150, 0, true);
    c.fill([0, 0, RAIL_W, h], 0, BLACK, if picture.is_some() { 150 } else { 70 });
    c.fill([RAIL_W, BAR_H, RAIL_W + 1, h], 0, CREAM, 12);
}

/// How much a thing under the pointer is lit: 0 to 1, rising over a moment from when the
/// pointer came.
fn lit(a: &App, hit: Hit) -> f32 {
    if a.hover != Some(hit) {
        return 0.0;
    }
    let t = (a.hover_since.elapsed().as_secs_f32() / HOVER.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// How long a thing takes to light up under the pointer.
pub const HOVER: std::time::Duration = std::time::Duration::from_millis(130);

fn alpha(from: u8, to: u8, k: f32) -> u8 {
    (f32::from(from) + (f32::from(to) - f32::from(from)) * k).round() as u8
}

/// Draws the page into `c`, over the background already there.
pub fn paint(c: &mut Canvas, a: &App) {
    let (w, h) = a.size;
    // The bar: the mark, the name, and the window's buttons.
    let wide = c.mark(&MARK, 18, 12, 22, CREAM, 255);
    c.mark(&WORDMARK, 18 + wide + 9, 14, 18, CREAM, 255);
    for (hit, at) in window_buttons(w) {
        let k = lit(a, hit);
        let (colour, symbol) = match hit {
            Hit::Close => (BAD, symbol::CLOSE),
            Hit::Maximize => (CREAM, if a.maximized { symbol::RESTORE } else { symbol::MAXIMIZE }),
            _ => (CREAM, symbol::MINIMIZE),
        };
        if k > 0.0 {
            c.fill(at, 0, colour, alpha(0, if hit == Hit::Close { 230 } else { 34 }, k));
        }
        c.icon(symbol, at, 10, if hit == Hit::Close && k > 0.5 { WHITE } else { SOFT });
    }
    // The rail.
    for (i, page) in PAGES.iter().enumerate() {
        let at = rail_item(i);
        let (here, k) = (a.page == *page, lit(a, Hit::Nav(*page)));
        if here {
            c.fill(at, 10, Paint::Down(RAISED.mix(AMBER, 0.10), RAISED), 255);
            c.outline(at, 10, 1.0, AMBER, 46);
        } else if k > 0.0 {
            c.fill(at, 10, CREAM, alpha(0, 14, k));
        }
        let colour = if here { CREAM } else { SOFT.mix(CREAM, k) };
        c.icon(page.symbol(), [at[0] + 12, at[1], at[0] + 40, at[3]], 15, if here { AMBER } else { colour });
        c.text(page.name(), [at[0] + 48, at[1], at[2] - 8, at[3]], 14, if here { 600 } else { 400 }, colour, DT_LEFT);
        let badge = match page {
            Page::Mods => a.mods.updates(),
            Page::System => usize::from(a.updates.newer().is_some()) + a.checks.as_ref().map_or(0, |p| p.iter().filter(|p| p.blocking).count()),
            _ => 0,
        };
        if badge > 0 {
            c.fill([at[2] - 30, at[1] + 11, at[2] - 10, at[3] - 11], 9, AMBER, 255);
            c.text(&badge.to_string(), [at[2] - 30, at[1] + 11, at[2] - 10, at[3] - 11], 11, 700, ON_AMBER, DT_CENTER);
        }
    }
    if let Some(release) = a.updates.newer() {
        let at = [10, h - 86, RAIL_W - 10, h - 46];
        let k = lit(a, Hit::Update);
        c.fill(at, 9, AMBER, alpha(30, 56, k));
        c.outline(at, 9, 1.0, AMBER, 120);
        c.icon(symbol::UP, [at[0] + 8, at[1], at[0] + 36, at[3]], 13, AMBER);
        let text = format!("{} {}", tr("Update to", "Atualizar para"), release.tag);
        c.text(&text, [at[0] + 38, at[1], at[2] - 8, at[3]], 12, 600, CREAM, DT_LEFT | DT_END_ELLIPSIS);
    }
    c.text(&format!("Whiskey {}", update::VERSION), [24, h - 38, RAIL_W - 12, h - 16], 12, 400, DIM, DT_LEFT);

    if a.page == Page::Home {
        paint_home(c, a);
    } else {
        paint_rows(c, a);
    }
    if let Some(showing) = &a.intro {
        paint_intro(c, a, showing);
    }
}

fn paint_home(c: &mut Canvas, a: &App) {
    let (w, h) = a.size;
    let g = home(w, h);
    c.mark(&WORDMARK, g.wordmark[0], g.wordmark[1], g.wordmark[3] - g.wordmark[1], CREAM, 255);
    c.text(
        tr("Play it your way, on the PC you have.", "Jogue do seu jeito, no PC que você tem."),
        g.tagline,
        17,
        400,
        SOFT,
        DT_LEFT | DT_END_ELLIPSIS,
    );
    if let Some(played) = a.stats.played() {
        let text = format!("{} {played}", tr("Played", "Jogado"));
        c.text(&text, g.played, 12, 400, DIM, DT_RIGHT);
    }
    let (label, ready) = if a.running {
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
    };
    if ready {
        let k = lit(a, Hit::Play);
        c.shadow(g.play, 16, 34, 6, AMBER, alpha(46, 96, k));
        c.fill(g.play, 16, Paint::Down(AMBER_HOT.mix(WHITE, 0.10 * k), AMBER.mix(COPPER, 0.45 - 0.2 * k)), 255);
        c.outline(g.play, 16, 1.0, WHITE, 60);
        let mid = (g.play[0] + g.play[2]) / 2;
        let size = (g.play[3] - g.play[1]) * 25 / 64;
        let text_w = c.text_width(label, size, 800);
        c.icon(symbol::PLAY, [mid - text_w / 2 - size - 9, g.play[1], mid - text_w / 2 - 4, g.play[3]], size * 2 / 3, ON_AMBER);
        c.text(label, [mid - text_w / 2 + 4, g.play[1], g.play[2], g.play[3]], size, 800, ON_AMBER, DT_LEFT);
    } else {
        c.fill(g.play, 16, RAISED, 215);
        c.outline(g.play, 16, 1.0, CREAM, 26);
        c.text(label, g.play, 18, 700, SOFT, DT_CENTER);
    }
    for (i, text, at) in chip_places(c, a) {
        let k = lit(a, Hit::Chip(i));
        c.fill(at, 15, BLACK, 120);
        c.fill(at, 15, CREAM, alpha(14, 40, k));
        c.outline(at, 15, 1.0, CREAM, alpha(26, 70, k));
        c.text(&text, at, 12, 600, SOFT.mix(CREAM, k), DT_CENTER);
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
    c.text(note, g.note, 13, 400, SOFT, DT_LEFT | DT_END_ELLIPSIS);

    // This PC's state, on a card.
    c.shadow(g.card, 14, 36, 10, BLACK, 140);
    c.fill(g.card, 14, Paint::Down(RAISED, PANEL), 238);
    let pc = a.pc.as_ref();
    let rows: [(&str, String, Rgb, bool); 5] = [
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
                    format!("{card} \u{b7} {:.0} GB \u{b7} {:.0} GB RAM", p.vram_mb as f64 / 1024.0, p.ram_mb as f64 / 1024.0)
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
    ];
    for (i, (label, text, dot, alert)) in rows.iter().enumerate() {
        let r = g.rows[i];
        let k = lit(a, Hit::Status(i));
        if k > 0.0 {
            c.fill([r[0] - 8, r[1] + 2, r[2] + 8, r[3] - 2], 8, CREAM, alpha(0, 18, k));
        }
        let mid = (r[1] + r[3]) / 2;
        c.fill([r[0], mid - 4, r[0] + 8, mid + 4], 4, *dot, 255);
        c.text(label, [r[0] + 18, r[1], r[0] + 104, r[3]], 12, 700, DIM, DT_LEFT);
        let format = if i == 0 { DT_LEFT | DT_PATH_ELLIPSIS } else { DT_LEFT | DT_END_ELLIPSIS };
        let colour = if *alert { CREAM.mix(AMBER, 0.5 + 0.5 * k) } else { CREAM };
        c.text(text, [r[0] + 108, r[1], r[2], r[3]], 13, 400, colour, format);
    }
}

fn paint_rows(c: &mut Canvas, a: &App) {
    let (w, h) = a.size;
    let (p, view) = panel(w, h);
    c.text(a.page.name(), [p[0], p[1] + 20, p[2], p[1] + 58], 30, 700, CREAM, DT_LEFT);
    c.text(a.page.about(), [p[0], p[1] + 58, p[2], p[1] + 80], 14, 400, SOFT, DT_LEFT | DT_END_ELLIPSIS);

    let (laid, tall) = laid(c, a);
    let scroll = a.scroll[a.page.index()];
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
        let group = [p[0], top, p[2], bottom];
        c.fill(group, 12, PANEL, 236);
        c.outline(group, 12, 1.0, CREAM, 17);
        for l in &laid[first + 1..i] {
            c.fill([p[0] + 20, l.at[1], p[2] - 20, l.at[1] + 1], 0, CREAM, 13);
        }
    }
    for l in &laid {
        if l.at[3] <= view[1] || l.at[1] >= view[3] {
            continue;
        }
        let at = l.at;
        match &l.item {
            Item::Heading(text) => {
                c.text(text, [at[0] + 2, at[3] - 32, at[2], at[3] - 8], 16, 600, CREAM, DT_LEFT);
            }
            Item::Text(text) => {
                c.text(text, [at[0] + 2, at[1] + 12, at[2] - 4, at[3]], 13, 400, SOFT, DT_LEFT | DT_WORDBREAK);
            }
            Item::Row(row) => paint_row(c, a, row, at),
        }
    }
    c.unclip();
    // Once the rows are scrolled, a shade under the title shows there is more above.
    if scroll > 0 {
        c.fade([p[0] - 8, view[1], p[2] + 8, view[1] + 18], BLACK, 120, 0, true);
    }
    // How far down the rows are, where they do not all fit.
    let room = view[3] - view[1];
    if tall > room {
        let scroll = scroll.clamp(0, tall - room);
        let thumb = (room * room / tall).max(28);
        let top = view[1] + (room - thumb) * scroll / (tall - room);
        c.fill([p[2] + 14, top, p[2] + 18, top + thumb], 2, CREAM, 56);
    }
    // What was just done, at the foot of the page.
    if !a.note.is_empty() {
        let text_w = c.text_width(&a.note, 13, 600).min(p[2] - p[0] - 80);
        let mid = (p[0] + p[2]) / 2;
        let at = [mid - text_w / 2 - 20, p[3] - 54, mid + text_w / 2 + 20, p[3] - 18];
        c.shadow(at, 18, 22, 6, BLACK, 170);
        c.fill(at, 18, RAISED, 252);
        c.text(&a.note, [at[0] + 16, at[1], at[2] - 16, at[3]], 13, 600, CREAM, DT_CENTER | DT_END_ELLIPSIS);
    }
}

fn paint_row(c: &mut Canvas, a: &App, row: &Row, at: [i32; 4]) {
    let places = control_places(c, row, at);
    let over = places.iter().any(|(part, _)| a.hover == Some(Hit::Row(row.id, *part)));
    if over {
        c.fill([at[0] + 5, at[1] + 4, at[2] - 5, at[3] - 4], 9, CREAM, 9);
    }
    let left = places.iter().map(|(_, p)| p[0]).min().unwrap_or(at[2] - 18);
    let text_right = match &row.control {
        Control::Value(v) if !v.is_empty() => at[2] - 18 - c.text_width(v, 13, 600) - 16,
        _ => left - 18,
    };
    let (name, hint) = if row.enabled { (CREAM, DIM) } else { (DIM, FAINT) };
    if row.alert {
        let mid = (at[1] + at[3]) / 2;
        c.fill([at[0] + 8, mid - 3, at[0] + 14, mid + 3], 3, AMBER, 255);
    }
    if row.hint.is_empty() {
        c.text(&row.name, [at[0] + 20, at[1], text_right, at[3]], 14, 600, name, DT_LEFT | DT_END_ELLIPSIS);
    } else {
        c.text(&row.name, [at[0] + 20, at[1] + 10, text_right, at[1] + 32], 14, 600, name, DT_LEFT | DT_END_ELLIPSIS);
        let format = if matches!(row.id, Id::GameFolder | Id::OpenFolder) { DT_PATH_ELLIPSIS } else { DT_END_ELLIPSIS };
        c.text(&row.hint, [at[0] + 20, at[1] + 32, text_right, at[1] + 52], 12, 400, hint, DT_LEFT | format);
    }
    let k = |part: Part| lit(a, Hit::Row(row.id, part));
    let place = |part: Part| places.iter().find(|(p, _)| *p == part).map(|(_, at)| *at);
    let draw_button = |c: &mut Canvas, label: &str, at: [i32; 4], k: f32, main: bool| {
        if main {
            c.fill(at, 10, AMBER, alpha(if row.alert { 200 } else { 22 }, if row.alert { 255 } else { 60 }, k));
            c.outline(at, 10, 1.0, AMBER, if row.enabled { 170 } else { 50 });
            let colour = if !row.enabled {
                FAINT
            } else if row.alert {
                ON_AMBER
            } else {
                AMBER.mix(AMBER_HOT, k)
            };
            c.text(label, at, 13, 600, colour, DT_CENTER);
        } else {
            c.fill(at, 10, CREAM, alpha(8, 26, k));
            c.outline(at, 10, 1.0, CREAM, 30);
            c.text(label, at, 13, 600, if row.enabled { SOFT } else { FAINT }, DT_CENTER);
        }
    };
    match &row.control {
        Control::Cycle(value) => {
            let (Some(back), Some(next)) = (place(Part::Back), place(Part::Next)) else { return };
            let whole = [back[0], back[1], next[2], next[3]];
            c.fill(whole, 10, BLACK, 90);
            c.fill(whole, 10, CREAM, if over { 20 } else { 10 });
            c.outline(whole, 10, 1.0, CREAM, 24);
            let colour = |k: f32| if row.enabled { DIM.mix(AMBER, k) } else { FAINT };
            c.icon(symbol::LEFT, [back[0] + 4, back[1], back[0] + 30, back[3]], 9, colour(k(Part::Back)));
            c.icon(symbol::RIGHT, [next[2] - 30, next[1], next[2] - 4, next[3]], 9, colour(k(Part::Next)));
            c.text(value, [whole[0] + 30, whole[1], whole[2] - 30, whole[3]], 13, 600, if row.enabled { CREAM } else { DIM }, DT_CENTER | DT_END_ELLIPSIS);
        }
        Control::Switch(on) => {
            let Some(whole) = place(Part::Next) else { return };
            let mid = (whole[1] + whole[3]) / 2;
            let track = [whole[2] - 46, mid - 12, whole[2], mid + 12];
            if *on {
                c.fill(track, 12, Paint::Down(AMBER_HOT, AMBER), if row.enabled { 255 } else { 110 });
                c.fill([track[2] - 21, mid - 9, track[2] - 3, mid + 9], 9, ON_AMBER, 255);
            } else {
                c.fill(track, 12, BLACK, 110);
                c.outline(track, 12, 1.0, CREAM, alpha(50, 110, k(Part::Next)));
                c.fill([track[0] + 3, mid - 9, track[0] + 21, mid + 9], 9, DIM, 255);
            }
            c.text(on_off(*on), [whole[0], whole[1], track[0] - 12, whole[3]], 12, 600, if *on && row.enabled { CREAM } else { DIM }, DT_RIGHT);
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

/// The height of a line of the animation's card.
const INTRO_ROW: i32 = 52;

/// Where the animation's card sits once risen, and its button.
pub fn intro_place(a: &App, showing: &crate::Showing) -> ([i32; 4], [i32; 4]) {
    let (pw, ph) = a.size;
    let lines = intro::content(showing.kind).3.len() as i32;
    let w = 620.min(pw - 96);
    let h = 190 + lines * INTRO_ROW;
    let (x, y) = ((pw - w) / 2, (ph - h) / 2);
    let foot = y + h - 22;
    ([x, y, x + w, y + h], [x + w - 32 - 150, foot - 40, x + w - 32, foot])
}

/// The animation over the page ([`intro`]) where it is now: the page dimmed, the card risen into
/// place, its heading, its lines coming in one after the other, and its button.
fn paint_intro(c: &mut Canvas, a: &App, showing: &crate::Showing) {
    let (pw, ph) = a.size;
    let (_, title, subtitle, items) = intro::content(showing.kind);
    // The version it is about, beside the title, in place of a label above it.
    let kicker = format!("v{}", update::VERSION);
    let ms = |since: std::time::Instant| since.elapsed().as_secs_f32() * 1000.0;
    let k = intro::look(ms(showing.began), items.len(), showing.closing.map(ms));
    if k.dim <= 0.0 {
        return;
    }
    let ink = |colour: Rgb, share: f32| PANEL.mix(colour, share);
    // The card rises 28 into place.
    let rise = ((1.0 - k.card) * 28.0).round() as i32;
    let ([x, y, right, bottom], button) = intro_place(a, showing);
    let (w, h, y) = (right - x, bottom - y, y + rise);
    let button = [button[0], button[1] + rise, button[2], button[3] + rise];
    c.fill([0, 0, pw, ph], 0, BLACK, (k.dim * 175.0) as u8);
    let card = [x, y, x + w, y + h];
    c.shadow(card, 18, 40, 12, BLACK, (k.card * 150.0) as u8);
    c.fill(card, 18, PANEL, (k.card * 250.0) as u8);
    c.outline(card, 18, 1.0, CREAM, (k.card * 26.0) as u8);
    // The heading settles 10 down into place.
    let lift = ((1.0 - k.heading) * 10.0).round() as i32;
    let left = DT_LEFT | DT_END_ELLIPSIS;
    let chip_w = c.text_width(&kicker, 12, 600) + 22;
    let chip = [x + w - 32 - chip_w, y + 34 + lift, x + w - 32, y + 58 + lift];
    c.fill(chip, 12, ink(AMBER, k.heading * 0.16), 255);
    c.text(&kicker, chip, 12, 600, ink(AMBER, k.heading), DT_CENTER);
    c.text(title, [x + 32, y + 28 + lift, chip[0] - 12, y + 66 + lift], 26, 700, ink(CREAM, k.heading), left);
    c.text(subtitle, [x + 32, y + 72 + lift, x + w - 32, y + 94 + lift], 14, 400, ink(SOFT, k.heading), left);
    for (i, (item, &share)) in items.iter().zip(&k.items).enumerate() {
        if share <= 0.0 {
            continue;
        }
        let top = y + 122 + i as i32 * INTRO_ROW;
        // Each line slides 18 in from the left as it comes.
        let dx = ((1.0 - share) * 18.0).round() as i32;
        c.fill([x + 34 + dx, top + 11, x + 42 + dx, top + 19], 4, ink(AMBER, share), 255);
        c.text(item.title, [x + 54 + dx, top, x + w - 32, top + 24], 15, 700, ink(CREAM, share), left);
        c.text(item.line, [x + 54 + dx, top + 23, x + w - 32, top + 43], 13, 400, ink(SOFT, share), left);
    }
    // The button that closes it, last, once the lines are in.
    if k.button > 0.0 {
        let hot = lit(a, Hit::CloseIntro);
        c.fill(button, 11, Paint::Down(AMBER_HOT, AMBER.mix(COPPER, 0.4 - 0.3 * hot)), (k.button * 255.0) as u8);
        c.text(tr("Continue", "Continuar"), button, 15, 700, PANEL.mix(ON_AMBER, k.button).mix(ON_AMBER, 0.6), DT_CENTER);
        let hint = [x + 32, button[1], button[0] - 16, button[3]];
        c.text(tr("or press Enter", "ou aperte Enter"), hint, 12, 400, ink(DIM, k.button), DT_RIGHT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From the least size to a 4K screen's, everything of the home page is in the window and
    /// nothing of its left side runs into its card.
    #[test]
    fn the_home_page_fits_from_the_least_size_up() {
        let inside = |r: [i32; 4], w: i32, h: i32| r[0] >= RAIL_W && r[1] >= BAR_H && r[2] <= w && r[3] <= h && r[0] < r[2] && r[1] < r[3];
        let apart = |a: [i32; 4], b: [i32; 4]| a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
        for (w, h) in [LEAST_SIZE, FIRST_SIZE, (1920, 1080), (3840, 2160)] {
            let g = home(w, h);
            for r in [g.wordmark, g.tagline, g.play, g.chips, g.note, g.card] {
                assert!(inside(r, w, h), "{r:?} in {w}x{h}");
            }
            for r in [g.wordmark, g.tagline, g.play, g.chips, g.note] {
                assert!(apart(r, g.card), "{r:?} clear of the card at {w}x{h}");
            }
            assert!(g.rows.iter().all(|r| r[1] >= g.card[1] && r[3] <= g.card[3]), "the card's lines in the card at {w}x{h}");
            assert!(g.play[2] - g.play[0] >= 200, "PLAY is wide enough at {w}x{h}");
            let (p, view) = panel(w, h);
            assert!(inside(p, w, h) && view[3] - view[1] >= 4 * ROW_H, "the panel shows a few rows at {w}x{h}");
        }
    }

    #[test]
    fn the_rail_holds_every_page_above_the_version() {
        let last = rail_item(PAGES.len() - 1);
        assert!(last[3] <= LEAST_SIZE.1 - 90, "{last:?}");
        assert_eq!(PAGES.len(), 8);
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
        assert!(title_values(Id::Preset).is_none());
    }
}
