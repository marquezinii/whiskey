//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). While it is open, and
//! until everything is let go after it closes, the title is given no pad
//! or keyboard input. Drawn by `whiskey_gpu::overlay`.
//!
//! In English or Portuguese (Brazil), as its own Language option says, by
//! default the launcher's (`whiskey_game::settings::Target::Language`):
//! the options' names and what they do from the layer's table, every word
//! of its own here, and the status lines the layer's parts give
//! (`whiskey_gpu` dlss, dlssfg, reflex, sharpen, cardmem: written in both
//! there, the reasons they carry put into Portuguese by `whiskey_gpu`'s
//! `menu_words`). A reason with a driver's code, a file's name or a
//! runtime's own words in it keeps them as they came.
//!
//! The Picture page ends with a row of the menu's own, not an option: Quit
//! game, which ends the title as closing its window does
//! (`crate::modules::lifecycle::end_title`), once a second press confirms
//! it.

use std::time::{Duration, Instant};

use whiskey_game::settings::{Page, When, portuguese};
use whiskey_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use super::{Pick, QUEUED, State, file, save, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 2;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; 2],
    top: [usize; 2],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default).
    edit: Option<usize>,
    /// What was held at the last poll.
    held: u32,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    /// A line for the next panel (a refused change).
    note: Option<String>,
    /// Quit game was pressed once: the next press on it ends the title.
    quit_armed: bool,
}

const PAGES: [Page; 2] = [Page::Picture, Page::Untested];

/// The Quit game row's place in a page's list, past every option.
const QUIT: usize = usize::MAX;

/// The Quit game row's words, English and Portuguese: its name, its value
/// once pressed, what it does, how it is confirmed, and the line once pressed.
const QUIT_LABEL: (&str, &str) = ("Quit game", "Sair do jogo");
const QUIT_AGAIN: (&str, &str) = ("A/Enter again", "A/Enter de novo");
const QUIT_ABOUT: (&str, &str) = (
    "Ends the game as closing its window does: suspended as on the console, the shaders made kept. What the game has not saved is lost.",
    "Fecha o jogo como fechar a janela: suspenso como no console, os shaders feitos guardados. O que o jogo não salvou se perde.",
);
const QUIT_EFFECT: (&str, &str) = ("A or Enter twice: the first press asks, the second quits.", "A ou Enter duas vezes: o primeiro pede, o segundo sai.");
const QUIT_ARMED: (&str, &str) =
    ("Press A or Enter again to quit; any other key keeps playing.", "Aperte A ou Enter de novo para sair; outra tecla continua o jogo.");

/// The rows of page `page`: its options, by index into the state's (not one
/// given at the launch alone), and on the Picture page [`QUIT`] last.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..s.opts.len())
        .filter(|&i| s.opts[i].def.page == PAGES[page] && !s.opts[i].def.at_launch())
        .collect();
    if PAGES[page] == Page::Picture {
        rows.push(QUIT);
    }
    rows
}

/// What an action in the menu asks of the title.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Nothing,
    /// Quit game confirmed: the title is ended.
    Quit,
}

/// Where `pick` stands in an option's picks: the default first.
fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// `en` or `pt`, as the menu's language is.
fn t<'a>(en: &'a str, pt: &'a str) -> &'a str {
    if super::portuguese() { pt } else { en }
}

/// The menu's share of a poll of the input: `held`, the actions held now,
/// and whether anything at all is pressed. True if the title is to get no
/// input from this poll.
pub fn input(held: u32, anything: bool) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };
    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close(s);
        } else {
            s.menu.open = true;
            s.menu.swallow = false;
            show(s);
        }
        return true;
    }
    if !s.menu.open {
        if s.menu.swallow && anything {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        if act_on(s, act) == Asked::Quit {
            close(s);
            // The settings' lock is let go first: what the title does as it
            // suspends may come back to the settings.
            drop(guard);
            println!("settings       menu: Quit game, confirmed: the title is ended as a closed window ends it");
            crate::modules::lifecycle::end_title("Quit game in the menu over the game", Box::new(|| {}));
            return true;
        }
        if s.menu.open {
            show(s);
        }
    }
    true
}

fn close(s: &mut State) {
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.quit_armed = false;
    s.menu.swallow = true;
    overlay::hide();
}

fn act_on(s: &mut State, act: u32) -> Asked {
    let page = s.menu.page;
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return Asked::Nothing };
    s.menu.note = None;
    // Any action but a press on Quit game itself takes its first press back.
    let armed = std::mem::take(&mut s.menu.quit_armed);
    if o == QUIT && act & CONFIRM != 0 && s.menu.edit.is_none() {
        if armed {
            return Asked::Quit;
        }
        s.menu.quit_armed = true;
        s.menu.note = Some(t(QUIT_ARMED.0, QUIT_ARMED.1).to_owned());
        return Asked::Nothing;
    }
    if let Some(e) = s.menu.edit {
        let n = s.opts[o].def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            change(s, o, pick(e));
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return Asked::Nothing;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (page + PAGES.len() - 1) % PAGES.len();
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (page + 1) % PAGES.len();
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(if super::portuguese() {
                    format!("Definida por {var} pelo ambiente: não muda aqui.")
                } else {
                    format!("Fixed by {var} in the environment: not changed here.")
                })
            }
            None => s.menu.edit = Some(index(s.opts[o].wanted)),
        }
    } else if act & BACK != 0 {
        close(s);
        return Asked::Nothing;
    }
    // The cursor's row stays in view.
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
    Asked::Nothing
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    opt.wanted = to;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = match save(&s.path, &s.file.text()) {
        Ok(()) => format!("written to {}", s.path.display()),
        Err(e) => format!("not written to {} ({e})", s.path.display()),
    };
    let opt = &mut s.opts[o];
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

/// Words of `text` in lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span {
        column,
        text: text.into(),
        tone,
    }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => (t("now", "agora"), Tone::Now),
        When::Reset => (t("now, resets", "agora, refaz"), Tone::Now),
        When::Start(_) => (t("next start", "próximo início"), Tone::Later),
    }
}

/// Why a change waits for the next start, in Portuguese: the reasons the
/// table and the layer give (`Opt::when`).
fn why_portuguese(why: &str) -> &str {
    match why {
        "no hook of the condition of the settings manager's update" => {
            "sem o gancho da condição de atualização do gerenciador de ajustes"
        }
        "neither DLSS nor FSR is there, or no hook of the title's frame reset" => {
            "nem DLSS nem FSR estão presentes, ou sem o gancho do reset de quadro do jogo"
        }
        "the title makes its window and back buffers at this size once, at start" => {
            "o jogo cria a janela e os back buffers nesse tamanho uma vez, ao abrir"
        }
        other => other,
    }
}

/// When a change takes effect, in the menu's language (the file's
/// comments say it in English, `file::when`).
fn when_line(when: When) -> String {
    if !super::portuguese() {
        return file::when(when);
    }
    match when {
        When::Now => "Vale na hora.".into(),
        When::Reset => "Vale na hora: o jogo refaz os recursos do renderizador.".into(),
        When::Start(why) => format!("Vale no próximo início ({}).", why_portuguese(why)),
    }
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &State) {
    let page = s.menu.page;
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    let pt = super::portuguese();
    let mut title = vec![span(overlay::BRAND_COLUMNS + 1, t("Settings", "Ajustes"), Tone::Dim)];
    let mut column = 46;
    for (i, name) in [t("Picture", "Imagem"), t("Untested", "Não testadas")].iter().enumerate() {
        let tone = if i == page { Tone::Value } else { Tone::Dim };
        let text = if i == page {
            name.to_uppercase()
        } else {
            (*name).to_owned()
        };
        let width = text.chars().count() as u16 + 2;
        title.push(span(column, text, tone));
        column += width;
    }
    rows.push(row(Band::Brand, title));
    let about_page = match PAGES[page] {
        Page::Picture => t("Read in the title's code.", "Lidas no código do jogo."),
        Page::Untested => t(
            "Read by the title; their effect on this host is not known.",
            "Lidas pelo jogo; o efeito delas neste PC não é conhecido.",
        ),
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = top + slot == at;
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        if o == QUIT {
            let mut spans = vec![span(LABEL_AT, t(QUIT_LABEL.0, QUIT_LABEL.1), label_tone)];
            if selected && s.menu.quit_armed {
                spans.push(span(VALUE_AT, t(QUIT_AGAIN.0, QUIT_AGAIN.1), Tone::Value));
            }
            rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
            continue;
        }
        let opt = &s.opts[o];
        let label = match portuguese(opt.def.key) {
            Some(w) if pt => w.label,
            _ => opt.def.label,
        };
        let mut spans = vec![span(LABEL_AT, label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, t("environment", "pelo ambiente"), Tone::Fixed));
            }
            (None, Some(e)) => {
                spans.push(span(
                    VALUE_AT,
                    format!("< {} >", opt.shown(pick(e), pt)),
                    Tone::Value,
                ));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
            (None, None) => {
                spans.push(span(VALUE_AT, opt.shown(opt.wanted, pt), Tone::Value));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    let quit = list.get(at) == Some(&QUIT);
    let selected = list.get(at).filter(|&&o| o != QUIT).map(|&o| &s.opts[o]);
    let about_of = |o: &super::Opt| match portuguese(o.def.key) {
        Some(w) if pt => w.about,
        _ => o.def.about,
    };
    let mut about = match selected {
        Some(o) => wrap(about_of(o), (COLUMNS - 2) as usize),
        None if quit => wrap(t(QUIT_ABOUT.0, QUIT_ABOUT.1), (COLUMNS - 2) as usize),
        None => Vec::new(),
    };
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (
                if pt {
                    format!("Definida por {var}={text} pelo ambiente; o valor do arquivo não é usado.")
                } else {
                    format!("Fixed by {var}={text} in the environment; the file's value is not used.")
                },
                Tone::Fixed,
                String::new(),
            ),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    format!("{} {}.", t("This run:", "Nesta sessão:"), o.shown(o.running, pt))
                } else {
                    super::ours_status(o.def.target, pt)
                };
                (when_line(when), tone, running)
            }
        },
        None if quit => (t(QUIT_EFFECT.0, QUIT_EFFECT.1).to_owned(), Tone::Later, String::new()),
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    if s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                t(
                    "No hooks for this build: the title's settings are not changed.",
                    "Sem ganchos para este build: os ajustes do jogo não mudam.",
                ),
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    let hints = if s.menu.edit.is_some() {
        t("Left/Right choose   A/Enter set   B/Esc cancel", "Esq./Dir. escolhe   A/Enter aplica   B/Esc cancela")
    } else {
        t(
            "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide",
            "Cima/Baixo move   Esq./Dir. página   A/Enter muda   B/Esc fecha   F10 some",
        )
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use whiskey_game::settings::{SETTINGS, choice_shown};

    /// Every word of the menu's own is in both languages, and each fits where it is drawn: the
    /// hints across the panel, when a change takes effect in its column, a value (with the
    /// arrows of its choosing) before that column.
    #[test]
    fn the_menus_words_fit_in_both_languages() {
        let pairs = [
            ("Left/Right choose   A/Enter set   B/Esc cancel", "Esq./Dir. escolhe   A/Enter aplica   B/Esc cancela"),
            (
                "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide",
                "Cima/Baixo move   Esq./Dir. página   A/Enter muda   B/Esc fecha   F10 some",
            ),
        ];
        for (en, pt) in pairs {
            for text in [en, pt] {
                assert!(!text.is_empty() && text.chars().count() <= (COLUMNS - 2) as usize, "{text}");
            }
        }
        for text in ["now", "agora", "now, resets", "agora, refaz", "next start", "próximo início", "environment", "pelo ambiente"] {
            assert!(text.chars().count() < (COLUMNS - WHEN_AT) as usize, "{text}");
        }
        let room = (WHEN_AT - VALUE_AT) as usize - 1 - 4;
        for s in SETTINGS {
            for c in s.choices {
                for shown in [choice_shown(c.text, false), choice_shown(c.text, true)] {
                    assert!(!shown.is_empty() && shown.chars().count() <= room, "{}: {shown}", s.key);
                }
            }
            if let Some(ours) = s.target.layer_default_portuguese() {
                assert!(format!("padrão ({ours})").chars().count() <= room, "{}", s.key);
            }
        }
        // The pages' names on the title row, the selected one in capitals.
        let names = ["NÃO TESTADAS", "Imagem"];
        assert!(46 + names.iter().map(|n| n.chars().count() as u16 + 2).sum::<u16>() <= COLUMNS);
        // Quit game: its name in the names' column, its value in the values', what it does in
        // the rows under the list, and the line once pressed on one.
        for text in [QUIT_LABEL.0, QUIT_LABEL.1] {
            assert!(text.chars().count() < (VALUE_AT - LABEL_AT) as usize, "{text}");
        }
        for text in [QUIT_AGAIN.0, QUIT_AGAIN.1] {
            assert!(text.chars().count() <= room, "{text}");
        }
        for text in [QUIT_ABOUT.0, QUIT_ABOUT.1] {
            assert!(wrap(text, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS, "{text}");
        }
        for text in [QUIT_EFFECT.0, QUIT_EFFECT.1] {
            assert!(wrap(text, (COLUMNS - 2) as usize).len() <= EFFECT_ROWS, "{text}");
        }
        for text in [QUIT_ARMED.0, QUIT_ARMED.1] {
            assert!(text.chars().count() <= (COLUMNS - 2) as usize, "{text}");
        }
    }

    /// A menu over the settings as a file of defaults gives them, as `load` makes it.
    fn state() -> State {
        State {
            path: std::path::PathBuf::from("settings.ini"),
            file: file::File::parse(""),
            opts: SETTINGS
                .iter()
                .map(|def| super::super::Opt { def, wanted: None, running: None, queued: None, title: None, env: None })
                .collect(),
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        }
    }

    /// Quit game is the Picture page's last row, and only a second press on it in a row quits:
    /// any other action in between takes the first back.
    #[test]
    fn quit_game_asks_for_a_second_press() {
        let mut s = state();
        let list = on_page(&s, 0);
        assert_eq!(list.last(), Some(&QUIT));
        assert!(!on_page(&s, 1).contains(&QUIT), "on the Picture page only");
        // Up from the first row goes round to the last, Quit game.
        assert_eq!(act_on(&mut s, UP), Asked::Nothing);
        assert_eq!(s.menu.cursor[0], list.len() - 1);
        assert_eq!(act_on(&mut s, CONFIRM), Asked::Nothing, "the first press asks");
        assert!(s.menu.quit_armed && s.menu.note.is_some());
        assert_eq!(act_on(&mut s, DOWN), Asked::Nothing);
        assert_eq!(act_on(&mut s, UP), Asked::Nothing);
        assert!(!s.menu.quit_armed, "moving away and back takes the first press back");
        assert_eq!(act_on(&mut s, CONFIRM), Asked::Nothing);
        assert_eq!(act_on(&mut s, CONFIRM), Asked::Quit, "the second press in a row quits");
        let mut s = state();
        act_on(&mut s, UP);
        act_on(&mut s, CONFIRM);
        assert_eq!(act_on(&mut s, BACK), Asked::Nothing);
        assert!(!s.menu.open && !s.menu.quit_armed, "B closes the menu and keeps playing");
    }

    /// Why a change waits is said in Portuguese for every reason the layer gives.
    #[test]
    fn every_reason_to_wait_is_in_portuguese() {
        for why in [
            "no hook of the condition of the settings manager's update",
            "neither DLSS nor FSR is there, or no hook of the title's frame reset",
        ]
        .into_iter()
        .chain(SETTINGS.iter().filter_map(|s| match s.when {
            When::Start(why) => Some(why),
            _ => None,
        })) {
            assert_ne!(why_portuguese(why), why);
        }
    }

    /// A long Portuguese description is wrapped by letters, not bytes.
    #[test]
    fn a_line_is_wrapped_by_its_letters() {
        assert_eq!(wrap("ação ação ação", 9), ["ação ação", "ação"]);
    }
}
