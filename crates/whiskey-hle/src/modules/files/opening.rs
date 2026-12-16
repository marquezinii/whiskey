//! A game file that Windows will not let the title open for a moment.
//!
//! An antivirus that checks a file as it is opened, or a backup or sync tool, can hold a file
//! of the game so that opening it to read fails for a moment: a sharing or lock violation, or
//! access denied. The title takes that as the file's absence and goes on without it, and may
//! crash later where nothing says why. So an open of a file of the package (`G:`) to read
//! that fails so is tried again, every [`STEP`], for up to 3 s (`WHISKEY_FILE_RETRY_MS`; 0
//! tries once, as before). A file it still cannot open is said in the log with Windows' own
//! error, and in every crash report from then on; a file that is not there is said with its
//! path (the first [`MISSING_SAID`]). The title gets what the last try gave, with Windows'
//! error kept for it, as before; opens of other files and opens to write are left alone.
//!
//! Some refusals last: a folder opened as a file is always access denied, and so is a file
//! whose permissions forbid it, or one the title asks for alone while something else has it
//! open. A folder is not tried again at all; a path still refused when its time ran out is
//! tried once at every later open ([`GAVE_UP`]), so a refusal that lasts costs the wait once.
//!
//! The idea is Porto's (0.1.2, "A game file that cannot be opened"), written here anew from
//! its description: Porto publishes its binaries only. Porto ends the run at the start in
//! that case; here the title goes on as it did, and the crash report names the file.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

type Handle = *mut c_void;

const INVALID: isize = -1;

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_SHARING_VIOLATION: u32 = 32;
const ERROR_LOCK_VIOLATION: u32 = 33;

/// Between two tries.
const STEP: Duration = Duration::from_millis(50);

/// Missing files said at most.
const MISSING_SAID: u32 = 16;

/// An error that a program holding the file gives for a moment.
fn transient(error: u32) -> bool {
    matches!(error, ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_ACCESS_DENIED)
}

/// Whether an open that failed with `error` is worth another try: a [`transient`] error, but
/// not access denied on a folder (`is_dir`, asked only then), which never opens as a file.
fn worth_another_try(error: u32, is_dir: impl FnOnce() -> bool) -> bool {
    transient(error) && !(error == ERROR_ACCESS_DENIED && is_dir())
}

/// Whether the host's `path` (NUL-terminated) is a folder.
fn is_dir(path: *const u16) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, GetFileAttributesW, INVALID_FILE_ATTRIBUTES};
    // SAFETY: a NUL-terminated path, alive for the call.
    let attributes = unsafe { GetFileAttributesW(path) };
    attributes != INVALID_FILE_ATTRIBUTES && attributes & FILE_ATTRIBUTE_DIRECTORY != 0
}

/// The title's paths still refused when their time ran out: from then on tried once (module
/// comment). The first [`GAVE_UP_KEPT`].
static GAVE_UP: Mutex<Vec<Vec<u16>>> = Mutex::new(Vec::new());
const GAVE_UP_KEPT: usize = 64;

fn gave_up(title: &[u16]) -> bool {
    GAVE_UP.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p == title)
}

fn give_up(title: &[u16]) {
    let mut gave_up = GAVE_UP.lock().unwrap_or_else(|e| e.into_inner());
    if gave_up.len() < GAVE_UP_KEPT && !gave_up.iter().any(|p| p == title) {
        gave_up.push(title.to_vec());
    }
}

/// An open that only reads a file that is there (`OPEN_EXISTING`, no right to write).
fn read_only(access: u32, disposition: u32) -> bool {
    const OPEN_EXISTING: u32 = 3;
    // GENERIC_WRITE, GENERIC_ALL, FILE_WRITE_DATA, FILE_APPEND_DATA, FILE_WRITE_EA,
    // FILE_WRITE_ATTRIBUTES, DELETE.
    const WRITES: u32 = 0x4000_0000 | 0x1000_0000 | 0x2 | 0x4 | 0x10 | 0x100 | 0x1_0000;
    access & WRITES == 0 && disposition == OPEN_EXISTING
}

/// A path on the package's drive: `G:`, or `\\?\G:`, the title's own form of it.
fn on_package(path: &[u16]) -> bool {
    let verbatim = [u16::from(b'\\'), u16::from(b'\\'), u16::from(b'?'), u16::from(b'\\')];
    let rest = path.strip_prefix(&verbatim[..]).unwrap_or(path);
    matches!(rest, [g, colon, ..] if (*g == u16::from(b'G') || *g == u16::from(b'g')) && *colon == u16::from(b':'))
}

/// `WHISKEY_FILE_RETRY_MS`: how long a held game file is tried again (3000 by default).
fn budget() -> Duration {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    Duration::from_millis(*MS.get_or_init(|| {
        std::env::var("WHISKEY_FILE_RETRY_MS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(3000)
    }))
}

/// Opens with `open` (a handle, or Windows' error) and again, `step` apart, while it fails with
/// an error `again` says is worth another try and `budget` lasts: the last result, and the
/// tries made.
fn retrying<T>(
    budget: Duration,
    step: Duration,
    mut again: impl FnMut(u32) -> bool,
    mut open: impl FnMut() -> Result<T, u32>,
) -> (Result<T, u32>, u32) {
    let start = std::time::Instant::now();
    let mut tries = 1;
    loop {
        let result = open();
        match result {
            Err(e) if start.elapsed() + step <= budget && again(e) => {
                std::thread::sleep(step);
                tries += 1;
            }
            _ => return (result, tries),
        }
    }
}

/// The game files that could not be opened, for crash reports (the first 8).
static FAILED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The crash report's lines: the game files that could not be opened. Takes no lock that may
/// be held: a try.
fn crash_note() -> String {
    FAILED.try_lock().map_or(String::new(), |failed| {
        failed.iter().map(|f| format!("  a game file could not be opened earlier: {f}\n")).collect()
    })
}

/// The title's path, without its NUL.
fn title_path<'a>(path: *const u16) -> &'a [u16] {
    if path.is_null() {
        return &[];
    }
    // SAFETY: the title passes a NUL-terminated path, alive for the call.
    unsafe {
        let len = (0..).take_while(|&i| *path.add(i) != 0).count();
        std::slice::from_raw_parts(path, len)
    }
}

/// Opens the file the title names at `path` (`host`: the same on the host, NUL-terminated)
/// with `open` (the host's function), tried again while it is held if it is a file of the
/// package opened to read (module comment).
pub(super) fn open(
    path: *const u16,
    host: *const u16,
    access: u32,
    disposition: u32,
    open: impl FnMut() -> Handle,
) -> Handle {
    let title = title_path(path);
    open_named(title, host, access, disposition, open)
}

/// [`open`] for a narrow title path (`CreateFileA`), as bytes without their NUL.
pub(super) fn open_narrow(
    path: &[u8],
    host: *const u16,
    access: u32,
    disposition: u32,
    open: impl FnMut() -> Handle,
) -> Handle {
    let title: Vec<u16> = path.iter().map(|&b| u16::from(b)).collect();
    open_named(&title, host, access, disposition, open)
}

fn open_named(title: &[u16], host: *const u16, access: u32, disposition: u32, mut open: impl FnMut() -> Handle) -> Handle {
    if !on_package(title) || !read_only(access, disposition) {
        return open();
    }
    let once = || {
        let handle = open();
        if handle as isize == INVALID {
            // SAFETY: a plain query, right after the call that set it.
            Err(unsafe { windows_sys::Win32::Foundation::GetLastError() })
        } else {
            Ok(handle)
        }
    };
    // A path given up on is tried once.
    let given_up = gave_up(title);
    let budget = if given_up { Duration::ZERO } else { budget() };
    let (result, tries) = retrying(budget, STEP, |e| worth_another_try(e, || is_dir(host)), once);
    let name = || String::from_utf16_lossy(title);
    match result {
        Ok(handle) => {
            if tries > 1 {
                tracing::info!(path = name(), tries, "game file: opened after Windows refused it for a moment");
            }
            handle
        }
        Err(error) => {
            let text = std::io::Error::from_raw_os_error(error as i32);
            // A refusal of a folder, and one already said, are not said (again).
            if worth_another_try(error, || is_dir(host)) && !given_up {
                give_up(title);
                tracing::error!(
                    path = name(),
                    tries,
                    %text,
                    "game file: Windows does not let it be opened (an antivirus or another program may hold it); \
                     the game goes on without it and may fail later"
                );
                let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
                if failed.is_empty() {
                    whiskey_loader::add_crash_note(crash_note);
                }
                if failed.len() < 8 {
                    failed.push(format!("{} ({text})", name()));
                }
            } else if matches!(error, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
                static SAID: AtomicU32 = AtomicU32::new(0);
                if SAID.fetch_add(1, Ordering::Relaxed) < MISSING_SAID {
                    tracing::warn!(path = name(), "game file: not there (the first {MISSING_SAID} are said)");
                }
            }
            // The log may have changed the thread's error: the title reads the open's.
            // SAFETY: a plain call.
            unsafe { windows_sys::Win32::Foundation::SetLastError(error) };
            INVALID as Handle
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Duration, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_SHARING_VIOLATION, GAVE_UP, GAVE_UP_KEPT, give_up,
        gave_up, is_dir, on_package, read_only, retrying, transient, worth_another_try,
    };

    use std::os::windows::ffi::OsStrExt as _;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_folder_refused_is_not_tried_again() {
        assert!(!worth_another_try(ERROR_ACCESS_DENIED, || true));
        assert!(worth_another_try(ERROR_ACCESS_DENIED, || false));
        assert!(worth_another_try(ERROR_SHARING_VIOLATION, || true), "only access denied is a folder's");
        assert!(!worth_another_try(ERROR_FILE_NOT_FOUND, || false));
        let temp: Vec<u16> = std::env::temp_dir().as_os_str().encode_wide().chain([0]).collect();
        assert!(is_dir(temp.as_ptr()));
        let missing: Vec<u16> = std::env::temp_dir().join("whiskey-no-such-file").as_os_str().encode_wide().chain([0]).collect();
        assert!(!is_dir(missing.as_ptr()));
    }

    #[test]
    fn a_file_that_failed_past_the_budget_is_tried_once_after() {
        let held = wide(r"G:\test\held for good.bin");
        assert!(!gave_up(&held));
        give_up(&held);
        give_up(&held);
        assert!(gave_up(&held));
        assert!(!gave_up(&wide(r"G:\test\another.bin")));
        for i in 0..2 * GAVE_UP_KEPT {
            give_up(&wide(&format!(r"G:\test\{i}.bin")));
        }
        let kept = GAVE_UP.lock().unwrap();
        assert_eq!(kept.len(), GAVE_UP_KEPT);
        assert_eq!(kept.iter().filter(|p| **p == held).count(), 1);
    }

    #[test]
    fn only_files_of_the_package_are_tried_again() {
        assert!(on_package(&wide(r"G:\data\archive.rpf")));
        assert!(on_package(&wide(r"\\?\g:\data")));
        assert!(!on_package(&wide(r"T:\temp.bin")));
        assert!(!on_package(&wide(r"C:\Games\G:\x")));
        assert!(!on_package(&wide("G")));
    }

    #[test]
    fn only_opens_that_read_a_file_that_is_there_are_tried_again() {
        const GENERIC_READ: u32 = 0x8000_0000;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        assert!(read_only(GENERIC_READ, 3));
        assert!(!read_only(GENERIC_READ | GENERIC_WRITE, 3));
        assert!(!read_only(GENERIC_READ, 2), "CREATE_ALWAYS makes the file");
        assert!(!read_only(0x1_0000, 3), "DELETE");
    }

    #[test]
    fn a_file_held_for_a_moment_opens_on_a_later_try() {
        let mut calls = 0;
        let (result, tries) = retrying(Duration::from_millis(500), Duration::from_millis(1), transient, || {
            calls += 1;
            if calls < 4 { Err(32) } else { Ok(7) }
        });
        assert_eq!(result, Ok(7));
        assert_eq!(tries, 4);
    }

    #[test]
    fn a_file_held_past_the_budget_gives_windows_error() {
        let start = std::time::Instant::now();
        let (result, tries) = retrying(Duration::from_millis(40), Duration::from_millis(5), transient, || Err::<u32, u32>(33));
        assert_eq!(result, Err(33));
        assert!(tries > 1);
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn a_missing_file_is_not_tried_again() {
        let mut calls = 0;
        let (result, tries) = retrying(Duration::from_millis(500), Duration::from_millis(1), transient, || {
            calls += 1;
            Err::<u32, u32>(2)
        });
        assert_eq!((result, tries, calls), (Err(2), 1, 1));
    }

    #[test]
    fn no_budget_tries_once() {
        let (result, tries) = retrying(Duration::ZERO, Duration::from_millis(50), transient, || Err::<u32, u32>(32));
        assert_eq!((result, tries), (Err(32), 1));
    }
}
