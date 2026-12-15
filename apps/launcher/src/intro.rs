//! The short animation over the home page: at a first start, what the app does (a welcome); after
//! an update, what is new in this version. A dimmed page, a card that rises into place, its lines
//! coming in one after the other and its button last, all in by [`settled_by`]. The card then stays
//! for as long as the reader wants: its button (or Enter, Space, Escape) closes it, and it goes out
//! over [`OUT`]. `main.rs` draws it from [`look`].
//!
//! Which version's news were shown last is kept in `data\launcher-version.txt` ([`seen`],
//! [`mark`]); an install that shows another (or none, being older than the file) shows the news
//! once.

use std::path::Path;
use std::time::Duration;

/// The version whose news [`content`] tells: this one.
pub const RELEASE: &str = crate::update::VERSION;

/// How long the card takes to go once closed.
pub const OUT: Duration = Duration::from_millis(400);

/// What is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A first start with nothing to update from: what the app does.
    Welcome,
    /// An update: what is new.
    News,
}

/// A line of the card: a title and what it means.
pub struct Item {
    pub title: &'static str,
    pub line: &'static str,
}

/// Each line in English and in Portuguese.
type Lines = [((&'static str, &'static str), (&'static str, &'static str)); 6];

const WELCOME: Lines = [
    (("Finds your game", "and PLAY starts it, full screen"), ("Acha o seu jogo", "e o JOGAR abre, em tela cheia")),
    (("Settings made for your PC", "picked from your graphics card and memory"), ("Ajustes feitos para o seu PC", "escolhidos pela sua placa de vídeo e memória")),
    (("Shaders prepared once", "the first start takes a while, the next ones are quick"), ("Shaders preparados uma vez", "a primeira abertura demora, as próximas são rápidas")),
    (("Your pad, as it is", "Xbox, DualSense with its triggers, or mouse and keyboard"), ("Seu controle, do jeito dele", "Xbox, DualSense com os gatilhos, ou mouse e teclado")),
    (("Brings your saves", "from another launcher or an earlier install"), ("Traz os seus saves", "de outro launcher ou de uma instalação anterior")),
    (("Stays up to date", "the launcher, the libraries and your mods"), ("Fica atualizado", "o launcher, as bibliotecas e os seus mods")),
];

const NEWS: Lines = [
    (("A launcher of its own", "every option on a page, in English and Portuguese"), ("Um launcher próprio", "cada opção numa página, em português e inglês")),
    (("PlayStation pads, natively", "symbols, adaptive triggers and haptics"), ("Controles PlayStation nativos", "símbolos, gatilhos adaptáveis e resposta háptica")),
    (("Sharper picture", "anisotropic filtering, texture sharpness, VSync"), ("Imagem mais nítida", "filtro anisotrópico, nitidez das texturas, VSync")),
    (("Updates itself", "and any earlier version can be put back"), ("Atualiza sozinho", "e dá para voltar a qualquer versão anterior")),
    (("Mods, installed for you", "each from its author's own releases"), ("Mods instalados para você", "cada um direto dos lançamentos do autor")),
    (("Help at hand", "a support bundle, reports and the community"), ("Ajuda por perto", "pacote de suporte, relatos e a comunidade")),
];

/// The card's small line on top, its title and the line under it, and its lines.
pub fn content(kind: Kind) -> (&'static str, &'static str, &'static str, Vec<Item>) {
    use crate::lang::{Lang, now, tr};
    let items = |lines: &Lines| {
        lines
            .iter()
            .map(|(en, pt)| {
                let (title, line) = if now() == Lang::Portuguese { *pt } else { *en };
                Item { title, line }
            })
            .collect()
    };
    match kind {
        Kind::Welcome => (
            tr("WELCOME", "BEM-VINDO"),
            tr("Welcome to Whiskey", "Bem-vindo ao Whiskey"),
            tr("What this launcher does for you", "O que este launcher faz por você"),
            items(&WELCOME),
        ),
        Kind::News => (
            tr("UPDATED", "ATUALIZADO"),
            tr("What's new in Whiskey", "O que há de novo no Whiskey"),
            tr("This version, at a glance", "Esta versão, num relance"),
            items(&NEWS),
        ),
    }
}

/// Where the animation is, `ms` after it began: each part's share of its way in (0 to 1, eased).
pub struct Look {
    /// The page's dimming, the card's (its rise follows it), and the card's heading.
    pub dim: f32,
    pub card: f32,
    pub heading: f32,
    /// Each line's.
    pub items: Vec<f32>,
    /// The button that closes the card, after the lines.
    pub button: f32,
}

/// When a part comes in (ms) and how long it takes.
const CARD_IN: (f32, f32) = (0.0, 350.0);
const HEADING_IN: (f32, f32) = (180.0, 320.0);
const FIRST_ITEM: f32 = 420.0;
const ITEM_STEP: f32 = 260.0;
const ITEM_IN: f32 = 320.0;

/// When the `i`th line comes in; the button comes as the line after the last.
fn line_in(i: usize) -> (f32, f32) {
    (FIRST_ITEM + i as f32 * ITEM_STEP, ITEM_IN)
}

/// When a card of `items` lines is all in, its button too: nothing moves after it until it is
/// closed.
pub fn settled_by(items: usize) -> Duration {
    let (at, length) = line_in(items);
    Duration::from_millis((at + length).ceil() as u64)
}

/// `closing`: how long (ms) since the card was closed, if it was.
pub fn look(ms: f32, items: usize, closing: Option<f32>) -> Look {
    // Everything goes out together over [`OUT`] once closed.
    let out = closing.map_or(1.0, |c| 1.0 - eased_in((c / OUT.as_millis() as f32).clamp(0.0, 1.0)));
    let come = |(at, length): (f32, f32)| eased_out(((ms - at) / length).clamp(0.0, 1.0)) * out;
    Look {
        dim: come(CARD_IN),
        card: come(CARD_IN),
        heading: come(HEADING_IN),
        items: (0..items).map(|i| come(line_in(i))).collect(),
        button: come(line_in(items)),
    }
}

/// A cubic ease that slows into its end, and one that starts slowly.
fn eased_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn eased_in(t: f32) -> f32 {
    t * t * t
}

/// The file under `data` that says which version's news were shown last.
fn file(data: &Path) -> std::path::PathBuf {
    data.join("launcher-version.txt")
}

/// The version whose news were shown last in the install whose data folder is `data`.
pub fn seen(data: &Path) -> Option<String> {
    std::fs::read_to_string(file(data)).ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Notes that this version's news (or its welcome) were shown.
pub fn mark(data: &Path) {
    let _ = std::fs::create_dir_all(data);
    let _ = std::fs::write(file(data), format!("{RELEASE}\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_in_early_and_stays_until_closed() {
        for kind in [Kind::Welcome, Kind::News] {
            let n = content(kind).3.len();
            let start = look(0.0, n, None);
            assert_eq!((start.dim, start.card, start.heading, start.button), (0.0, 0.0, 0.0, 0.0));
            assert!(start.items.iter().all(|&k| k == 0.0));
            // Every line and the button in by 2.5 s, and still there long after.
            assert!(settled_by(n) <= Duration::from_millis(2500), "{kind:?}: {:?}", settled_by(n));
            let settled = settled_by(n).as_millis() as f32;
            for ms in [settled, 10.0 * 60_000.0] {
                let read = look(ms, n, None);
                assert!(read.card == 1.0 && read.heading == 1.0 && read.button == 1.0, "{kind:?} at {ms}");
                assert!(read.items.iter().all(|&k| k == 1.0), "{kind:?} at {ms}: {:?}", read.items);
            }
            // Closed: all there as the close begins, all gone [`OUT`] later.
            let closing = look(60_000.0, n, Some(0.0));
            assert!(closing.card == 1.0 && closing.items.iter().all(|&k| k == 1.0));
            let gone = look(60_000.0, n, Some(OUT.as_millis() as f32));
            assert!(gone.dim == 0.0 && gone.card == 0.0 && gone.button == 0.0);
            assert!(gone.items.iter().all(|&k| k == 0.0));
        }
    }

    #[test]
    fn the_version_seen_is_kept() {
        let data = std::env::temp_dir().join(format!("launcher-intro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        assert_eq!(seen(&data), None, "an install older than the file");
        mark(&data);
        assert_eq!(seen(&data).as_deref(), Some(RELEASE));
        let _ = std::fs::remove_dir_all(&data);
    }
}
