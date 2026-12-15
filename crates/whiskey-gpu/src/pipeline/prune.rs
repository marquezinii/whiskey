//! Lets go of the pipeline cache's sets of entries that no host this PC
//! runs on makes any more. Under vkd3d-proton each host (its build, its
//! shader interface key and the driver's cache UUID) has a folder of its own
//! in the pipelines' folder, `blobs-` and 16 hex digits (`super::blobs`), so
//! every driver or Proton update starts a new one and the old ones stay,
//! a few hundred megabytes to some gigabytes each, read by nothing.
//!
//! What can be told apart by its name, and only that, is let go of: such a
//! host folder. Never `blobs` (Windows' own, where a new driver replaces an
//! entry in place under its name), nor `blobs-pix` (a capture tool's), nor
//! the translated shaders (`shaders`, named by their content, not by the
//! build that made them: the entries of an old layer's translator cannot be
//! told from the current one's). Which folder is this run's is not asked of
//! `super::blobs` (its code is part of the entries' names: a line added
//! there names every pipeline anew), but read from the disk: the one folder
//! this run has written in. Until this run has written in exactly one, as
//! when every pipeline it draws with was already on disk, nothing is let go
//! of. The most recent of the others is kept too, for a PC that goes back
//! and forth between two hosts (two cards, two Proton versions).
//!
//! On unless `WHISKEY_CACHE_PRUNE=0`. The idea is VODKA's open pull request
//! #2607 (skuza-oss/vodka, GPL-3.0-or-later), which lets go of entries not
//! used lately; here it is the sets of another host, by name, instead.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often, and for how long, the folders are looked at for the one this
/// run writes in: the first entries are written within a minute or two of
/// play (the host's sweep, `super::save_lists_soon`).
const LOOK_EVERY: Duration = Duration::from_secs(30);
const LOOK_FOR: Duration = Duration::from_secs(20 * 60);

/// Whether `name` is a host's own folder of entries: `blobs-` and 16
/// lowercase hex digits, as `super::blobs` names them.
fn host_folder(name: &str) -> bool {
    name.strip_prefix("blobs-")
        .is_some_and(|hex| hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// The host folders to let go of, from those `found` beside one another:
/// their names, each with when it, or a folder in it, was last written,
/// and whether that was in this run. Nothing unless this run wrote in
/// exactly one; then every other but the most recent.
fn stale(found: &[(String, SystemTime, bool)]) -> Vec<String> {
    let hosts: Vec<&(String, SystemTime, bool)> = found.iter().filter(|(name, _, _)| host_folder(name)).collect();
    if hosts.iter().filter(|(_, _, ours)| *ours).count() != 1 {
        return Vec::new();
    }
    let mut others: Vec<&(String, SystemTime, bool)> = hosts.into_iter().filter(|(_, _, ours)| !ours).collect();
    others.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    others.into_iter().skip(1).map(|(name, _, _)| name.clone()).collect()
}

#[test]
fn only_the_sets_of_other_hosts_are_let_go_and_the_last_other_is_kept() {
    let at = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
    let set = |name: &str, s: u64, ours: bool| (name.to_owned(), at(s), ours);
    let found = [
        set("blobs-00000000000000aa", 10, false),
        set("blobs-00000000000000bb", 30, false),
        set("blobs-00000000000000cc", 20, false),
        set("blobs-00000000000000dd", 40, true),
        set("blobs", 5, false),
        set("blobs-pix", 1, false),
        set("blobs-00000000000000AA", 1, false),
        set("blobs-0000000000000aa", 1, false),
        set("blobs-00000000000000zz", 1, false),
    ];
    assert_eq!(stale(&found), ["blobs-00000000000000cc", "blobs-00000000000000aa"]);
    // This run has written in none of them yet, or (impossibly) in two: nothing.
    let none: Vec<_> = found.iter().map(|(n, t, _)| (n.clone(), *t, false)).collect();
    assert!(stale(&none).is_empty());
    let mut two = found.to_vec();
    two[0].2 = true;
    assert!(stale(&two).is_empty());
    // Written in `blobs` alone (a host that could not be read): nothing.
    assert!(stale(&[set("blobs", 50, true), set("blobs-00000000000000aa", 1, false), set("blobs-00000000000000bb", 2, false)]).is_empty());
    // This run's and one other: the other is kept.
    assert!(stale(&[set("blobs-00000000000000aa", 1, false), set("blobs-00000000000000bb", 2, true)]).is_empty());
}

#[test]
fn letting_go_deletes_the_named_sets_and_nothing_beside_them() {
    let root = std::env::temp_dir().join(format!("whiskey-prune-test-{}", std::process::id()));
    let dir = root.join("pipelines");
    let entry = |set: &str| {
        let folder = dir.join(set).join("ab");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("cdef"), [0u8; 64]).unwrap();
    };
    for set in ["blobs-00000000000000aa", "blobs-00000000000000bb", "blobs-00000000000000cc", "blobs"] {
        entry(set);
    }
    std::fs::write(dir.join("blob-names-0123456789abcdef.txt"), "x").unwrap();
    let started = SystemTime::now() + Duration::from_secs(3600);
    let found = folders(&dir, started);
    assert_eq!(found.len(), 4, "the folders, not the files beside them");
    let_go(&dir, &["blobs-00000000000000aa".to_owned(), "blobs".to_owned(), "../pipelines".to_owned()], "blobs-00000000000000cc");
    assert!(!dir.join("blobs-00000000000000aa").exists());
    for kept in ["blobs-00000000000000bb/ab/cdef", "blobs-00000000000000cc/ab/cdef", "blobs/ab/cdef", "blob-names-0123456789abcdef.txt"] {
        assert!(dir.join(kept).exists(), "{kept}");
    }
    // A folder not named `pipelines` is never pruned in.
    let other = root.join("shaders");
    std::fs::create_dir_all(other.join("blobs-00000000000000aa")).unwrap();
    let_go(&other, &["blobs-00000000000000aa".to_owned()], "");
    assert!(other.join("blobs-00000000000000aa").exists());
    std::fs::remove_dir_all(&root).unwrap();
}

/// Whether the cache's pipelines should be pruned (`WHISKEY_CACHE_PRUNE`).
fn on() -> bool {
    std::env::var("WHISKEY_CACHE_PRUNE").map_or(true, |v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Starts, once, the thread that looks for the folder this run writes in
/// and then lets go of the stale ones ([`stale`]) in `dir`, the pipelines'
/// folder of the cache. Only under vkd3d-proton: on Windows the entries are
/// all in `blobs`.
pub(super) fn start(dir: &Path) {
    let started = SystemTime::now();
    if !on() {
        tracing::info!("pipeline cache: the sets of other hosts are kept (WHISKEY_CACHE_PRUNE=0)");
        return;
    }
    if !crate::host::on_wine() {
        return;
    }
    let dir = dir.to_path_buf();
    let spawned = std::thread::Builder::new().name("whiskey-cache-prune".into()).spawn(move || {
        let mut looked = Duration::ZERO;
        while looked < LOOK_FOR {
            std::thread::sleep(LOOK_EVERY);
            looked += LOOK_EVERY;
            let found = folders(&dir, started);
            if found.iter().any(|(name, _, ours)| *ours && host_folder(name)) {
                let gone = stale(&found);
                if !gone.is_empty() {
                    let mine = found.iter().find(|(name, _, ours)| *ours && host_folder(name)).map(|(n, _, _)| n.as_str());
                    let_go(&dir, &gone, mine.unwrap_or(""));
                }
                return;
            }
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "pipeline cache: the sets of other hosts are kept (no thread to look for them)");
    }
}

/// The folders in `dir`, each with when it or a folder in it was last
/// written, and whether that was since `started`. Links and junctions are
/// left out: what they point at is not the cache's.
fn folders(dir: &Path, started: SystemTime) -> Vec<(String, SystemTime, bool)> {
    let Ok(list) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found = Vec::new();
    for entry in list.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else { continue };
        if !plain_folder(&meta) {
            continue;
        }
        let mut last = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        // The entries are in folders by the first digits of their names:
        // a new entry changes its folder's time, not always this one's.
        if host_folder(&name)
            && let Ok(inner) = std::fs::read_dir(entry.path())
        {
            for sub in inner.flatten() {
                if let Ok(m) = std::fs::symlink_metadata(sub.path())
                    && plain_folder(&m)
                    && let Ok(t) = m.modified()
                {
                    last = last.max(t);
                }
            }
        }
        found.push((name, last, last >= started));
    }
    found
}

/// A folder of its own: not a link, not a junction or other reparse point.
fn plain_folder(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.is_dir() && !meta.file_type().is_symlink() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}

/// Deletes the host folders named `gone` in `dir`, after checking again
/// that each is a plain folder of that name directly in the cache's
/// `pipelines` folder, and says what was freed.
fn let_go(dir: &Path, gone: &[String], mine: &str) {
    let Ok(base) = std::fs::canonicalize(dir) else { return };
    if !base.file_name().is_some_and(|n| n.eq_ignore_ascii_case("pipelines")) {
        tracing::warn!(dir = %base.display(), "pipeline cache: not a `pipelines` folder, nothing let go of");
        return;
    }
    let (mut freed, mut sets) = (0u64, 0usize);
    for name in gone {
        if !host_folder(name) {
            continue;
        }
        let path: PathBuf = base.join(name);
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        let inside = std::fs::canonicalize(&path).ok().and_then(|p| p.parent().map(Path::to_path_buf));
        if !plain_folder(&meta) || inside.as_deref() != Some(base.as_path()) {
            continue;
        }
        let bytes = size(&path);
        match std::fs::remove_dir_all(&path) {
            Ok(()) => {
                freed += bytes;
                sets += 1;
                tracing::info!(set = %name, mb = bytes / (1024 * 1024), "pipeline cache: another host's set let go of");
            }
            Err(error) => tracing::warn!(set = %name, %error, "pipeline cache: another host's set could not be let go of"),
        }
    }
    if sets > 0 {
        tracing::info!(
            sets,
            mb = freed / (1024 * 1024),
            this_run = mine,
            "pipeline cache: sets of hosts no longer run let go of; this run's and the last other kept (WHISKEY_CACHE_PRUNE=0 keeps them all)"
        );
    }
}

/// The bytes of the files under `path`, links not followed.
fn size(path: &Path) -> u64 {
    let Ok(list) = std::fs::read_dir(path) else { return 0 };
    list.flatten()
        .map(|entry| match std::fs::symlink_metadata(entry.path()) {
            Ok(meta) if plain_folder(&meta) => size(&entry.path()),
            Ok(meta) if meta.is_file() => meta.len(),
            _ => 0,
        })
        .sum()
}
