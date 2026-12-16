//! The processor the run takes, said in the log every ten seconds: how many of the PC's threads
//! the process keeps busy, and which of its threads take the most of a core. A frame that waits
//! for the processor shows as one thread near a whole core, or the process near all of them,
//! while the card's line says it is not busy; a player's log then says which, without a
//! profiler. A thread of its own at the lowest priority does it: a snapshot of the system's
//! threads and two calls for each of the process's, about a millisecond every ten seconds.
//! `WHISKEY_CPU_LINE=0` leaves it out.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How often the line is written.
const EVERY: Duration = Duration::from_secs(10);

/// How many of the busiest threads the line names.
const NAMED: usize = 5;

/// Starts the thread that writes the line, unless `WHISKEY_CPU_LINE` turns it off.
pub fn start() {
    if !whiskey_core::switch::switch("WHISKEY_CPU_LINE", true) {
        return;
    }
    let _ = std::thread::Builder::new().name("whiskey-cpu-line".into()).spawn(|| {
        // SAFETY: the pseudo handle of the calling thread needs no closing, and lowering its own
        // priority touches no other thread.
        unsafe {
            use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
        }
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
        let mut before = threads();
        let mut at = Instant::now();
        loop {
            std::thread::sleep(EVERY);
            let now = threads();
            let elapsed = at.elapsed();
            at = Instant::now();
            tracing::info!("{}", line(&before, &now, elapsed, logical));
            before = now;
        }
    });
}

/// A thread of the process: its id, the processor time it has had (kernel and user, in 100 ns
/// steps) and its name.
#[derive(Clone, Debug, PartialEq)]
struct Thread {
    id: u32,
    time: u64,
    name: String,
}

/// The line for the threads `before` and `now`, `elapsed` apart, on a PC of `logical` threads. A
/// thread that started in between counts from nothing; one that ended is left out.
fn line(before: &[Thread], now: &[Thread], elapsed: Duration, logical: usize) -> String {
    let span = (elapsed.as_nanos() / 100).max(1) as f64;
    let had: HashMap<u32, u64> = before.iter().map(|t| (t.id, t.time)).collect();
    let mut used: Vec<(&str, f64)> = now
        .iter()
        .map(|t| (t.name.as_str(), t.time.saturating_sub(had.get(&t.id).copied().unwrap_or(0)) as f64 / span))
        .collect();
    // Folded from +0.0: an empty sum of floats is -0.0, which would print as "-0".
    let total = used.iter().fold(0.0, |all, (_, cores)| all + cores);
    used.sort_by(|a, b| b.1.total_cmp(&a.1));
    let near_whole = used.iter().filter(|(_, cores)| *cores >= 0.9).count();
    let busiest: Vec<String> = used
        .iter()
        .take(NAMED)
        .filter(|(_, cores)| *cores >= 0.01)
        .map(|(name, cores)| format!("{name} {:.0}%", cores * 100.0))
        .collect();
    format!(
        "processor over {:.0} s: the process {:.1} of the PC's {logical} threads ({:.0}%), {} threads of its own; busiest, in % of a core: {}; {near_whole} at 90% of a core or more",
        elapsed.as_secs_f64(),
        total,
        total * 100.0 / logical.max(1) as f64,
        now.len(),
        if busiest.is_empty() { "none".to_owned() } else { busiest.join(", ") },
    )
}

/// The process's threads as they stand: none where the system's snapshot cannot be made.
fn threads() -> Vec<Thread> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetThreadDescription, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};

    let mut out = Vec::new();
    // SAFETY: the snapshot and every thread handle are closed below on every path; the entry is
    // sized as Thread32First asks, and the name Windows allocates is read up to its terminating
    // zero and given back with LocalFree.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return out;
        }
        let me = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == me {
                let id = entry.th32ThreadID;
                let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id);
                if !handle.is_null() {
                    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                    let (mut created, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
                    if GetThreadTimes(handle, &mut created, &mut ended, &mut kernel, &mut user) != 0 {
                        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
                        let mut wide: *mut u16 = std::ptr::null_mut();
                        let mut name = String::new();
                        if GetThreadDescription(handle, &mut wide) >= 0 && !wide.is_null() {
                            let len = (0..).take_while(|&i| *wide.add(i) != 0).count();
                            name = String::from_utf16_lossy(std::slice::from_raw_parts(wide, len));
                            LocalFree(wide.cast());
                        }
                        if name.is_empty() {
                            name = format!("thread {id}");
                        }
                        out.push(Thread { id, time: ticks(kernel) + ticks(user), name });
                    }
                    CloseHandle(handle);
                }
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u32, time: u64, name: &str) -> Thread {
        Thread { id, time, name: name.to_owned() }
    }

    #[test]
    fn the_line_names_the_busiest_threads_in_parts_of_a_core() {
        // Ten seconds are 100,000,000 steps of 100 ns.
        let before = [t(1, 0, "title: submits"), t(2, 50_000_000, "whiskey-drops"), t(3, 0, "idle")];
        let now = [t(1, 95_000_000, "title: submits"), t(2, 80_000_000, "whiskey-drops"), t(3, 0, "idle"), t(4, 20_000_000, "new")];
        let s = line(&before, &now, Duration::from_secs(10), 12);
        assert!(s.contains("the process 1.4 of the PC's 12 threads (12%), 4 threads of its own"), "{s}");
        assert!(s.contains("busiest, in % of a core: title: submits 95%, whiskey-drops 30%, new 20%;"), "{s}");
        assert!(s.ends_with("1 at 90% of a core or more"), "{s}");
        assert!(!s.contains("idle"), "a thread that did nothing is not named: {s}");
    }

    #[test]
    fn a_thread_that_ended_is_left_out_and_nothing_busy_says_so() {
        let before = [t(1, 10, "gone")];
        let s = line(&before, &[], Duration::from_secs(10), 8);
        assert!(s.contains("the process 0.0 of the PC's 8 threads (0%), 0 threads of its own; busiest, in % of a core: none; 0 at"), "{s}");
    }

    #[test]
    fn the_process_own_threads_are_read() {
        let here = threads();
        assert!(!here.is_empty(), "this test's own thread at least");
        assert!(here.iter().all(|t| !t.name.is_empty()));
    }
}
