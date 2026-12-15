//! Every `WHISKEY_*` variable the documents name (`docs/`, the replacement
//! shaders' README) and the launcher hands the layer (`apps/launcher`'s
//! `play.rs`, the ones it sets and the ones it passes through) is one the
//! layer's code reads: a switch renamed or dropped in the code leaves no name
//! behind that a player would set for nothing.

use std::path::{Path, PathBuf};

/// The source tree this test was built from.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// The `WHISKEY_*` names in `text`, a prefix alone (`WHISKEY_*`) left out.
fn names(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("WHISKEY_") {
        let tail = &rest[at..];
        let len = tail.find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')).unwrap_or(tail.len());
        let name = tail[..len].trim_end_matches('_');
        if name.len() > "WHISKEY".len() {
            found.push(name.to_owned());
        }
        rest = &tail[len.max(1)..];
    }
    found
}

/// The `.rs` files under `dir`, but those under `skip`.
fn sources(dir: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path == skip || path.file_name().is_some_and(|n| n == "target") {
            continue;
        }
        if path.is_dir() {
            sources(&path, skip, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn every_variable_the_documents_and_the_launcher_name_is_read_by_the_layer() {
    let root = root();
    let launcher = root.join("apps").join("launcher");
    let mut files = Vec::new();
    for dir in ["crates", "apps"] {
        sources(&root.join(dir), &launcher, &mut files);
    }
    let code: String = files.iter().map(|f| read(f)).collect();
    assert!(code.contains("\"WHISKEY_LOG\""), "the layer's sources are read");

    let mut named: Vec<(String, String)> = Vec::new();
    let mut documents = vec![root.join("shaders").join("replace").join("README.md")];
    if let Ok(entries) = std::fs::read_dir(root.join("docs")) {
        documents.extend(entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")));
    }
    for doc in documents {
        let shown = doc.strip_prefix(&root).unwrap_or(&doc).display().to_string();
        named.extend(names(&read(&doc)).into_iter().map(|n| (n, shown.clone())));
    }
    // The launcher's own code, not its tests (which name what it must not set).
    let play = read(&launcher.join("src").join("play.rs"));
    let play = play.split("#[cfg(test)]").next().unwrap_or_default();
    named.extend(names(play).into_iter().map(|n| (n, "apps/launcher/src/play.rs".to_owned())));
    assert!(named.iter().any(|(n, _)| n == "WHISKEY_CACHE_DIR"), "the launcher's names are read");

    let mut orphans: Vec<String> = named
        .into_iter()
        .filter(|(n, _)| !code.contains(&format!("\"{n}\"")))
        .map(|(n, at)| format!("{n} ({at})"))
        .collect();
    orphans.sort();
    orphans.dedup();
    assert!(orphans.is_empty(), "named, but read nowhere in the layer's code: {orphans:?}");
}

#[test]
fn a_name_is_read_whole_and_a_prefix_alone_is_none() {
    assert_eq!(names("`WHISKEY_SHADER_WAIT=all`, WHISKEY_* and WHISKEY_."), ["WHISKEY_SHADER_WAIT"]);
    assert_eq!(names("(\"WHISKEY_A\", \"WHISKEY_B2_\")"), ["WHISKEY_A", "WHISKEY_B2"]);
}
