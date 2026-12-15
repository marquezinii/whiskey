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
    /// Words the name of the release's file to take holds, and words it does not (all lower case).
    pub asset: &'static [&'static str],
    pub not: &'static [&'static str],
    /// Whether the archive's files are all in one top folder, which is left out.
    pub strip: bool,
    /// Where the archive's files go: the first rule a file's path fits. A file no rule fits is
    /// not installed.
    pub rules: &'static [Rule],
}

/// Files of a mod's archive under `from` (a folder, ended by `/`; or one file's whole path) go
/// under `to` in the install's folder (`mods/...`, or `bin/...` beside the layer).
pub struct Rule {
    pub from: &'static str,
    pub to: &'static str,
}

/// A mod's `mods` folder into the install's.
const MODS: Rule = Rule { from: "mods/", to: "mods/" };

pub const CATALOG: [Entry; 8] = [
    Entry {
        id: "kerosene",
        name: "Kerosene",
        repository: "ACDevkit/Kerosene",
        what: ("A story-mode menu, and the ViceHook loader other mods run on", "Um menu para o modo história, e o ViceHook que outros mods usam"),
        needs: &[],
        // Its build for larp and larp's forks, whose `mods` folder Whiskey's is. Its
        // `xinput1_4.dll` is left out: the layer loads ViceHook from `mods` itself, and a second
        // loader would load it twice.
        asset: &["kerosene-", "-larp"],
        not: &[],
        strip: false,
        rules: &[MODS],
    },
    Entry {
        id: "menyoo",
        name: "Menyoo DX12",
        repository: "joeplenty/menyoo-dx12",
        what: ("A trainer menu: spawn, teleport, weather, time", "Um menu trainer: veículos, teleporte, clima, hora"),
        needs: &[],
        asset: &["menyoo-dx12-"],
        not: &["online"],
        strip: true,
        // Its trainer, as its guide says for a runner's `mods` folder: the proxy under the name
        // `MenyooDX12.dll`, beside its `menyooStuff`. Its configuration ships as examples only,
        // so an update never overwrites the user's.
        rules: &[
            Rule { from: "bins/trainer/dxgi.dll", to: "mods/MenyooDX12.dll" },
            Rule { from: "menyooStuff/", to: "mods/menyooStuff/" },
        ],
    },
    Entry {
        id: "americasm",
        name: "AmericasM",
        repository: "Vonsek/AmericasM",
        what: ("A multiplayer framework with its own server and resources", "Um framework multiplayer com servidor e recursos próprios"),
        needs: &[],
        asset: &["americasm-windows"],
        not: &[],
        strip: false,
        rules: &[],
    },
    Entry {
        id: "leonida-patrol",
        name: "Leonida Patrol",
        repository: "Zockernext/leonida-patrol",
        what: ("Play as the police: callouts and patrols", "Jogue como policial: ocorrências e patrulhas"),
        needs: &[],
        asset: &[],
        not: &[],
        strip: true,
        rules: &[],
    },
    Entry {
        id: "leonida-undead",
        name: "Leonida Undead",
        repository: "ssyst3mfr/leonida-undead",
        what: ("A zombie survival mode, on ViceHook", "Um modo de sobrevivência com zumbis, sobre o ViceHook"),
        needs: &[],
        asset: &["leonidaundead"],
        not: &[],
        strip: true,
        rules: &[MODS],
    },
    Entry {
        id: "bbc-mods",
        name: "BBC Mods",
        repository: "fxceless/bbc-mods",
        what: ("A pack of gameplay mods with its own loader and manager", "Um pacote de mods de jogabilidade com carregador e gerenciador próprios"),
        needs: &[],
        asset: &["bbc-mods-universal"],
        not: &[],
        strip: false,
        rules: &[],
    },
    Entry {
        id: "spotify-radio",
        name: "Spotify Radio",
        repository: "Yannam-Builds/spotify-radio-kerosene",
        what: ("Your Spotify as a radio in the game, inside Kerosene", "Seu Spotify como rádio no jogo, dentro do Kerosene"),
        needs: &["kerosene"],
        asset: &["spotifyradio"],
        not: &[],
        strip: true,
        rules: &[Rule { from: "SpotifyRadio.asi", to: "mods/SpotifyRadio.asi" }],
    },
    Entry {
        id: "sumonoir-achievements",
        name: "SumoNoir Achievements",
        repository: "Sumo1433/SumoNoir-Achievements",
        what: ("Achievements for the story, with a list and notifications", "Conquistas para a história, com lista e avisos"),
        needs: &[],
        asset: &["sumonoir-achievements"],
        not: &[],
        strip: false,
        rules: &[MODS],
    },
];

impl Entry {
    /// Whether the launcher installs the mod itself. One it does not (a mod with an installer
    /// or a layout of its own) is opened on its page, for its author's instructions.
    pub fn installs(&self) -> bool {
        !self.rules.is_empty()
    }

    pub fn page(&self) -> String {
        format!("https://github.com/{}/releases/latest", self.repository)
    }
}

/// A mod as installed: its version, and each file it brought (from the install's folder, with
/// its size and time as put there, so a file the user changed since is known).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    pub tag: String,
    pub files: Vec<Brought>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    pub path: String,
    pub size: u64,
    pub time: u64,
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
    installs: bool,
}

impl View<'_> {
    pub fn is_installed(&self) -> bool {
        self.installed.is_some()
    }

    pub fn update_ready(&self) -> bool {
        matches!((self.installed, self.latest), (Some(i), Some(l)) if crate::github::newer(&l.tag, &i.tag))
    }

    /// The line under the mod's name: what it is, and its version.
    pub fn line(&self, entry: &Entry) -> String {
        let what = tr(entry.what.0, entry.what.1);
        match (self.installed, self.latest) {
            (Some(i), Some(l)) if self.update_ready() => format!("{} {} \u{2192} {}", tr("New version:", "Nova versão:"), i.tag, l.tag),
            (Some(i), _) => format!("{what} \u{b7} {}", i.tag),
            (None, _) if !self.installs => format!("{what} \u{b7} {}", tr("installed by its own installer", "instalado pelo instalador dele")),
            (None, _) if !self.missing.is_empty() => format!("{what} \u{b7} {} {}", tr("also installs", "instala também"), self.missing.join(", ")),
            (None, Some(l)) => format!("{what} \u{b7} {}", l.tag),
            (None, None) => what.to_owned(),
        }
    }

    pub fn control(&self) -> Control {
        match self.installed {
            Some(_) if self.update_ready() => Control::Buttons(tr("Remove", "Remover").to_owned(), tr("Update", "Atualizar").to_owned()),
            Some(_) => Control::Buttons(tr("Remove", "Remover").to_owned(), tr("Reinstall", "Reinstalar").to_owned()),
            None if self.installs => Control::Button(tr("Install", "Instalar").to_owned()),
            None => Control::Button(tr("Open its page", "Abrir a página").to_owned()),
        }
    }
}

impl Mods {
    pub fn state(&self, entry: &Entry) -> View<'_> {
        View {
            installed: self.installed.get(entry.id),
            latest: self.latest.get(entry.id),
            installs: entry.installs(),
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
            let files = entry
                .get("files")
                .list()
                .iter()
                .filter_map(|f| {
                    Some(Brought {
                        path: f.get("path").text()?.to_owned(),
                        size: f.get("size").number().unwrap_or(0.0) as u64,
                        time: f.get("time").number().unwrap_or(0.0) as u64,
                    })
                })
                .collect();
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
                let files = i
                    .files
                    .iter()
                    .map(|f| {
                        Json::object([
                            ("path", Json::Text(f.path.clone())),
                            ("size", Json::Number(f.size as f64)),
                            ("time", Json::Number(f.time as f64)),
                        ])
                    })
                    .collect();
                (id.clone(), Json::object([("tag", Json::Text(i.tag.clone())), ("files", Json::List(files))]))
            })
            .collect();
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
        }
        let text = Json::object([("installed", Json::Map(installed))]).write();
        std::fs::write(&file, text).map_err(|e| format!("{} could not be written: {e}", file.display()))
    }

    /// The installed mods, other than `but`, that brought the file `path`.
    fn others_with(&self, but: &str, path: &str) -> bool {
        self.installed.iter().any(|(id, i)| id != but && i.files.iter().any(|f| f.path.eq_ignore_ascii_case(path)))
    }
}

/// What in `bin\` is the package's own or a downloaded library's, which no mod may replace.
const PROTECTED: [&str; 11] = [
    "whiskey.exe",
    "sdl3.dll",
    "msvcp140.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "d3d12",
    "shader-replace",
    "pipeline-lists",
    "dlss",
    "fsr",
    "streamline",
];

/// Settings a user edits: one changed since the mod put it there is kept at an update.
const SETTINGS: [&str; 5] = ["ini", "json", "cfg", "toml", "yaml"];

/// Where a file of a mod's archive goes: its path there (after the top folder is left out,
/// where the mod's archive has one) against the mod's rules, the first that fits. None: the
/// file is not installed (documents, scripts, sources).
pub fn place(entry: &Entry, path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    for rule in entry.rules {
        let rest = if rule.from.ends_with('/') || rule.from.is_empty() {
            path.strip_prefix(rule.from)
        } else {
            // A rule that names a file takes that file alone, under the name `to` gives.
            (path == rule.from).then_some("")
        };
        let Some(rest) = rest else { continue };
        let to = format!("{}{rest}", rule.to).replace('/', "\\");
        return allowed(&to).then_some(to);
    }
    None
}

/// Whether a mod may put a file at `to` (from the install's folder): under `mods\`, or in
/// `bin\` beside the layer where it is none of the package's own, and nowhere else. Every part
/// of the path is a plain name.
pub fn allowed(to: &str) -> bool {
    let parts: Vec<&str> = to.split('\\').collect();
    let plain = |p: &&str| {
        !p.is_empty() && *p != "." && *p != ".." && !p.ends_with(['.', ' ']) && !p.contains([':', '/', '*', '?', '"', '<', '>', '|'])
    };
    if parts.len() < 2 || !parts.iter().all(plain) {
        return false;
    }
    match parts[0].to_ascii_lowercase().as_str() {
        "mods" => true,
        "bin" => !PROTECTED.contains(&parts[1].to_ascii_lowercase().as_str()),
        _ => false,
    }
}

/// The files under `dir`, as paths from it with `/` between their parts. A link is refused.
fn files_under(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut all = Vec::new();
    let mut queue = vec![String::new()];
    while let Some(rel) = queue.pop() {
        for entry in std::fs::read_dir(dir.join(&rel))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(std::io::Error::other(format!("{path} is a link")));
            }
            if kind.is_dir() { queue.push(path) } else { all.push(path) }
        }
    }
    all.sort();
    Ok(all)
}

fn stamp(path: &Path) -> (u64, u64) {
    let meta = std::fs::metadata(path).ok();
    let time = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    (meta.map_or(0, |m| m.len()), time)
}

/// Puts the mod `entry`, unpacked at `from`, into the install at `here` as version `tag`: each
/// file where the mod's rules place it, the files an earlier version brought and this one does
/// not removed, a settings file the user changed kept. What was installed, to note.
pub fn put(mods: &Mods, entry: &Entry, from: &Path, here: &Path, tag: &str) -> Result<Installed, String> {
    let mut found = files_under(from).map_err(|e| format!("the mod's files could not be read: {e}"))?;
    // An archive whose files are all in one folder: that folder is left out.
    if entry.strip
        && let Some(top) = found.first().and_then(|f| f.split_once('/')).map(|(top, _)| format!("{top}/"))
        && found.iter().all(|f| f.starts_with(&top))
    {
        found = found.into_iter().map(|f| f[top.len()..].to_owned()).collect();
        return put_from(mods, entry, &from.join(top.trim_end_matches('/')), found, here, tag);
    }
    put_from(mods, entry, from, found, here, tag)
}

fn put_from(mods: &Mods, entry: &Entry, from: &Path, found: Vec<String>, here: &Path, tag: &str) -> Result<Installed, String> {
    let placed: Vec<(String, String)> = found.into_iter().filter_map(|f| place(entry, &f).map(|to| (f, to))).collect();
    if placed.is_empty() {
        return Err(format!("{}'s release holds none of the files expected: its layout may have changed", entry.name));
    }
    let before = mods.installed.get(entry.id);
    let was = |to: &str| before.and_then(|i| i.files.iter().find(|f| f.path.eq_ignore_ascii_case(to)));
    let mut brought = Vec::new();
    for (file, to) in &placed {
        let target = here.join(to);
        let settings = target.extension().is_some_and(|e| SETTINGS.iter().any(|s| e.eq_ignore_ascii_case(s)));
        // A settings file is the user's once it is there: changed since it was brought, or
        // there before this mod was ever installed by the launcher.
        if settings && target.is_file() {
            let kept = match was(to) {
                Some(old) => stamp(&target) != (old.size, old.time),
                None => true,
            };
            if kept {
                if let Some(old) = was(to) {
                    brought.push(old.clone());
                }
                continue;
            }
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
        }
        std::fs::copy(from.join(file), &target).map_err(|e| format!("{to} could not be written ({e}): is the game running?"))?;
        let (size, time) = stamp(&target);
        brought.push(Brought { path: to.clone(), size, time });
    }
    // What the earlier version brought and this one does not.
    for old in before.iter().flat_map(|i| &i.files) {
        if !brought.iter().any(|b| b.path.eq_ignore_ascii_case(&old.path)) && !mods.others_with(entry.id, &old.path) {
            let _ = std::fs::remove_file(here.join(&old.path));
        }
    }
    Ok(Installed { tag: tag.to_owned(), files: brought })
}

/// Removes the files the mod `id` brought (but those another installed mod brought too, and
/// settings the user changed), then the folders left empty under `mods\`.
pub fn remove(mods: &Mods, id: &str, here: &Path) {
    let Some(installed) = mods.installed.get(id) else { return };
    for file in &installed.files {
        let target = here.join(&file.path);
        let settings = target.extension().is_some_and(|e| SETTINGS.iter().any(|s| e.eq_ignore_ascii_case(s)));
        if mods.others_with(id, &file.path) || !allowed(&file.path) || (settings && stamp(&target) != (file.size, file.time)) {
            continue;
        }
        let _ = std::fs::remove_file(&target);
        // Each folder up to `mods\` itself, if nothing is left in it.
        let mut dir = target.parent();
        while let Some(d) = dir {
            if d == here.join("mods") || d == here.join("bin") || std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
}

/// The file of `release` to download for `entry`: a `.zip` whose name holds each of the entry's
/// words, from the mod's own releases.
pub fn asset<'a>(entry: &Entry, release: &'a Release) -> Result<&'a crate::github::Asset, String> {
    let from = format!("https://github.com/{}/releases/download/", entry.repository);
    release
        .asset(|name| name.ends_with(".zip") && entry.asset.iter().all(|word| name.contains(word)) && !entry.not.iter().any(|word| name.contains(word)))
        .filter(|a| a.url.starts_with(&from))
        .ok_or_else(|| format!("{} {} has no file for this layer", entry.name, release.tag))
}

/// The largest a mod's download may be.
const LARGEST_MB: u64 = 1024;

/// Downloads the release `release` of `entry` and installs it at `here`, saying how far it is.
pub fn install(mods: &Mods, entry: &Entry, release: &Release, here: &Path, progress: &dyn Fn(String)) -> Result<Installed, String> {
    use crate::libraries::{fetch, system_tool};
    use std::os::windows::process::CommandExt;
    let asset = asset(entry, release)?;
    if asset.size > LARGEST_MB << 20 {
        return Err(format!("{} is larger than {LARGEST_MB} MB", asset.name));
    }
    let part = here.join("launcher").join(format!("{}.part", entry.id));
    let _ = std::fs::remove_dir_all(&part);
    let files = part.join("files");
    std::fs::create_dir_all(&files).map_err(|e| format!("{} could not be made: {e}", files.display()))?;
    let result = (|| {
        let archive = part.join("mod.zip");
        fetch(&asset.url, &archive, entry.name, progress)?;
        if asset.size > 0 && std::fs::metadata(&archive).map_or(0, |m| m.len()) != asset.size {
            return Err(format!("{} is not the size its release says", asset.name));
        }
        // The file is the one its author uploaded: GitHub's own SHA-256 of it, which every
        // release made since mid-2025 carries. One without is not installed.
        if asset.digest.is_empty() {
            return Err(format!("GitHub gives no SHA-256 for {}: it is not installed", asset.name));
        }
        if crate::libraries::sha256_file(&archive)? != asset.digest {
            return Err(format!("{} is not the file its release lists (SHA-256): it is not installed", asset.name));
        }
        progress(tr("unpacking", "extraindo").to_owned());
        // Windows' tar leaves out of an archive any path that would land outside the folder.
        let status = std::process::Command::new(system_tool("tar.exe"))
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&files)
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| format!("tar.exe did not start: {e}"))?;
        if !status.success() {
            return Err(format!("{} could not be unpacked", asset.name));
        }
        progress(tr("installing", "instalando").to_owned());
        put(mods, entry, &files, here, &release.tag)
    })();
    let _ = std::fs::remove_dir_all(&part);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> &'static Entry {
        CATALOG.iter().find(|e| e.id == id).unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("launcher-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_catalogue_names_real_repositories_and_known_needs() {
        for entry in &CATALOG {
            assert!(crate::github::named(entry.repository), "{}", entry.repository);
            for need in entry.needs {
                assert!(CATALOG.iter().any(|e| e.id == *need), "{} needs {need}", entry.id);
            }
            for rule in entry.rules {
                let to = if rule.to.ends_with('/') { format!("{}x", rule.to) } else { rule.to.to_owned() };
                assert!(allowed(&to.replace('/', "\\")), "{}: {}", entry.id, rule.to);
            }
        }
    }

    #[test]
    fn a_mods_files_go_only_where_mods_may() {
        let k = entry("kerosene");
        assert_eq!(place(k, "mods/Kerosene.asi").as_deref(), Some("mods\\Kerosene.asi"));
        assert_eq!(place(k, "mods/Kerosene/themes/a.json").as_deref(), Some("mods\\Kerosene\\themes\\a.json"));
        for left in ["bin/xinput1_4.dll", "install.bat", "sdl3/SDL3.dll", "bin/other.dll", "licenses/x.txt", "mods/../bin/whiskey.exe", "mods/a/./b", "mods/con:x"] {
            assert_eq!(place(k, left), None, "{left}");
        }
        assert_eq!(place(entry("spotify-radio"), "SpotifyRadio.asi").as_deref(), Some("mods\\SpotifyRadio.asi"));
        assert_eq!(place(entry("spotify-radio"), "source/media.cpp"), None);
        let m = entry("menyoo");
        assert_eq!(place(m, "bins/trainer/dxgi.dll").as_deref(), Some("mods\\MenyooDX12.dll"));
        assert_eq!(place(m, "menyooStuff/Cards/a.png").as_deref(), Some("mods\\menyooStuff\\Cards\\a.png"));
        for left in ["bins/online/dxgi.dll", "bins/both/version.dll", "relay/menyoo-relay.exe", "scripts/install.ps1"] {
            assert_eq!(place(m, left), None, "{left}");
        }
        for bad in ["bin\\whiskey.exe", "bin\\SDL3.dll", "bin\\D3D12\\D3D12Core.dll", "bin\\dlss\\x.dll", "options.ini", "mods", "data\\x", "mods\\..\\x", "mods\\x.", "C:\\x\\y"] {
            assert!(!allowed(bad), "{bad}");
        }
        assert!(allowed("bin\\xinput1_4.dll") && allowed("mods\\a\\b.asi"));
    }

    #[test]
    fn a_mod_is_put_updated_and_removed_and_the_users_settings_stay() {
        let root = scratch("put");
        let (here, v1, v2) = (root.join("here"), root.join("v1"), root.join("v2"));
        write(&here.join("bin").join("whiskey.exe"), "layer");
        // The archive has one top folder, as the mod's has.
        write(&v1.join("Top-1").join("mods").join("Zombie.asi"), "one");
        write(&v1.join("Top-1").join("mods").join("Zombie").join("old.dat"), "gone in v2");
        write(&v1.join("Top-1").join("mods").join("Zombie.ini"), "speed = 1");
        write(&v1.join("Top-1").join("README.txt"), "not installed");
        let undead = entry("leonida-undead");
        let mut mods = Mods::default();
        let done = put(&mods, undead, &v1, &here, "v1").unwrap();
        assert_eq!(done.files.len(), 3);
        assert!(here.join("mods").join("Zombie.asi").is_file() && !here.join("README.txt").exists());
        mods.installed.insert(undead.id.to_owned(), done);

        // The user changes the settings; the next version brings its own and drops a file.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        write(&here.join("mods").join("Zombie.ini"), "speed = 9, mine");
        write(&v2.join("Top-2").join("mods").join("Zombie.asi"), "two");
        write(&v2.join("Top-2").join("mods").join("Zombie.ini"), "speed = 1");
        let done = put(&mods, undead, &v2, &here, "v2").unwrap();
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        assert_eq!(read(here.join("mods").join("Zombie.asi")), "two");
        assert_eq!(read(here.join("mods").join("Zombie.ini")), "speed = 9, mine", "the user's settings are kept");
        assert!(!here.join("mods").join("Zombie").join("old.dat").exists(), "what the new version dropped goes");
        mods.installed.insert(undead.id.to_owned(), done);

        remove(&mods, undead.id, &here);
        assert!(!here.join("mods").join("Zombie.asi").exists());
        assert!(here.join("mods").join("Zombie.ini").is_file(), "settings the user changed stay after a removal");
        assert_eq!(read(here.join("bin").join("whiskey.exe")), "layer");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_two_mods_brought_stays_while_one_of_them_is_installed() {
        let root = scratch("shared");
        let (here, a, b) = (root.join("here"), root.join("a"), root.join("b"));
        write(&a.join("mods").join("ViceHook.dll"), "hook");
        write(&a.join("mods").join("Kerosene.asi"), "menu");
        write(&b.join("Top").join("mods").join("ViceHook.dll"), "hook, newer");
        write(&b.join("Top").join("mods").join("Zombie.asi"), "zombies");
        let mut mods = Mods::default();
        let done = put(&mods, entry("kerosene"), &a, &here, "v1").unwrap();
        mods.installed.insert("kerosene".to_owned(), done);
        let done = put(&mods, entry("leonida-undead"), &b, &here, "v1").unwrap();
        mods.installed.insert("leonida-undead".to_owned(), done);
        remove(&mods, "leonida-undead", &here);
        assert!(here.join("mods").join("ViceHook.dll").is_file(), "Kerosene still needs it");
        assert!(!here.join("mods").join("Zombie.asi").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_release_file_taken_is_the_one_for_this_layer() {
        use crate::github::Asset;
        let asset_of = |name: &str, repository: &str| Asset {
            name: name.to_owned(),
            url: format!("https://github.com/{repository}/releases/download/v1/{name}"),
            size: 1,
            digest: String::new(),
        };
        let release = |assets: Vec<Asset>| Release {
            tag: "v1".to_owned(),
            title: String::new(),
            prerelease: false,
            day: String::new(),
            notes: String::new(),
            page: String::new(),
            assets,
        };
        let k = entry("kerosene");
        let both = release(vec![
            asset_of("Kerosene-0.12.1-alpha-victory-darner.zip", k.repository),
            asset_of("Kerosene-0.12.1-alpha-larp.zip", k.repository),
        ]);
        assert_eq!(asset(k, &both).unwrap().name, "Kerosene-0.12.1-alpha-larp.zip");
        let elsewhere = release(vec![asset_of("Kerosene-0.12.1-alpha-larp.zip", "someone/else")]);
        assert!(asset(k, &elsewhere).is_err(), "only from the mod's own releases");
        let m = entry("menyoo");
        let two = release(vec![asset_of("Menyoo-Online-v4.3.1-Windows-x64.zip", m.repository), asset_of("Menyoo-DX12-v4.3.1-Windows-x64.zip", m.repository)]);
        assert_eq!(asset(m, &two).unwrap().name, "Menyoo-DX12-v4.3.1-Windows-x64.zip");
    }

    #[test]
    fn installed_mods_are_noted_and_read_back() {
        let here = scratch("noted");
        let mut mods = Mods::read(&here);
        assert!(mods.installed.is_empty());
        let files = vec![Brought { path: "mods\\Kerosene.asi".to_owned(), size: 10, time: 20 }];
        mods.installed.insert("kerosene".to_owned(), Installed { tag: "v1.2".to_owned(), files });
        mods.write(&here).unwrap();
        let read = Mods::read(&here);
        assert_eq!(read.installed, mods.installed);
        assert_eq!(read.updates(), 0);
        let _ = std::fs::remove_dir_all(&here);
    }

    /// Downloads every mod the launcher installs from its author's newest release, installs it
    /// into a scratch folder, updates it in place and removes it. Asks GitHub and downloads
    /// about 130 MB: run by hand with `--ignored` when a mod's layout may have changed.
    #[test]
    #[ignore]
    fn every_mod_installs_from_its_newest_release() {
        let here = scratch("real");
        std::fs::create_dir_all(here.join("launcher")).unwrap();
        let mut mods = Mods::default();
        for entry in CATALOG.iter().filter(|e| e.installs()) {
            let release = crate::github::latest(entry.repository).unwrap();
            let done = install(&mods, entry, &release, &here, &|_| ()).unwrap_or_else(|e| panic!("{}: {e}", entry.id));
            assert!(!done.files.is_empty(), "{}", entry.id);
            eprintln!("{} {}: {} files", entry.id, release.tag, done.files.len());
            mods.installed.insert(entry.id.to_owned(), done);
            // The same version again, as an update finds it: nothing is lost.
            let again = install(&mods, entry, &release, &here, &|_| ()).unwrap();
            assert_eq!(again.files.len(), mods.installed[entry.id].files.len(), "{}", entry.id);
            mods.installed.insert(entry.id.to_owned(), again);
        }
        assert!(here.join("mods").join("Kerosene.asi").is_file());
        assert!(here.join("mods").join("MenyooDX12.dll").is_file());
        assert!(!here.join("bin").exists(), "no mod of the catalogue needs a file beside the layer");
        for id in mods.installed.keys().cloned().collect::<Vec<_>>() {
            remove(&mods, &id, &here);
            mods.installed.remove(&id);
        }
        let left = files_under(&here.join("mods")).unwrap();
        assert!(left.is_empty(), "left behind: {left:?}");
        let _ = std::fs::remove_dir_all(&here);
    }
}
