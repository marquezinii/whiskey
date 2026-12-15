//! Mods the launcher installs and keeps up to date: each from its author's own releases on
//! GitHub, the newest one, put where it belongs and noted in `launcher\mods.json` (which version,
//! and every file it brought, so an update or a removal takes exactly those).

use crate::github::Release;
use crate::json::Json;
use crate::lang::tr;
use crate::ui::Control;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A mod the launcher knows how to install.
pub struct Entry {
    /// Its name in the launcher's records.
    pub id: &'static str,
    pub name: &'static str,
    /// Its repository on GitHub (`owner/name`).
    pub repository: &'static str,
    /// What it is, in English and in Portuguese.
    pub what: (&'static str, &'static str),
    /// The mods (their `id`) it needs installed first.
    pub needs: &'static [&'static str],
}

pub const CATALOG: [Entry; 8] = [
    Entry {
        id: "kerosene",
        name: "Kerosene",
        repository: "ACDevkit/Kerosene",
        what: ("The script loader the other mods run on", "O carregador de scripts que os outros mods usam"),
        needs: &[],
    },
    Entry {
        id: "menyoo",
        name: "Menyoo DX12",
        repository: "joeplenty/menyoo-dx12",
        what: ("A trainer menu: spawn, teleport, weather, time", "Um menu trainer: veículos, teleporte, clima, hora"),
        needs: &["kerosene"],
    },
    Entry {
        id: "americasm",
        name: "AmericasM",
        repository: "Vonsek/AmericasM",
        what: ("A multiplayer framework for the game", "Um framework multiplayer para o jogo"),
        needs: &[],
    },
    Entry {
        id: "leonida-patrol",
        name: "Leonida Patrol",
        repository: "Zockernext/leonida-patrol",
        what: ("Play as the police: callouts and patrols", "Jogue como policial: ocorrências e patrulhas"),
        needs: &["kerosene"],
    },
    Entry {
        id: "leonida-undead",
        name: "Leonida Undead",
        repository: "ssyst3mfr/leonida-undead",
        what: ("A zombie survival mode", "Um modo de sobrevivência com zumbis"),
        needs: &["kerosene"],
    },
    Entry {
        id: "bbc-mods",
        name: "BBC Mods",
        repository: "fxceless/bbc-mods",
        what: ("A collection of gameplay scripts", "Uma coleção de scripts de jogabilidade"),
        needs: &["kerosene"],
    },
    Entry {
        id: "spotify-radio",
        name: "Spotify Radio",
        repository: "Yannam-Builds/spotify-radio-kerosene",
        what: ("Your Spotify as a radio station in the game", "Seu Spotify como uma rádio dentro do jogo"),
        needs: &["kerosene"],
    },
    Entry {
        id: "sumonoir-achievements",
        name: "SumoNoir Achievements",
        repository: "Sumo1433/SumoNoir-Achievements",
        what: ("Achievements for the story, with pop-ups", "Conquistas para a história, com avisos na tela"),
        needs: &["kerosene"],
    },
];

/// A mod as installed: its version, and each file it brought (from the install's folder).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    pub tag: String,
    pub files: Vec<String>,
}

/// What the launcher knows of the mods.
#[derive(Default)]
pub struct Mods {
    pub installed: BTreeMap<String, Installed>,
    /// The newest release of each, where GitHub was asked.
    pub latest: BTreeMap<String, Release>,
    /// The mod being installed, updated or removed, and how far it is.
    pub busy: Option<(&'static str, String)>,
}

/// A mod as the page shows it.
pub struct View<'a> {
    installed: Option<&'a Installed>,
    latest: Option<&'a Release>,
    missing: Vec<&'static str>,
}

impl View<'_> {
    pub fn update_ready(&self) -> bool {
        matches!((self.installed, self.latest), (Some(i), Some(l)) if crate::github::newer(&l.tag, &i.tag))
    }

    /// The line under the mod's name: what it is, and its version.
    pub fn line(&self, entry: &Entry) -> String {
        let what = tr(entry.what.0, entry.what.1);
        match (self.installed, self.latest) {
            (Some(i), Some(l)) if self.update_ready() => format!("{} {} \u{2192} {}", tr("New version:", "Nova versão:"), i.tag, l.tag),
            (Some(i), _) => format!("{what} \u{b7} {}", i.tag),
            (None, _) if !self.missing.is_empty() => format!("{what} \u{b7} {} {}", tr("needs", "precisa de"), self.missing.join(", ")),
            (None, Some(l)) => format!("{what} \u{b7} {}", l.tag),
            (None, None) => what.to_owned(),
        }
    }

    pub fn control(&self) -> Control {
        match self.installed {
            Some(_) if self.update_ready() => Control::Buttons(tr("Remove", "Remover").to_owned(), tr("Update", "Atualizar").to_owned()),
            Some(_) => Control::Buttons(tr("Remove", "Remover").to_owned(), tr("Reinstall", "Reinstalar").to_owned()),
            None => Control::Button(tr("Install", "Instalar").to_owned()),
        }
    }
}

impl Mods {
    pub fn state(&self, entry: &Entry) -> View<'_> {
        View {
            installed: self.installed.get(entry.id),
            latest: self.latest.get(entry.id),
            missing: entry
                .needs
                .iter()
                .filter(|id| !self.installed.contains_key(**id))
                .filter_map(|id| CATALOG.iter().find(|e| e.id == *id).map(|e| e.name))
                .collect(),
        }
    }

    /// How many installed mods have a newer release.
    pub fn updates(&self) -> usize {
        CATALOG.iter().filter(|e| self.state(e).update_ready()).count()
    }

    fn file(here: &Path) -> PathBuf {
        here.join("launcher").join("mods.json")
    }

    /// The mods noted as installed in the install at `here`.
    pub fn read(here: &Path) -> Mods {
        let mut mods = Mods::default();
        let json = std::fs::read_to_string(Mods::file(here)).ok().and_then(|t| Json::parse(&t)).unwrap_or(Json::Null);
        for (id, entry) in json.get("installed").map().into_iter().flatten() {
            let Some(tag) = entry.get("tag").text() else { continue };
            let files = entry.get("files").list().iter().filter_map(|f| f.text().map(str::to_owned)).collect();
            mods.installed.insert(id.clone(), Installed { tag: tag.to_owned(), files });
        }
        mods
    }

    /// Notes the installed mods in the install at `here`.
    pub fn write(&self, here: &Path) -> Result<(), String> {
        let file = Mods::file(here);
        let installed = self
            .installed
            .iter()
            .map(|(id, i)| {
                let files = Json::List(i.files.iter().map(|f| Json::Text(f.clone())).collect());
                (id.clone(), Json::object([("tag", Json::Text(i.tag.clone())), ("files", files)]))
            })
            .collect();
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
        }
        let text = Json::object([("installed", Json::Map(installed))]).write();
        std::fs::write(&file, text).map_err(|e| format!("{} could not be written: {e}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_names_real_repositories_and_known_needs() {
        for entry in &CATALOG {
            assert!(crate::github::named(entry.repository), "{}", entry.repository);
            for need in entry.needs {
                assert!(CATALOG.iter().any(|e| e.id == *need), "{} needs {need}", entry.id);
            }
        }
    }

    #[test]
    fn installed_mods_are_noted_and_read_back() {
        let here = std::env::temp_dir().join(format!("launcher-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&here);
        let mut mods = Mods::read(&here);
        assert!(mods.installed.is_empty());
        mods.installed.insert("kerosene".to_owned(), Installed { tag: "v1.2".to_owned(), files: vec!["mods\\kerosene\\k.dll".to_owned()] });
        mods.write(&here).unwrap();
        let read = Mods::read(&here);
        assert_eq!(read.installed, mods.installed);
        assert_eq!(read.updates(), 0);
        let _ = std::fs::remove_dir_all(&here);
    }
}
