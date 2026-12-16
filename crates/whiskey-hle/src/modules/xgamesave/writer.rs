//! Saves on a hard disk: an update is written by a thread of its own.
//!
//! Each new version of a container is flushed file by file before one rename commits it
//! (`super::commit`). On a hard disk each flush waits for the platters, and the title, which
//! writes its autosave about once a minute and waits for it, stands still meanwhile: Porto's
//! notes give 0.2 to 0.35 s each time on a hard disk, and none on SSDs. So where Windows says
//! the saves' volume has a seek penalty (a rotational disk, `IOCTL_STORAGE_QUERY_PROPERTY`),
//! an update is checked on the title's thread as before (names, size, quota, room: what the
//! title is told comes from those checks), and then written by a thread of its own, in the
//! order the title submitted them, by the same steps: a new version written and flushed beside
//! the old one, then one rename, so that a crash leaves the old version or the new one, never
//! a mix. Every other call that touches the saves waits for those writes first
//! (`super::saves_lock`), so the title reads, lists and deletes what it last submitted; the
//! title's end waits for them too ([`flush`]). Porto answers such reads from memory instead;
//! here a call that touches the saves while a write is under way still waits for it, as every
//! call did before. On an SSD, a network drive or a volume that does not answer, nothing
//! changes.
//!
//! What the title is told is the checks' result. A write that fails afterwards on the thread
//! (a disk error, the disk filled meanwhile) can no longer be told to it: it is tried twice
//! more, a second apart, and if it still fails the container keeps its last committed version
//! and the log says so, as an error naming the container and Windows' error. Before, the title
//! was told, and its save was lost the same way.
//!
//! So it trades a little of running correctly (a failure the title is not told of, and the
//! moment between the answer and the write, when a crash loses what the title was told was
//! saved) for even frame times on one kind of disk, and is off unless asked:
//! `WHISKEY_SAVE_ASIDE=1` on a hard disk only, `=always` on every disk. The idea is Porto's
//! (0.1.1, "Saves on a hard disk"), written here anew from its description: Porto publishes
//! its binaries only.

use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// A write for the thread: `Ok` once the container has its new version, else what failed.
pub(super) type Job = Box<dyn FnMut() -> Result<(), String> + Send>;

/// Tries of a write that fails, and the pause between them.
const TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_secs(1);

/// Writes sent to the thread and not yet done.
static WAITING: Mutex<usize> = Mutex::new(0);
static DONE: Condvar = Condvar::new();

/// Whether an update to the saves under `root` is written by the thread (module comment):
/// decided at the first, said once. Never in unit tests, which choose for themselves
/// (`Update::submit_with`) whatever disk the test machine has.
pub(super) fn aside(root: &Path) -> bool {
    if cfg!(test) {
        return false;
    }
    static ASIDE: OnceLock<bool> = OnceLock::new();
    *ASIDE.get_or_init(|| {
        let switch = std::env::var("WHISKEY_SAVE_ASIDE").ok();
        let penalty = seek_penalty(root);
        let aside = writes_aside(switch.as_deref(), penalty);
        tracing::info!(
            seek_penalty = ?penalty,
            aside,
            "game saves: {} (WHISKEY_SAVE_ASIDE{})",
            if aside {
                "each update is checked at once and written by a thread of its own, in order"
            } else {
                "each update is written as the title submits it"
            },
            if switch.is_some() { ", set" } else { " unset; =1 writes aside on a hard disk" },
        );
        aside
    })
}

/// The decision of [`aside`]: never unless the switch asks (unset, blank or off); `always` on
/// every disk; on (`1`, `on`, `true`) where the volume has a seek penalty (`None`: it did not
/// say, and nothing changes).
fn writes_aside(switch: Option<&str>, seek_penalty: Option<bool>) -> bool {
    match switch.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") => false,
        Some("always") => true,
        Some(v) => whiskey_core::switch::switch_on(v) && seek_penalty == Some(true),
    }
}

/// Whether the volume `dir` lies on has a seek penalty, as its driver says; `None` when it
/// does not say (a mounted folder, a network share, a driver that does not answer).
fn seek_penalty(dir: &Path) -> Option<bool> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetVolumePathNameW, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    // winioctl.h: CTL_CODE(IOCTL_STORAGE_BASE, 0x500, METHOD_BUFFERED, FILE_ANY_ACCESS), and
    // StorageDeviceSeekPenaltyProperty with PropertyStandardQuery.
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const SEEK_PENALTY_PROPERTY: u32 = 7;
    #[repr(C)]
    struct Query {
        property: u32,
        query: u32,
        additional: [u8; 4],
    }
    #[repr(C)]
    #[derive(Default)]
    struct Descriptor {
        version: u32,
        size: u32,
        incurs_seek_penalty: u8,
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut volume = [0u16; 261];
    // SAFETY: a NUL-terminated path, and a buffer of the length given.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) } == 0 {
        return None;
    }
    let len = volume.iter().position(|&c| c == 0)?;
    let root = String::from_utf16_lossy(&volume[..len]);
    let letter = root.trim_end_matches('\\');
    if letter.len() != 2 || !letter.ends_with(':') {
        return None;
    }
    let device: Vec<u16> = format!(r"\\.\{letter}").encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name. The volume is opened with no access rights: the query
    // needs none, so no administrator either. The handle is closed below.
    let handle = unsafe {
        CreateFileW(
            device.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let query = Query { property: SEEK_PENALTY_PROPERTY, query: 0, additional: [0; 4] };
    let mut out = Descriptor::default();
    let mut returned = 0u32;
    // SAFETY: the volume's handle, a query and an answer of the sizes given, alive for the call.
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of::<Query>() as u32,
            (&raw mut out).cast(),
            size_of::<Descriptor>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    // SAFETY: the handle opened above.
    unsafe { CloseHandle(handle) };
    (ok != 0 && returned as usize >= size_of::<Descriptor>()).then_some(out.incurs_seek_penalty != 0)
}

/// The way to the thread, made at the first use; `None` if Windows would not make it.
fn sender() -> Option<&'static Mutex<Sender<Job>>> {
    static SEND: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    SEND.get_or_init(|| {
        let (send, take) = std::sync::mpsc::channel::<Job>();
        let writes = move || {
            while let Ok(job) = take.recv() {
                // A write that panics must still count as done, or every later call that
                // touches the saves would wait for it for ever.
                let run = std::panic::AssertUnwindSafe(|| run(job, TRIES, PAUSE));
                if std::panic::catch_unwind(run).is_err() {
                    tracing::error!("game save: an update written on its own thread panicked; the container keeps its last saved version");
                }
                let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
                *waiting = waiting.saturating_sub(1);
                DONE.notify_all();
            }
        };
        std::thread::Builder::new().name("whiskey-saves".into()).spawn(writes).ok().map(|_| Mutex::new(send))
    })
    .as_ref()
}

/// Whether the thread is there to take writes (made now if it was not).
pub(super) fn started() -> bool {
    sender().is_some()
}

/// Whether no write sent to the thread is still to be done.
pub(super) fn idle() -> bool {
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) == 0
}

/// Sends `job` to the thread; `Err(job)` if the thread is not there (the caller writes it
/// itself).
pub(super) fn send(job: Job) -> Result<(), Job> {
    let Some(send) = sender() else { return Err(job) };
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    let sent = send.lock().unwrap_or_else(|e| e.into_inner()).send(job);
    sent.map_err(|e| {
        let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        *waiting = waiting.saturating_sub(1);
        e.0
    })
}

/// Runs `job`, `tries` times at most, `pause` apart, while it fails; says the last failure.
fn run(mut job: Job, tries: u32, pause: Duration) -> bool {
    let mut last = String::new();
    for i in 0..tries {
        match job() {
            Ok(()) => return true,
            Err(e) => last = e,
        }
        if i + 1 < tries {
            std::thread::sleep(pause);
        }
    }
    tracing::error!(
        tries,
        "game save: an update written on its own thread failed ({last}); the container keeps its last saved \
         version, and the title was told it was saved"
    );
    false
}

/// Waits until every write sent to the thread is done (for a call that touches the saves).
pub(super) fn wait() {
    let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    while *waiting > 0 {
        waiting = DONE.wait(waiting).unwrap_or_else(|e| e.into_inner());
    }
}

/// As the title ends: waits, 30 s at most, for the writes sent to the thread.
pub fn flush() {
    let waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    if *waiting == 0 {
        return;
    }
    tracing::info!(writes = *waiting, "game saves: the title ends; waiting for the updates being written");
    let (waiting, timeout) = DONE
        .wait_timeout_while(waiting, Duration::from_secs(30), |w| *w > 0)
        .unwrap_or_else(|e| e.into_inner());
    if timeout.timed_out() {
        tracing::error!(writes = *waiting, "game saves: updates still being written after 30 s as the title ends");
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Job, run, seek_penalty, send, wait, writes_aside};
    use std::sync::{Arc, Mutex};

    /// What each drive of the machine says is printed (`--nocapture`); a drive that is not
    /// there says nothing, and nothing changes for it.
    #[test]
    fn a_volume_that_is_not_there_says_nothing() {
        let drives = (b'C'..=b'Z').map(|l| format!("{}:\\", l as char));
        for drive in drives.clone().filter(|d| std::path::Path::new(d).exists()) {
            println!("seek penalty of {drive}: {:?}", seek_penalty(std::path::Path::new(&drive)));
        }
        let missing = drives.skip(1).find(|d| !std::path::Path::new(d).exists());
        if let Some(drive) = missing {
            assert_eq!(seek_penalty(&std::path::Path::new(&drive).join("saves")), None);
        }
    }

    #[test]
    fn nothing_is_written_aside_unless_asked_whatever_the_disk() {
        assert!(!writes_aside(None, Some(true)));
        assert!(!writes_aside(Some(""), Some(true)));
        assert!(!writes_aside(Some("0"), Some(true)));
        assert!(!writes_aside(Some(" off "), Some(true)));
    }

    #[test]
    fn asked_a_hard_disk_writes_aside_and_an_ssd_or_an_unknown_disk_does_not() {
        assert!(writes_aside(Some("1"), Some(true)));
        assert!(writes_aside(Some("On"), Some(true)));
        assert!(!writes_aside(Some("1"), Some(false)));
        assert!(!writes_aside(Some("1"), None));
    }

    #[test]
    fn always_writes_aside_on_every_disk() {
        assert!(writes_aside(Some("always"), Some(false)));
        assert!(writes_aside(Some(" ALWAYS "), None));
    }

    #[test]
    fn updates_are_written_in_the_order_they_were_sent_and_waited_for() {
        let order = Arc::new(Mutex::new(Vec::new()));
        for i in 0..5 {
            let order = order.clone();
            let job: Job = Box::new(move || {
                std::thread::sleep(Duration::from_millis(5 - i));
                order.lock().unwrap().push(i);
                Ok(())
            });
            assert!(send(job).is_ok());
        }
        wait();
        assert_eq!(*order.lock().unwrap(), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_write_that_fails_for_a_moment_is_tried_again() {
        let mut calls = 0;
        let job: Job = Box::new(move || {
            calls += 1;
            if calls < 3 { Err("held".to_owned()) } else { Ok(()) }
        });
        assert!(run(job, 3, Duration::ZERO));
    }

    #[test]
    fn a_write_that_keeps_failing_gives_up_after_its_tries() {
        let calls = Arc::new(Mutex::new(0));
        let counted = calls.clone();
        let job: Job = Box::new(move || {
            *counted.lock().unwrap() += 1;
            Err("disk error".to_owned())
        });
        assert!(!run(job, 3, Duration::ZERO));
        assert_eq!(*calls.lock().unwrap(), 3);
    }
}
