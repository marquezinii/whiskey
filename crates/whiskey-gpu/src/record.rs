//! A record of failures: what the layer sent to the card in its last seconds, kept in memory
//! as numbers and written to a file beside the crash log (`failure-record.txt`, [`write_to`])
//! when the host device is lost or fails (`crate::host::fail`), when the title stops making
//! frames (`crate::stall::say`) or when the process crashes ([`at_crash`], a crash note of
//! `whiskey-loader`'s). A card that stops leaves the log a line or two at the moment it is
//! noticed; this says what led up to it, and the first time, without asking the player to
//! make it happen again.
//!
//! What is noted: each submission of the title's begun ([`SUBMIT`]) and finished
//! ([`FINISHED`]), each signal of a host queue's fence behind what was sent to it ([`SIGNAL`],
//! [`COPY_SIGNAL`], [`TILES_SIGNAL`]) and each frame begun ([`FRAME`]).
//!
//! The record is a ring of [`ENTRIES`] entries of five words (2.5 MiB), written without a
//! lock: a writer takes the next place with one atomic add and marks the entry as being
//! written until its words are in, as a sequence lock does; a reader keeps only the entries
//! whose mark it read the same before and after their words. It holds numbers only: kinds,
//! counts, fence values, submission and frame numbers, the moment and the thread's id. The
//! file adds the card's name and driver version, the layer's version and the reason the
//! layer gave (with `WHISKEY_D3D12_DRED`, the device-removed data's breadcrumbs and faulting
//! address, which that reason carries for a lost card). Nothing of the title's, nothing
//! personal, and nothing leaves the PC.
//!
//! A note costs one atomic add, six stores, a read of the processor's counter and of the
//! thread's id, and a submission makes three or four (`a_note_costs_little_beside_a_submission`
//! measures it).
//! `WHISKEY_FAILURE_RECORD=0` (or `off`) turns it off.
//!
//! The idea is Porto's (0.1.3, "A record of failures"), written here anew: Porto publishes
//! its binaries only.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering, fence};

/// A submission of the title's begun: its number, the lists in it.
pub(crate) const SUBMIT: u8 = 1;
/// A host queue's fence signalled behind what was sent to it: the value, the submission
/// begun last, and the queue (`crate::queues`).
pub(crate) const SIGNAL: u8 = 2;
/// A submission finished (waited for, or landed): its number, the last one finished.
pub(crate) const FINISHED: u8 = 3;
/// The copy queue's fence signalled: the value, the submission begun last.
pub(crate) const COPY_SIGNAL: u8 = 4;
/// The fence behind the graphics queue's tile mappings signalled: the value, the submission
/// begun last.
pub(crate) const TILES_SIGNAL: u8 = 5;
/// A frame begun: its number.
pub(crate) const FRAME: u8 = 6;

/// Entries kept: some 10 to 60 seconds of a run (a submission notes three or four, and a
/// frame has up to some tens of submissions).
const ENTRIES: usize = 1 << 16;

/// The host queues by `crate::queues`' numbers.
const MARKS: [&str; 2] = ["graphics", "compute"];

/// The seconds of entries a file says.
const WINDOW_S: u64 = 10;

struct Entry {
    /// The entry's number plus one once its words are in; 0 while they are written.
    seq: AtomicU64,
    /// The processor's counter at the note.
    ticks: AtomicU64,
    a: AtomicU64,
    b: AtomicU64,
    /// The kind (high byte), `c` (24 bits), the thread's id (low half).
    packed: AtomicU64,
}

impl Entry {
    const fn new() -> Entry {
        Entry {
            seq: AtomicU64::new(0),
            ticks: AtomicU64::new(0),
            a: AtomicU64::new(0),
            b: AtomicU64::new(0),
            packed: AtomicU64::new(0),
        }
    }
}

static RING: [Entry; ENTRIES] = [const { Entry::new() }; ENTRIES];
static NEXT: AtomicU64 = AtomicU64::new(0);

/// `WHISKEY_FAILURE_RECORD` as read: 0 not yet, 1 on, 2 off.
static STATE: AtomicU8 = AtomicU8::new(0);

fn on() -> bool {
    match STATE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let on = crate::perf_flags::switch("WHISKEY_FAILURE_RECORD", true);
            if STATE.swap(if on { 1 } else { 2 }, Ordering::Relaxed) == 0 && !on {
                tracing::info!("failure record: off (WHISKEY_FAILURE_RECORD)");
            }
            on
        }
    }
}

fn ticks() -> u64 {
    let mut t = 0i64;
    // SAFETY: a plain query into a local.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut t) };
    t as u64
}

/// The processor's counter's ticks a millisecond.
fn per_ms() -> f64 {
    static F: OnceLock<f64> = OnceLock::new();
    *F.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: a plain query into a local.
        unsafe { windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut f) };
        (f.max(1) as f64) / 1000.0
    })
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

/// Notes `kind` with its numbers (`c` keeps its low 24 bits).
#[inline]
pub(crate) fn note(kind: u8, a: u64, b: u64, c: u32) {
    if on() {
        put(kind, a, b, c);
    }
}

fn put(kind: u8, a: u64, b: u64, c: u32) {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let e = &RING[n as usize & (ENTRIES - 1)];
    e.seq.store(0, Ordering::Relaxed);
    fence(Ordering::Release);
    e.ticks.store(ticks(), Ordering::Relaxed);
    e.a.store(a, Ordering::Relaxed);
    e.b.store(b, Ordering::Relaxed);
    e.packed.store(
        u64::from(kind) << 56 | (u64::from(c) & 0xff_ffff) << 32 | u64::from(thread_id()),
        Ordering::Relaxed,
    );
    e.seq.store(n + 1, Ordering::Release);
}

/// An entry as read.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Read {
    ticks: u64,
    kind: u8,
    a: u64,
    b: u64,
    c: u32,
    thread: u32,
}

/// Entry `n` of the ring, if its words are whole and still its own.
fn read(n: u64) -> Option<Read> {
    let e = &RING[n as usize & (ENTRIES - 1)];
    let seq = e.seq.load(Ordering::Acquire);
    if seq != n + 1 {
        return None;
    }
    let (ticks, a, b, packed) = (
        e.ticks.load(Ordering::Relaxed),
        e.a.load(Ordering::Relaxed),
        e.b.load(Ordering::Relaxed),
        e.packed.load(Ordering::Relaxed),
    );
    fence(Ordering::Acquire);
    (e.seq.load(Ordering::Relaxed) == seq).then_some(Read {
        ticks,
        kind: (packed >> 56) as u8,
        a,
        b,
        c: ((packed >> 32) & 0xff_ffff) as u32,
        thread: packed as u32,
    })
}

/// The entries kept, oldest first.
fn entries() -> Vec<Read> {
    let next = NEXT.load(Ordering::Acquire);
    (next.saturating_sub(ENTRIES as u64)..next).filter_map(read).collect()
}

/// One entry as a line of the file: milliseconds before `now`, the thread, what.
fn line(e: &Read, now: u64, per_ms: f64) -> String {
    let what = match e.kind {
        SUBMIT => format!("submission {} begun, {} lists", e.a, e.b),
        SIGNAL => format!("{} queue signalled {} (submission {})", MARKS.get(e.c as usize).unwrap_or(&"?"), e.a, e.b),
        FINISHED => format!("submission {} finished", e.a),
        COPY_SIGNAL => format!("copy queue signalled {} (submission {})", e.a, e.b),
        TILES_SIGNAL => format!("tile mappings signalled {} (submission {})", e.a, e.b),
        FRAME => format!("frame {} begun", e.a),
        k => format!("kind {k}: {} {} {}", e.a, e.b, e.c),
    };
    format!("{:>10.3} t{:<6} {what}", -(now.saturating_sub(e.ticks) as f64 / per_ms), e.thread)
}

/// The file's path ([`write_to`]); else `failure-record.txt` in `WHISKEY_DATA_DIR`.
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Writes the record to `file` when something fails (`apps/whiskey`: beside the crash log).
pub fn write_to(file: PathBuf) {
    let _ = FILE.set(file);
}

fn file() -> Option<PathBuf> {
    FILE.get()
        .cloned()
        .or_else(|| std::env::var_os("WHISKEY_DATA_DIR").map(|d| PathBuf::from(d).join("failure-record.txt")))
}

/// The card's name, its ids and its driver's version, for the file (`crate::host` as the device
/// is made).
static CARD: OnceLock<String> = OnceLock::new();

/// Keeps the description of the card the device is on for the file: its name, its vendor's
/// and device's ids and its driver's version (the user-mode driver's, as DXGI gives it).
pub(crate) fn card_is(adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter3) {
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::core::Interface;
    // SAFETY: plain queries of a live adapter.
    let (desc, driver) = unsafe { (adapter.GetDesc1().ok(), adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok()) };
    let Some(desc) = desc else { return };
    let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
    let driver = driver.map_or("not known".to_owned(), |v| {
        let v = v as u64;
        format!("{}.{}.{}.{}", v >> 48, (v >> 32) & 0xffff, (v >> 16) & 0xffff, v & 0xffff)
    });
    let _ = CARD.set(format!(
        "{} (vendor {:#06x}, device {:#06x}), driver {driver}",
        String::from_utf16_lossy(&desc.Description[..len]),
        desc.VendorId,
        desc.DeviceId
    ));
}

/// Files written this run, and the counter at the last one.
static WRITES: AtomicU64 = AtomicU64::new(0);
static WRITTEN_AT: AtomicU64 = AtomicU64::new(0);

/// Writes the record, under `why`: the first file of a run takes the place of the last run's,
/// the next ones of the run go after it. The path written, or `None` (off, no place for it,
/// or the write failed).
fn put_file(why: &str) -> Option<PathBuf> {
    use std::io::Write;
    if !on() {
        return None;
    }
    let path = file()?;
    let now = ticks();
    let per_ms = per_ms();
    let all = entries();
    let window = (WINDOW_S as f64 * 1000.0 * per_ms) as u64;
    let kept: Vec<&Read> = all.iter().filter(|e| now.saturating_sub(e.ticks) <= window).collect();
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut text = format!(
        "Whiskey failure record: what the layer sent to the card in its last seconds, as numbers. It holds nothing \
         of the game's and nothing personal; nothing leaves this PC by itself.\n\
         why: {why}\n\
         layer: whiskey {}\n\
         card: {}\n\
         written: unix time {unix}, process {}\n\
         device-removed data (WHISKEY_D3D12_DRED): {}\n\
         the last {WINDOW_S} s, {} entries of {} kept, oldest first (ms before this was written, thread, what):\n",
        env!("CARGO_PKG_VERSION"),
        CARD.get().map_or("not known", String::as_str),
        std::process::id(),
        if crate::host::dred_on() { "on (for a lost card, its report is in the reason above)" } else { "off" },
        kept.len(),
        all.len(),
    );
    for e in kept {
        text.push_str(&line(e, now, per_ms));
        text.push('\n');
    }
    let first = WRITES.fetch_add(1, Ordering::Relaxed) == 0;
    let mut options = std::fs::OpenOptions::new();
    options.create(true);
    if first {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    let written = options.open(&path).and_then(|mut f| f.write_all(text.as_bytes()));
    WRITTEN_AT.store(ticks(), Ordering::Relaxed);
    written.ok().map(|()| path)
}

/// Writes the record under `why` and says where in the log.
pub(crate) fn write(why: &str) {
    if let Some(path) = put_file(why) {
        tracing::warn!("failure record: written to {}", path.display());
    }
}

/// For the crash log's notes (`whiskey-loader`): writes the record, unless the layer wrote
/// one in the last two seconds (a lost card ends the run as a crash), and gives the line that
/// says where. Takes no lock: the ring is read without one, and nothing is said in the log.
pub fn at_crash() -> String {
    let just = WRITES.load(Ordering::Relaxed) > 0
        && ticks().saturating_sub(WRITTEN_AT.load(Ordering::Relaxed)) < (2000.0 * per_ms()) as u64;
    let path = if just { file() } else { put_file("a crash (an exception nobody handled, or a panic of the layer's)") };
    path.map_or(String::new(), |p| format!("  failure record: {}\n", p.display()))
}

#[cfg(test)]
mod tests {
    use super::{Read, SIGNAL, line, put, read};

    fn e(ticks: u64, kind: u8, a: u64, b: u64, c: u32) -> Read {
        Read { ticks, kind, a, b, c, thread: 7 }
    }

    #[test]
    fn an_entry_reads_back_as_it_was_noted() {
        let n = super::NEXT.load(std::sync::atomic::Ordering::Relaxed);
        put(SIGNAL, 1240, 5678, 1);
        // Other tests may note at once: the entry is found by its own numbers.
        let found = (n..n + 64).filter_map(read).any(|r| r.kind == SIGNAL && r.a == 1240 && r.b == 5678 && r.c == 1);
        assert!(found);
    }

    #[test]
    fn a_line_says_when_who_and_what() {
        let text = line(&e(1_000, SIGNAL, 1240, 5678, 1), 2_000, 10.0);
        assert_eq!(text, "  -100.000 t7      compute queue signalled 1240 (submission 5678)");
    }

    /// The cost the record adds: a submission notes three or four entries (begun, a signal or
    /// two, finished). Printed with `--nocapture`; the bound is loose, for a loaded machine.
    #[test]
    fn a_note_costs_little_beside_a_submission() {
        const N: u64 = 1_000_000;
        for i in 0..10_000 {
            put(SIGNAL, i, i, 0);
        }
        let start = std::time::Instant::now();
        for i in 0..N {
            put(SIGNAL, i, i, 0);
        }
        let ns = start.elapsed().as_nanos() as f64 / N as f64;
        println!("failure record: {ns:.1} ns a note, {:.1} ns for a submission's four", 4.0 * ns);
        assert!(ns < 2_000.0, "{ns:.1} ns a note");
    }
}
