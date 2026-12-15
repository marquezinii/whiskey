//! What GitHub says of a repository's releases: the launcher's own new versions, the mods' and
//! the libraries'. Asked without an account through GitHub's public API by Windows' own
//! `curl.exe`; nothing of the user's is sent. GitHub answers 60 such questions an hour to one
//! address, so answers are kept ([`crate::update`]) and asked again only after a while.

use crate::json::Json;
use crate::libraries::system_tool;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

/// No console window for the tool (`CREATE_NO_WINDOW`).
const NO_WINDOW: u32 = 0x0800_0000;

/// A file of a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// The SHA-256 GitHub gives for the file, as 64 lower-case hexadecimal digits; empty
    /// where it gives none.
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Its tag, as `v1.2.0`.
    pub tag: String,
    pub title: String,
    pub prerelease: bool,
    /// The day it was published (`2026-12-15`).
    pub day: String,
    pub notes: String,
    /// Its page on GitHub.
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn read(json: &Json) -> Option<Release> {
        let text = |key: &str| json.get(key).text().unwrap_or("").to_owned();
        let tag = text("tag_name");
        if tag.is_empty() || json.get("draft").bool() == Some(true) {
            return None;
        }
        let assets = json
            .get("assets")
            .list()
            .iter()
            .filter_map(|a| {
                Some(Asset {
                    name: a.get("name").text()?.to_owned(),
                    url: a.get("browser_download_url").text()?.to_owned(),
                    size: a.get("size").number().unwrap_or(0.0) as u64,
                    digest: a
                        .get("digest")
                        .text()
                        .and_then(|d| d.strip_prefix("sha256:"))
                        .map(str::to_ascii_lowercase)
                        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
                        .unwrap_or_default(),
                })
            })
            .collect();
        Some(Release {
            title: text("name"),
            prerelease: json.get("prerelease").bool() == Some(true),
            day: text("published_at").chars().take(10).collect(),
            notes: text("body"),
            page: text("html_url"),
            assets,
            tag,
        })
    }

    pub fn write(&self) -> Json {
        Json::object([
            ("tag_name", Json::Text(self.tag.clone())),
            ("name", Json::Text(self.title.clone())),
            ("prerelease", Json::Bool(self.prerelease)),
            ("published_at", Json::Text(self.day.clone())),
            ("body", Json::Text(self.notes.clone())),
            ("html_url", Json::Text(self.page.clone())),
            (
                "assets",
                Json::List(
                    self.assets
                        .iter()
                        .map(|a| {
                            Json::object([
                                ("name", Json::Text(a.name.clone())),
                                ("browser_download_url", Json::Text(a.url.clone())),
                                ("size", Json::Number(a.size as f64)),
                                ("digest", Json::Text(if a.digest.is_empty() { String::new() } else { format!("sha256:{}", a.digest) })),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    /// The release's file whose name `fits`.
    pub fn asset(&self, fits: impl Fn(&str) -> bool) -> Option<&Asset> {
        self.assets.iter().find(|a| fits(&a.name.to_ascii_lowercase()))
    }
}

/// Whether `repository` is an owner and a name, of the characters GitHub's have: only such a
/// name is put in an address.
pub fn named(repository: &str) -> bool {
    let ok = |part: &str| {
        !part.is_empty() && part.len() <= 100 && !part.starts_with('.') && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    repository.split_once('/').is_some_and(|(owner, name)| ok(owner) && ok(name))
}

/// GitHub's answer to `path` of its API, as text.
fn ask(path: &str) -> Result<String, String> {
    let out = Command::new(system_tool("curl.exe"))
        .args(["--location", "--fail", "--silent", "--show-error", "--max-time", "20", "--proto", "=https"])
        .args(["--header", "Accept: application/vnd.github+json", "--header", "X-GitHub-Api-Version: 2022-11-28"])
        .args(["--user-agent", "whiskey-launcher"])
        .arg(format!("https://api.github.com/{path}"))
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("curl.exe did not start: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        // 403 and 429 are GitHub's limit on questions without an account.
        return Err(if why.contains("403") || why.contains("429") {
            "GitHub is answering no more questions from this address for now; try again in an hour".to_owned()
        } else if why.contains("404") {
            "nothing published there yet".to_owned()
        } else {
            format!("GitHub did not answer: {why}")
        });
    }
    String::from_utf8(out.stdout).map_err(|_| "GitHub's answer could not be read".to_owned())
}

/// The newest release of `repository` (`owner/name`) that is not a pre-release.
pub fn latest(repository: &str) -> Result<Release, String> {
    if !named(repository) {
        return Err(format!("{repository} is not a repository's name"));
    }
    let answer = ask(&format!("repos/{repository}/releases/latest"))?;
    Json::parse(&answer).as_ref().and_then(Release::read).ok_or_else(|| "GitHub's answer could not be read".to_owned())
}

/// The last `count` releases of `repository`, the newest first, pre-releases too.
pub fn releases(repository: &str, count: u32) -> Result<Vec<Release>, String> {
    if !named(repository) {
        return Err(format!("{repository} is not a repository's name"));
    }
    let answer = ask(&format!("repos/{repository}/releases?per_page={}", count.clamp(1, 100)))?;
    let json = Json::parse(&answer).ok_or("GitHub's answer could not be read")?;
    Ok(json.list().iter().filter_map(Release::read).collect())
}

/// The numbers of a version as a tag writes it (`v1.2.3`, `1.2`, `v2026.12.11.02`, `v1.2.0-beta.1`):
/// its numbers, and whether text follows them (a pre-release).
pub fn version(tag: &str) -> (Vec<u64>, bool) {
    let rest = tag.trim().trim_start_matches(['v', 'V']);
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    let numbers = rest[..end].split('.').filter_map(|n| n.parse().ok()).collect();
    (numbers, end < rest.len())
}

/// Whether the version `tag` names is later than `than`'s: by their numbers, a pre-release
/// before the release of the same numbers.
pub fn newer(tag: &str, than: &str) -> bool {
    let ((mut a, a_pre), (mut b, b_pre)) = (version(tag), version(than));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b || (a == b && b_pre && !a_pre)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(newer("v0.2.0", "v0.1.9"));
        assert!(newer("v0.10.0", "v0.9.0"));
        assert!(newer("v1.0", "0.9.9"));
        assert!(!newer("v0.1.0", "v0.1.0"));
        assert!(!newer("v0.1", "v0.1.0"));
        assert!(newer("v0.2.0", "v0.2.0-beta.1"), "a release after its own pre-release");
        assert!(!newer("v0.2.0-beta.1", "v0.2.0"));
        assert!(newer("v2026.12.11.02", "v2026.12.11.01"));
        assert_eq!(version("v1.2.3-rc1"), (vec![1, 2, 3], true));
    }

    #[test]
    fn only_a_repositorys_name_is_asked_about() {
        assert!(named("marquezinii/whiskey") && named("GPUOpen-LibrariesAndSDKs/FidelityFX-SDK"));
        for bad in ["", "whiskey", "a/b/c", "a/..", "a/b?x=1", "../etc", "a b/c", "a/"] {
            assert!(!named(bad), "{bad}");
        }
    }

    #[test]
    fn a_release_is_read_from_githubs_answer_and_kept() {
        let answer = r#"{"tag_name":"v0.2.0","name":"Whiskey 0.2.0","draft":false,"prerelease":false,
            "published_at":"2026-12-15T10:00:00Z","body":"notes","html_url":"https://github.com/o/r/releases/tag/v0.2.0",
            "assets":[{"name":"Whiskey-Setup-0.2.0.exe","size":100,"browser_download_url":"https://github.com/o/r/a.exe"},
                      {"name":"whiskey-v0.2.0-windows-x64.zip","size":200,"browser_download_url":"https://github.com/o/r/a.zip",
                       "digest":"sha256:9F86D081884C7D659A2FEAA0C55AD015A3BF4F1B2B0B822CD15D6C15B0F00A08"}]}"#;
        let release = Release::read(&Json::parse(answer).unwrap()).unwrap();
        assert_eq!((release.tag.as_str(), release.day.as_str(), release.assets.len()), ("v0.2.0", "2026-12-15", 2));
        assert_eq!(release.asset(|n| n.ends_with(".zip")).map(|a| a.size), Some(200));
        assert_eq!(release.assets[0].digest, "", "a file without a digest has none");
        assert_eq!(release.assets[1].digest, "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08");
        assert_eq!(Release::read(&release.write()), Some(release));
        assert_eq!(Release::read(&Json::parse(r#"{"tag_name":"v1","draft":true}"#).unwrap()), None, "a draft is not a release");
    }
}
