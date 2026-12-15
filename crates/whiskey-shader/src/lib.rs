//! Xbox Series shaders to host shaders.
//!
//! An Xbox Series shader is a standard DXBC container ([`dxbc`]). Its `DXIL`
//! part ([`dxil`]) may carry Xbox additions around the LLVM bitcode: an
//! `XDAT` table before it indexing blobs after it, among them `xbop`
//! (compiler options) and the zlib-compressed GFX10 code. The bitcode may use
//! console-only intrinsics, so the GFX10 code is translated in general.

pub mod bvh;
pub mod dxbc;
pub mod dxil;
pub mod emit;
pub mod gfx10;
pub mod io;
pub mod ir;
pub mod native;
pub mod resource;
pub mod spill;
pub mod structure;

pub use dxbc::{Container, FourCC, Part};
pub use dxil::{DxilProgram, ShaderKind, XboxExtras};
pub use native::{
    HwStage, NativeProgram, ResourceType, RootParam, RootType, UsedResource, native_programs,
};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ShaderError {
    #[error("not a DXBC container")]
    NotDxbc,
    #[error("malformed shader: {0}")]
    Malformed(&'static str),
    #[error("GFX10 code at {offset:#x}: {reason}")]
    Isa { offset: usize, reason: &'static str },
    /// Valid code the translator cannot handle yet: an opcode name or a construct.
    #[error("GFX10 code at {offset:#x}: {what} is not supported")]
    Unsupported { offset: usize, what: &'static str },
}

/// Runs `f` with this thread's `flag` at `value`, and puts back what it held after, also
/// when `f` unwinds: the layer takes a panic in a translation as a translation that failed
/// (`whiskey-gpu` `pipeline`), and the thread goes on to translate other programs, which must
/// not find a switch of the one that panicked still set.
pub(crate) fn with_flag<T: Copy + 'static, R>(
    flag: &'static std::thread::LocalKey<std::cell::Cell<T>>,
    value: T,
    f: impl FnOnce() -> R,
) -> R {
    struct Back<T: Copy + 'static>(&'static std::thread::LocalKey<std::cell::Cell<T>>, T);
    impl<T: Copy + 'static> Drop for Back<T> {
        fn drop(&mut self) {
            self.0.set(self.1);
        }
    }
    let _back = Back(flag, flag.replace(value));
    f()
}

#[cfg(test)]
mod flag_tests {
    std::thread_local! {
        static FLAG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[test]
    fn a_switch_set_for_a_translation_is_put_back_when_it_panics() {
        let caught = std::panic::catch_unwind(|| {
            super::with_flag(&FLAG, true, || {
                assert!(FLAG.get());
                panic!("a translation that panics");
            })
        });
        assert!(caught.is_err());
        assert!(!FLAG.get());
        assert!(super::with_flag(&FLAG, true, || FLAG.get()));
        assert!(!FLAG.get());
    }
}

/// The translator's own sources, by which translations kept on disk tell
/// whether this translator made them (`whiskey-gpu` `shader_cache`): a
/// rebuild that changed no file here keeps them (the fork whiskey-amd,
/// 4436f8f1). Every source file of the crate but the data files of the
/// rules by hash (`emit/by_hash/*.rs` and `emit/sites/table.rs`, the
/// tables read by the code of `emit::by_hash` and `emit::sites`): each
/// translation is kept by what of them applies to its program instead
/// ([`emit::rules_for`]).
pub fn sources() -> &'static [&'static str] {
    &[
        include_str!("bvh.rs"),
        include_str!("dxbc.rs"),
        include_str!("dxil.rs"),
        include_str!("emit/alike.rs"),
        include_str!("emit/bitcode.rs"),
        include_str!("emit/bitcode/opt.rs"),
        include_str!("emit/bitcode/pairs.rs"),
        include_str!("emit/by_hash.rs"),
        include_str!("emit/container.rs"),
        include_str!("emit/counted.rs"),
        include_str!("emit/halves.rs"),
        include_str!("emit/host.rs"),
        include_str!("emit/intersect.rs"),
        include_str!("emit/lower.rs"),
        include_str!("emit/made.rs"),
        include_str!("emit/mod.rs"),
        include_str!("emit/own_bits.rs"),
        include_str!("emit/rect.rs"),
        include_str!("emit/rayquery.rs"),
        include_str!("emit/sampler.rs"),
        include_str!("emit/shader.rs"),
        include_str!("emit/sites.rs"),
        include_str!("emit/threading.rs"),
        include_str!("emit/validator.rs"),
        include_str!("emit/wave.rs"),
        include_str!("gfx10/fields.rs"),
        include_str!("gfx10/mod.rs"),
        include_str!("gfx10/opcodes.rs"),
        include_str!("gfx10/sp3.rs"),
        include_str!("io.rs"),
        include_str!("ir.rs"),
        include_str!("lib.rs"),
        include_str!("native.rs"),
        include_str!("resource.rs"),
        include_str!("spill.rs"),
        include_str!("structure.rs"),
    ]
}

/// The switches the translation of a shader reads (`WHISKEY_...`): part of
/// what a kept translation was made with, set or not ([`switch_key`]).
pub const SWITCHES: &[&str] = &[
    "WHISKEY_FAST_MATH",
    "WHISKEY_LIMIT_EXITS",
    "WHISKEY_LOOP_REPORT",
    "WHISKEY_MESH_EDGE_FLAGS",
    "WHISKEY_SHADER_LOOP_LIMIT",
    "WHISKEY_SHADER_OPT",
];

/// Switches the translation reads that are off unless set to the value
/// beside them, with which they are on: part of what a kept translation was
/// made with only when on ([`switch_key`]), so that off (unset, as nearly
/// every player leaves them, or set to anything else) they leave the key as
/// it would be without them.
pub const OPT_IN_SWITCHES: &[(&str, &str)] = &[("WHISKEY_CLAMP_HDR", "1"), ("WHISKEY_DESCRIPTOR_JOINS", "0")];

/// Whether the switch `name` of [`OPT_IN_SWITCHES`] is on with `value`.
pub(crate) fn opt_in_on(name: &str, value: Option<&std::ffi::OsStr>) -> bool {
    OPT_IN_SWITCHES.iter().any(|&(n, on)| n == name && value.is_some_and(|v| v == on))
}

/// The switches' part of a kept translation's key (`whiskey-gpu`
/// `shader_cache::build`), `value` giving each one's value (`None` unset):
/// `name=value` and a zero byte for each of [`SWITCHES`], set or not, then
/// the same for each of [`OPT_IN_SWITCHES`] that is on, and nothing for
/// one that is off.
pub fn switch_key(value: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<u8> {
    let mut key = Vec::new();
    let mut put = |name: &str, value: Option<std::ffi::OsString>| {
        key.extend_from_slice(name.as_bytes());
        key.push(b'=');
        if let Some(value) = value {
            key.extend_from_slice(value.as_encoded_bytes());
        }
        key.push(0);
    };
    for name in SWITCHES {
        put(name, value(name));
    }
    for &(name, _) in OPT_IN_SWITCHES {
        let v = value(name);
        if opt_in_on(name, v.as_deref()) {
            put(name, v);
        }
    }
    key
}

#[cfg(test)]
mod tests {
    //! The kept translations' key is [`sources`], [`SWITCHES`] and the
    //! [`OPT_IN_SWITCHES`] that are on ([`switch_key`]) and no
    //! version of the package (`whiskey-gpu` `shader_cache::build`): a file
    //! or a switch left out of them would let a changed translator serve
    //! what the old one made.

    use std::path::{Path, PathBuf};

    /// Every `.rs` file under `dir`, as a path from `src` with `/`.
    fn files(src: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(src, &path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let name = path.strip_prefix(src).unwrap().to_string_lossy().replace('\\', "/");
                out.push((name, path));
            }
        }
    }

    /// The data files of the rules by hash, each translation keyed by what
    /// of them applies to its program (`emit::rules_for`).
    fn rules_data(name: &str) -> bool {
        name.starts_with("emit/by_hash/") || name == "emit/sites/table.rs"
    }

    #[test]
    fn the_translators_sources_name_every_file_of_the_crate() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut all = Vec::new();
        files(&src, &src, &mut all);
        assert!(all.len() > 20, "the crate's files are found");
        let sources = super::sources();
        let missing: Vec<&str> = all
            .iter()
            .filter(|(name, _)| !rules_data(name))
            .filter(|(_, path)| {
                let text = std::fs::read_to_string(path).unwrap();
                !sources.iter().any(|s| *s == text)
            })
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(missing.is_empty(), "files not in `sources()`: {missing:?}");
    }

    #[test]
    fn every_switch_a_translation_reads_is_in_the_key() {
        // Read by the offline checks and the validator only, never by a translation.
        const NOT_TRANSLATION: &[&str] = &["WHISKEY_WARP", "WHISKEY_D3D12_DEBUG", "WHISKEY_DXIL"];
        let mut read = Vec::new();
        for source in super::sources() {
            let mut rest = *source;
            while let Some(at) = rest.find("\"WHISKEY_") {
                let name = &rest[at + 1..];
                let end = name.find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')).unwrap_or(name.len());
                // (this test's own search names no switch)
                if end > "WHISKEY_".len() {
                    read.push(&name[..end]);
                }
                rest = &name[end..];
            }
        }
        assert!(!read.is_empty());
        let unkeyed: Vec<&&str> = read
            .iter()
            .filter(|n| {
                !super::SWITCHES.contains(n)
                    && !super::OPT_IN_SWITCHES.iter().any(|o| o.0 == **n)
                    && !NOT_TRANSLATION.contains(n)
            })
            .collect();
        assert!(unkeyed.is_empty(), "switches read and not in `SWITCHES` or `OPT_IN_SWITCHES`: {unkeyed:?}");
        assert!(super::OPT_IN_SWITCHES.iter().all(|o| !super::SWITCHES.contains(&o.0)), "a switch in both lists");
    }

    #[test]
    fn an_opt_in_switch_that_is_off_adds_nothing_to_the_key() {
        // Every switch unset: the key of `SWITCHES` alone, byte for byte as it was before the
        // opt-in switches had a list of their own.
        let unset = super::switch_key(|_| None);
        let mut alone = Vec::new();
        for name in super::SWITCHES {
            alone.extend_from_slice(name.as_bytes());
            alone.extend_from_slice(b"=\0");
        }
        assert_eq!(unset, alone);
        for &(name, value) in super::OPT_IN_SWITCHES {
            // Off, unset or set to another value: nothing.
            for off in ["0", "1", "", "2", "on"].into_iter().filter(|&v| v != value) {
                assert_eq!(super::switch_key(|n| (n == name).then(|| off.into())), unset, "{name}={off}");
            }
            // On, it is keyed (after the others).
            let on = super::switch_key(|n| (n == name).then(|| value.into()));
            assert_ne!(on, unset, "{name}");
            assert!(on.starts_with(&unset), "{name}");
            assert!(super::opt_in_on(name, Some(std::ffi::OsStr::new(value))));
            assert!(!super::opt_in_on(name, None));
        }
        // A switch of `SWITCHES` is keyed set or not.
        let fast = super::switch_key(|n| (n == "WHISKEY_FAST_MATH").then(|| "1".into()));
        assert_ne!(fast, unset);
    }
}
