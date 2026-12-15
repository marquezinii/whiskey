use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};

use crate::Converter;

/// The layout of an entry ([`seal`]); part of every key, so an entry of
/// another layout is never read as this one.
const LAYOUT: &[u8] = b"entry: output, tag, BLAKE3 of the output (16 bytes)";

/// After the output: [`TAG`], then the first 16 bytes of the output's BLAKE3.
const TAG: &[u8; 4] = b"WKC2";
const TRAILER: usize = TAG.len() + 16;

/// Identifies one conversion result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(blake3::Hash);

impl CacheKey {
    pub fn new(converter: &dyn Converter, input: &[u8]) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(LAYOUT);
        h.update(&[0]);
        h.update(converter.id().as_bytes());
        h.update(&[0]);
        h.update(&converter.version().to_le_bytes());
        h.update(input);
        CacheKey(h.finalize())
    }

    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }
}

/// What [`Cache::get_or_convert`] gives: the output, whether it was read
/// from the cache, and whether it is in the cache now.
#[derive(Debug)]
pub struct Fetched {
    pub output: Vec<u8>,
    pub hit: bool,
    pub kept: bool,
}

/// Content-addressed store under the user's cache directory.
///
/// An entry is written whole to a name of its own and renamed to its key's:
/// a reader never sees one half written. What it cannot see is whether the
/// disk kept all of it: a PC that lost power after the rename can leave the
/// name with zeros or less behind it, so every entry carries the hash of its
/// output and one that does not match is taken as absent, and converted
/// again. A disk that is full or will not take the write leaves the
/// output unkept and still given (it used to be an error, which made a
/// shader that translates count as one that does not, its draws dropped).
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// Opens (creating) a cache at `root`. Refuses locations inside the repo.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        whiskey_core::ensure_outside_repo(&root)?;
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        Ok(Cache { root })
    }

    pub fn path_for(&self, key: &CacheKey) -> PathBuf {
        let hex = key.to_hex();
        self.root.join(&hex[..2]).join(&hex[2..])
    }

    /// The output for `input`: read from the cache, else converted and kept
    /// when the disk takes it. An error only when the conversion fails.
    pub fn get_or_convert(&self, converter: &dyn Converter, input: &[u8]) -> Result<Fetched> {
        let looking = whiskey_tracy::zone!("cache: look up");
        let key = CacheKey::new(converter, input);
        let path = self.path_for(&key);
        let found = std::fs::read(&path);
        drop(looking);
        match found {
            Ok(entry) => match unseal(&entry) {
                Some(output) => {
                    tracing::trace!(converter = converter.id(), key = %key.to_hex(), "cache: hit");
                    return Ok(Fetched {
                        output: output.to_vec(),
                        hit: true,
                        kept: true,
                    });
                }
                None => {
                    tracing::debug!(path = %path.display(), "cache: an entry does not match its hash, converted again");
                    let _ = std::fs::remove_file(&path);
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::debug!(path = %path.display(), error = %e, "cache: an entry not read, converted again")
            }
        }
        let output = converter
            .convert(input)
            .with_context(|| format!("converter {} v{}", converter.id(), converter.version()))?;
        let _zone = whiskey_tracy::zone!("cache: write");
        let kept = match store(&path, &seal(&output)) {
            Ok(()) => true,
            Err(e) => {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Ordering::Relaxed) {
                    tracing::warn!(
                        path = %path.display(),
                        error = %e,
                        "cache: an entry was not written (is the drive full?); what is not kept is converted again next time"
                    );
                }
                false
            }
        };
        Ok(Fetched {
            output,
            hit: false,
            kept,
        })
    }

    /// Drops the entry for `input`, which its reader found unusable.
    pub fn forget(&self, converter: &dyn Converter, input: &[u8]) {
        let _ = std::fs::remove_file(self.path_for(&CacheKey::new(converter, input)));
    }
}

/// `output` behind its trailer.
fn seal(output: &[u8]) -> Vec<u8> {
    let mut entry = Vec::with_capacity(output.len() + TRAILER);
    entry.extend_from_slice(output);
    entry.extend_from_slice(TAG);
    entry.extend_from_slice(&blake3::hash(output).as_bytes()[..16]);
    entry
}

/// The output an entry holds, if its trailer is whole and its hash matches.
fn unseal(entry: &[u8]) -> Option<&[u8]> {
    let (output, trailer) = entry.split_at_checked(entry.len().checked_sub(TRAILER)?)?;
    (trailer[..TAG.len()] == *TAG && trailer[TAG.len()..] == blake3::hash(output).as_bytes()[..16])
        .then_some(output)
}

/// Writes `entry` to `path`: to a name of its own beside it, renamed over
/// it when whole.
fn store(path: &Path, entry: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().expect("hashed path has a parent");
    std::fs::create_dir_all(dir)?;
    let tmp = tempfile_in(dir);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut file| file.write_all(entry))
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn tempfile_in(dir: &Path) -> PathBuf {
    use std::sync::atomic::AtomicU64;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".tmp-{}-{n}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Upper(std::sync::atomic::AtomicU32);

    impl Converter for Upper {
        fn id(&self) -> &'static str {
            "test.upper"
        }
        fn version(&self) -> u32 {
            1
        }
        fn convert(&self, input: &[u8]) -> Result<Vec<u8>> {
            self.0.fetch_add(1, Ordering::Relaxed);
            anyhow::ensure!(input != b"bad", "does not convert");
            Ok(input.to_ascii_uppercase())
        }
    }

    /// A cache in a folder of its own under the system's temporary folder.
    fn cache(name: &str) -> (Cache, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("whiskey-cache-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        (Cache::open(&root).unwrap(), root)
    }

    #[test]
    fn an_entry_is_converted_once_and_read_after() {
        let (cache, root) = cache("once");
        let upper = Upper(0.into());
        let first = cache.get_or_convert(&upper, b"abc").unwrap();
        assert_eq!(
            (first.output.as_slice(), first.hit, first.kept),
            (&b"ABC"[..], false, true)
        );
        let second = cache.get_or_convert(&upper, b"abc").unwrap();
        assert_eq!((second.output.as_slice(), second.hit), (&b"ABC"[..], true));
        assert_eq!(upper.0.load(Ordering::Relaxed), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_torn_entry_is_converted_again() {
        let (cache, root) = cache("torn");
        let upper = Upper(0.into());
        cache.get_or_convert(&upper, b"abc").unwrap();
        let path = cache.path_for(&CacheKey::new(&upper, b"abc"));
        // What a power loss can leave: the name, with zeros behind it.
        let len = std::fs::metadata(&path).unwrap().len() as usize;
        std::fs::write(&path, vec![0u8; len]).unwrap();
        let again = cache.get_or_convert(&upper, b"abc").unwrap();
        assert_eq!((again.output.as_slice(), again.hit), (&b"ABC"[..], false));
        std::fs::write(&path, b"AB").unwrap();
        assert!(
            !cache.get_or_convert(&upper, b"abc").unwrap().hit,
            "a short entry is no entry"
        );
        assert!(
            cache.get_or_convert(&upper, b"abc").unwrap().hit,
            "and is written whole again"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_entry_the_disk_does_not_take_is_still_given() {
        let (cache, root) = cache("full");
        let upper = Upper(0.into());
        // A file where the entry's folder would go: the write fails, as on a full drive.
        let path = cache.path_for(&CacheKey::new(&upper, b"abc"));
        std::fs::write(path.parent().unwrap(), b"in the way").unwrap();
        let fetched = cache.get_or_convert(&upper, b"abc").unwrap();
        assert_eq!(
            (fetched.output.as_slice(), fetched.hit, fetched.kept),
            (&b"ABC"[..], false, false)
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_a_failed_conversion_is_an_error() {
        let (cache, root) = cache("bad");
        let upper = Upper(0.into());
        assert!(cache.get_or_convert(&upper, b"bad").is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
