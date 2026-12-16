//! A light check of this install, at the launcher's start, when the game ends and before each
//! PLAY: what would stop the game or make it start badly, each with what to do. Only files,
//! folders and this PC's sizes are looked at, in a moment; nothing is changed but a file made and
//! removed in `logs\` to see that the folder can be written.

use crate::play::Layout;
use crate::system::Pc;
use std::path::Path;

/// What the layer cannot start without, in `bin\`: the Agility SDK's runtime, SDL (pads, the
/// window's input) and the C++ runtime it was built with.
const NEEDED: [&str; 5] =
    ["D3D12\\D3D12Core.dll", "SDL3.dll", "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// Free space under which the caches may not fit: a first start's translated shaders and
/// pipelines took about 1 GB, and the streamed files' cache grows with play (2.4 GB after a few
/// days of one PC's play).
const LEAST_FREE_GB: u64 = 8;

/// One thing found: whether the game cannot start with it, and what it is and what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub blocking: bool,
    pub text: String,
}

fn problem(blocking: bool, text: String) -> Problem {
    Problem { blocking, text }
}

/// The problems of this install `l` on this PC (`pc`, when known), the blocking ones first.
pub fn run(l: &Layout, pc: Option<&Pc>) -> Vec<Problem> {
    let mut found = Vec::new();
    // In the launcher's language, as every text it shows.
    let pt = crate::lang::now() == crate::lang::Lang::Portuguese;
    let said = |en: String, pt_text: String| if pt { pt_text } else { en };
    if !has_avx2() {
        found.push(problem(
            true,
            said(
                "This processor lacks AVX2, which the layer is built for (Intel since 2013, AMD since Ryzen): it cannot run here.".to_owned(),
                "Este processador não tem AVX2, para o qual a camada é feita (Intel desde 2013, AMD desde o Ryzen): ela não roda aqui.".to_owned(),
            ),
        ));
    }
    for file in NEEDED {
        if !l.bin.join(file).is_file() {
            found.push(problem(
                true,
                said(
                    format!("bin\\{file} is missing: unpack the whole package again (an antivirus may have taken it)."),
                    format!("bin\\{file} está faltando: descompacte o pacote inteiro de novo (um antivírus pode tê-lo levado)."),
                ),
            ));
        }
    }
    if let Err(e) = writable(&l.logs()) {
        found.push(problem(
            true,
            said(
                format!("Whiskey's folder cannot be written ({e}): move it out of Program Files, to a folder of yours."),
                format!("A pasta do Whiskey não pode ser gravada ({e}): tire-a de Arquivos de Programas e ponha numa pasta sua."),
            ),
        ));
    }
    if let Some(gb) = free_gb(&l.here)
        && gb < LEAST_FREE_GB
    {
        found.push(problem(
            false,
            said(
                format!("Only {gb} GB free on this drive: the game's caches grow to several GB; keep {LEAST_FREE_GB} GB free."),
                format!("Só {gb} GB livres neste disco: os caches do jogo crescem até vários GB; deixe {LEAST_FREE_GB} GB livres."),
            ),
        ));
    }
    if let Some(pc) = pc {
        // A card sold as 8 GB shows about 8,000 MB of its own, a PC sold with 16 GB about 15,500 MB.
        if pc.vram_mb > 0 && pc.vram_mb < 7 * 1024 {
            let gb = pc.vram_mb as f64 / 1024.0;
            found.push(problem(
                false,
                said(
                    format!("The graphics card has {gb:.0} GB of its own: the game needs 8 GB."),
                    format!("A placa de vídeo tem {gb:.0} GB de memória própria: o jogo precisa de 8 GB."),
                ),
            ));
        }
        if pc.ram_mb > 0 && pc.ram_mb < 15 * 1024 {
            let gb = pc.ram_mb as f64 / 1024.0;
            found.push(problem(
                false,
                said(
                    format!("This PC has {gb:.0} GB of RAM: the game needs 16 GB. Close other programs."),
                    format!("Este PC tem {gb:.0} GB de RAM: o jogo precisa de 16 GB. Feche os outros programas."),
                ),
            ));
        }
    }
    found.sort_by_key(|p| !p.blocking);
    found
}

/// Whether the processor has AVX2: the layer is built for x86-64-v3, and would stop at its
/// first such instruction without it.
fn has_avx2() -> bool {
    use windows_sys::Win32::System::Threading::{IsProcessorFeaturePresent, PF_AVX2_INSTRUCTIONS_AVAILABLE};
    // SAFETY: a plain query.
    unsafe { IsProcessorFeaturePresent(PF_AVX2_INSTRUCTIONS_AVAILABLE) != 0 }
}

/// Whether a file can be made and removed in `dir` (made if missing).
fn writable(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let probe = dir.join(".write-check");
    std::fs::write(&probe, b"")?;
    std::fs::remove_file(&probe)
}

/// The free space of the drive holding `dir`, in GB.
fn free_gb(dir: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: a NUL-terminated string and a number the call fills; the other outputs not asked.
    let read = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (read != 0).then_some(free >> 30)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("launcher-check-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin").join("whiskey.exe"), b"").unwrap();
        dir
    }

    #[test]
    fn a_missing_file_blocks_and_comes_first() {
        let here = scratch("missing");
        let l = Layout::find(&here).unwrap();
        let small = Pc { card: "card".to_owned(), vram_mb: 4096, ram_mb: 32 * 1024, nvidia: true, amd: false, driver: String::new() };
        let found = run(&l, Some(&small));
        assert_eq!(found.iter().filter(|p| p.blocking).count(), NEEDED.len());
        assert!(found[0].blocking && !found.last().unwrap().blocking, "{found:?}");
        assert!(found.iter().any(|p| p.text.contains("4 GB of its own")));
        let _ = std::fs::remove_dir_all(&here);
    }

    #[test]
    fn a_whole_install_on_a_good_pc_has_nothing() {
        let here = scratch("whole");
        for file in NEEDED {
            let path = here.join("bin").join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        let l = Layout::find(&here).unwrap();
        let good = Pc { card: "card".to_owned(), vram_mb: 8188, ram_mb: 15_800, nvidia: true, amd: false, driver: String::new() };
        let found: Vec<Problem> = run(&l, Some(&good)).into_iter().filter(|p| !p.text.contains("free on this drive")).collect();
        assert_eq!(found, []);
        assert!(!here.join("logs").join(".write-check").exists());
        let _ = std::fs::remove_dir_all(&here);
    }
}
