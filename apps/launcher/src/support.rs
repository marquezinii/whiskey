//! A support bundle: what someone helping needs to see, in one zip the user can attach to a
//! report. The last run's log, the options, this PC's parts and the launcher's version, with the
//! Windows user name and the PC's name taken out of every line. Nothing of the game and no save
//! is in it, and nothing is sent anywhere: the folder is opened for the user to do that.

use crate::libraries::system_tool;
use crate::play::Layout;
use crate::system::Pc;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// No console window for the tool (`CREATE_NO_WINDOW`).
const NO_WINDOW: u32 = 0x0800_0000;

/// The most of a log that is kept: its end, where a failure is.
const LOG_BYTES: usize = 4 << 20;

/// `text` without the user's and the PC's names (as `names` gives them, any case).
pub fn redact(text: &str, names: &[(String, &str)]) -> String {
    let mut out = text.to_owned();
    for (name, with) in names {
        if name.len() < 3 {
            continue;
        }
        let (lower, find) = (out.to_lowercase(), name.to_lowercase());
        if lower.len() != out.len() {
            // A case change that moved the bytes: only the name as written is replaced.
            out = out.replace(name.as_str(), with);
            continue;
        }
        let mut next = String::with_capacity(out.len());
        let mut from = 0;
        while let Some(at) = lower[from..].find(&find) {
            next.push_str(&out[from..from + at]);
            next.push_str(with);
            from += at + find.len();
        }
        next.push_str(&out[from..]);
        out = next;
    }
    out
}

/// The names taken out: the Windows user's and this PC's.
fn names() -> Vec<(String, &'static str)> {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    vec![(var("USERNAME"), "<user>"), (var("COMPUTERNAME"), "<pc>")]
}

/// Makes the bundle in `support\` beside the launcher, stamped `stamp`: the zip's path.
pub fn make(l: &Layout, pc: Option<&Pc>, version: &str, checks: &[String], stamp: &str) -> Result<PathBuf, String> {
    let names = names();
    let dir = l.here.join("support");
    let stage = dir.join(format!("whiskey-support-{stamp}"));
    std::fs::create_dir_all(&stage).map_err(|e| format!("{} could not be made: {e}", stage.display()))?;
    let write = |name: &str, text: &str| {
        std::fs::write(stage.join(name), redact(text, &names)).map_err(|e| format!("{name} could not be written: {e}"))
    };
    let mut about = format!("Whiskey {version}\n");
    if let Some(pc) = pc {
        about.push_str(&format!(
            "graphics card: {}\nvideo memory: {} MB\nRAM: {} MB\ndriver: {}\n",
            pc.card, pc.vram_mb, pc.ram_mb, pc.driver
        ));
    }
    about.push_str(&format!("install folder: {}\n", l.here.display()));
    about.push_str("\nchecks:\n");
    about.push_str(&if checks.is_empty() { "  no problem found\n".to_owned() } else { checks.iter().map(|c| format!("  {c}\n")).collect() });
    write("about.txt", &about)?;
    for (file, name) in [(l.options(), "options.ini"), (l.bindings(), "bindings.ini")] {
        if let Ok(text) = std::fs::read_to_string(&file) {
            write(name, &text)?;
        }
    }
    for name in ["play.log", "play-driver-crash.log"] {
        if let Ok(bytes) = std::fs::read(l.logs().join(name)) {
            let end = &bytes[bytes.len().saturating_sub(LOG_BYTES)..];
            write(name, &String::from_utf8_lossy(end))?;
        }
    }
    // The layer keeps its crash log and its record of failures (numbers only: what was sent to
    // the card last) in the title's folder of the data, not in logs.
    for title in std::fs::read_dir(l.data()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        for name in ["crashes.log", "failure-record.txt"] {
            if let Ok(bytes) = std::fs::read(title.join(name)) {
                let end = &bytes[bytes.len().saturating_sub(LOG_BYTES)..];
                write(name, &String::from_utf8_lossy(end))?;
            }
        }
    }
    let zip = dir.join(format!("whiskey-support-{stamp}.zip"));
    let status = Command::new(system_tool("tar.exe"))
        .args(["-a", "-c", "-f"])
        .arg(&zip)
        .arg("-C")
        .arg(&stage)
        .arg(".")
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("tar.exe did not start: {e}"))?;
    let _ = std::fs::remove_dir_all(&stage);
    if !status.success() || !zip.is_file() {
        return Err("the bundle could not be packed".to_owned());
    }
    Ok(zip)
}

/// Shows `file` selected in its folder, in Explorer.
pub fn reveal(file: &Path) {
    let _ = Command::new(system_tool("..\\explorer.exe")).arg(format!("/select,{}", file.display())).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_taken_out_whatever_their_case() {
        let names = vec![("Felipe".to_owned(), "<user>"), ("DESKTOP-AB12".to_owned(), "<pc>"), ("ab".to_owned(), "<short>")];
        let text = "C:\\Users\\felipe\\Games on desktop-ab12, FELIPE's; cab";
        assert_eq!(redact(text, &names), "C:\\Users\\<user>\\Games on <pc>, <user>'s; cab");
        assert_eq!(redact("nothing here", &names), "nothing here");
    }
}
