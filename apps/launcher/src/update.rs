//! The launcher's own versions: which one this is, the ones published since (or before: any
//! version can be put back), and putting one in place of this one.
//!
//! A version is a release of the project's repository on GitHub whose package is
//! `whiskey-<tag>-windows-x64.zip` with its SHA-256 beside it (`.sha256`), as the release workflow
//! publishes them. Installing one downloads the package, checks it against that SHA-256, unpacks
//! it beside the launcher and puts its files in place of this version's: the package's own files
//! only (the programs, the layer's shaders and lists, the redistributables), never what the user
//! made (options, saves, caches, downloaded libraries, mods). A file in use (this program) is
//! renamed aside first, which Windows allows, and removed at the next start. If a file cannot be
//! put in place, the ones already moved are put back.

use crate::github::{Asset, Release};
use crate::libraries::{check, fetch, system_tool};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// No console window for the tool (`CREATE_NO_WINDOW`).
const NO_WINDOW: u32 = 0x0800_0000;

/// This version, as the build names it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// This version's tag.
pub fn tag() -> String {
    format!("v{VERSION}")
}

/// The package of `release` and its SHA-256's file, if the release has both.
pub fn package(release: &Release) -> Option<(&Asset, &Asset)> {
    let zip = release.asset(|n| n.starts_with("whiskey-") && n.ends_with("-windows-x64.zip"))?;
    let sum = release.asset(|n| n == format!("{}.sha256", zip.name.to_ascii_lowercase()))?;
    Some((zip, sum))
}

/// The folders of the package that are replaced whole (a file a newer version no longer has must
/// not stay): the layer's replacement shaders and pipeline lists, and the Agility SDK's runtime.
const WHOLE: [&str; 3] = ["bin\\shader-replace", "bin\\pipeline-lists", "bin\\D3D12"];

/// What is never taken from a package, whatever it holds: the user's own.
const KEPT: [&str; 8] = ["options.ini", "bindings.ini", "data", "cache", "logs", "launcher", "mods", "support"];

/// The name a file or folder in use is given while the new one takes its place.
fn aside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    path.with_file_name(name)
}

/// Removes what an earlier update put aside (`*.old`) in `here` and its `bin`.
pub fn clean(here: &Path) {
    let _ = std::fs::remove_dir_all(here.join("update.part"));
    for dir in [here.to_path_buf(), here.join("bin")] {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "old") {
                let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            }
        }
    }
}

/// The files and whole folders of the package unpacked at `from`, as paths from its root: what
/// [`place`] moves.
fn moves(from: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    let mut queue = vec![PathBuf::new()];
    while let Some(rel) = queue.pop() {
        for entry in std::fs::read_dir(from.join(&rel))? {
            let entry = entry?;
            let path = rel.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(std::io::Error::other(format!("{} is a link", path.display())));
            }
            let top = path.iter().next().map(|p| p.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if KEPT.contains(&top.as_str()) {
                continue;
            }
            if kind.is_dir() && !WHOLE.iter().any(|w| path.as_os_str().eq_ignore_ascii_case(w)) {
                queue.push(path);
            } else {
                all.push(path);
            }
        }
    }
    all.sort();
    Ok(all)
}

/// Puts the package unpacked at `from` in place of the install at `here`. On a failure what was
/// moved is put back, and the install is as it was.
pub fn place(from: &Path, here: &Path) -> Result<usize, String> {
    let all = moves(from).map_err(|e| format!("the package could not be read: {e}"))?;
    if !all.iter().any(|p| p.as_os_str().eq_ignore_ascii_case("Whiskey.exe")) {
        return Err("the package holds no Whiskey.exe".to_owned());
    }
    // What was moved: the new path, and the old one put aside (if there was one).
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| {
        for rel in &all {
            let (new, to) = (from.join(rel), here.join(rel));
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
            }
            let old = if to.exists() {
                let old = aside(&to);
                let _ = if old.is_dir() { std::fs::remove_dir_all(&old) } else { std::fs::remove_file(&old) };
                std::fs::rename(&to, &old).map_err(|e| format!("{} is in use ({e}): close the game and try again", to.display()))?;
                Some(old)
            } else {
                None
            };
            if let Err(e) = std::fs::rename(&new, &to) {
                if let Some(old) = &old {
                    let _ = std::fs::rename(old, &to);
                }
                return Err(format!("{} could not be put in place: {e}", to.display()));
            }
            done.push((to, old));
        }
        Ok(())
    })();
    if let Err(why) = result {
        for (to, old) in done.into_iter().rev() {
            let _ = if to.is_dir() { std::fs::remove_dir_all(&to) } else { std::fs::remove_file(&to) };
            if let Some(old) = old {
                let _ = std::fs::rename(old, &to);
            }
        }
        return Err(why);
    }
    Ok(all.len())
}

/// Downloads the version `release`, checks it and puts it in place of the install at `here`,
/// saying how far it is with `progress`. The launcher is then started again ([`restart`]).
pub fn install(release: &Release, here: &Path, progress: &dyn Fn(String)) -> Result<(), String> {
    let (zip, sum) = package(release).ok_or_else(|| format!("{} has no package for Windows", release.tag))?;
    for asset in [zip, sum] {
        // Only the project's own releases on GitHub are taken.
        if !asset.url.starts_with(&format!("https://github.com/{}/releases/download/", crate::brand::REPOSITORY)) {
            return Err(format!("{} is not one of the project's own files", asset.url));
        }
    }
    let part = here.join("update.part");
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| format!("{} could not be made: {e} (is the folder one you can write?)", part.display()))?;
    let result = (|| {
        let (archive, sums) = (part.join("package.zip"), part.join("package.sha256"));
        fetch(&sum.url, &sums, "the checksum", progress)?;
        let want = std::fs::read_to_string(&sums).unwrap_or_default();
        let want = want.split_whitespace().next().unwrap_or("").to_owned();
        if want.len() != 64 || !want.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("the release's checksum could not be read".to_owned());
        }
        fetch(&zip.url, &archive, &release.tag, progress)?;
        check(&archive, &want, "the package")?;
        progress(format!("{}: unpacking", release.tag));
        let files = part.join("files");
        std::fs::create_dir_all(&files).map_err(|e| format!("{} could not be made: {e}", files.display()))?;
        // Windows' tar leaves out of an archive any path that would land outside the folder.
        let status = Command::new(system_tool("tar.exe"))
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&files)
            .creation_flags(NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("tar.exe did not start: {e}"))?;
        if !status.success() {
            return Err("the package could not be unpacked".to_owned());
        }
        progress(format!("{}: installing", release.tag));
        place(&files, here).map(|_| ())
    })();
    let _ = std::fs::remove_dir_all(&part);
    result
}

/// Starts the launcher at `here` again (the version just put in place), saying which version it
/// came from, so this one can end.
pub fn restart(here: &Path) -> Result<(), String> {
    Command::new(here.join("Whiskey.exe"))
        .arg("--updated-from")
        .arg(VERSION)
        .current_dir(here)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("the new version could not be started: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("launcher-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_package_takes_the_place_of_this_version_and_the_users_files_stay() {
        let root = scratch("place");
        let (new, here) = (root.join("new"), root.join("here"));
        write(&here.join("Whiskey.exe"), "old launcher");
        write(&here.join("bin").join("whiskey.exe"), "old layer");
        write(&here.join("bin").join("shader-replace").join("gone.dxil"), "a shader the new version dropped");
        write(&here.join("bin").join("dlss").join("nvngx_dlss.dll"), "downloaded");
        write(&here.join("options.ini"), "mine");
        write(&here.join("data").join("save"), "mine");
        write(&new.join("Whiskey.exe"), "new launcher");
        write(&new.join("bin").join("whiskey.exe"), "new layer");
        write(&new.join("bin").join("shader-replace").join("kept.dxil"), "new shader");
        write(&new.join("README.md"), "new readme");
        write(&new.join("options.ini"), "a package must never bring this");
        write(&new.join("data").join("save"), "nor this");

        assert_eq!(place(&new, &here), Ok(4));
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        assert_eq!(read(here.join("Whiskey.exe")), "new launcher");
        assert_eq!(read(here.join("bin").join("whiskey.exe")), "new layer");
        assert_eq!(read(here.join("README.md")), "new readme");
        assert!(here.join("bin").join("shader-replace").join("kept.dxil").is_file());
        assert!(!here.join("bin").join("shader-replace").join("gone.dxil").exists(), "the folder is replaced whole");
        assert_eq!(read(here.join("bin").join("dlss").join("nvngx_dlss.dll")), "downloaded");
        assert_eq!((read(here.join("options.ini")), read(here.join("data").join("save"))), ("mine".to_owned(), "mine".to_owned()));
        assert!(here.join("Whiskey.exe.old").is_file(), "the one in use is put aside");
        clean(&here);
        assert!(!here.join("Whiskey.exe.old").exists() && !here.join("bin").join("whiskey.exe.old").exists());
        assert!(!here.join("bin").join("shader-replace.old").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_package_without_the_launcher_is_refused() {
        let root = scratch("refused");
        let (new, here) = (root.join("new"), root.join("here"));
        write(&here.join("Whiskey.exe"), "old");
        write(&new.join("bin").join("whiskey.exe"), "new layer");
        assert!(place(&new, &here).is_err());
        assert_eq!(std::fs::read_to_string(here.join("Whiskey.exe")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_release_has_its_package_and_checksum() {
        let release = |assets: &str| {
            Release::read(&Json::parse(&format!(r#"{{"tag_name":"v0.2.0","assets":[{assets}]}}"#)).unwrap()).unwrap()
        };
        let asset = |name: &str| format!(r#"{{"name":"{name}","size":1,"browser_download_url":"https://github.com/x/{name}"}}"#);
        let full = release(&[asset("Whiskey-Setup-0.2.0.exe"), asset("whiskey-v0.2.0-windows-x64.zip"), asset("whiskey-v0.2.0-windows-x64.zip.sha256")].join(","));
        let (zip, sum) = package(&full).unwrap();
        assert_eq!((zip.name.as_str(), sum.name.as_str()), ("whiskey-v0.2.0-windows-x64.zip", "whiskey-v0.2.0-windows-x64.zip.sha256"));
        assert!(package(&release(&asset("whiskey-v0.2.0-windows-x64.zip"))).is_none(), "no checksum, no install");
        assert!(tag().starts_with('v'));
    }
}
