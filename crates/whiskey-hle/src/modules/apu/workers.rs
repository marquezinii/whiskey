// Idea from VODKA (skuza-oss/vodka) commit 926b76c, crates/larp-hle/src/modules/apu/workers.rs and dsp.rs, GPL-3.0; origin of that: LarpCity #3858 / #5132
//!
//! Worker threads for the audio decoder (`apu.rs`) and the DSP (`dsp.rs`), and the lane that keeps
//! the work of one stream in order.
//!
//! The title's mixer has 5.3 ms for a block, and both the Opus decoder and the DSP's convolution
//! used to be computed on the thread that called them: under load that thread overran its block
//! and the output crackled. Here a stream's work is queued on its [`Lane`] and run by a worker
//! thread of high priority, in the multimedia class scheduler's "Pro Audio" class.
//!
//! What a lane promises, and why nothing here can hang the title:
//!
//! - **Order.** A stream's decoder or convolver is a state that each job changes, so its jobs run
//!   one at a time, in the order they were pushed, by whoever holds the lane's claim. A stream is
//!   woken on worker `key % workers`, so one worker has the order of one stream in its queue.
//! - **No wait is unbounded.** Nothing that is called by the title waits for a worker without a
//!   deadline, and most do not wait at all: a thread that finds work left on a lane which no one
//!   has claimed (a worker held up by the processor, or by a longer job of another stream) runs
//!   that work itself, in order, which is today's synchronous path ([`Lane::drain`]). A job that
//!   is running on another thread cannot be taken over; [`Lane::settle`] waits for it only up to
//!   its deadline and says whether it finished.
//! - **Late is not lost.** A lane that was not settled by its deadline is the caller's to leak or
//!   cancel (the callers do), never to free under a worker.
//!
//! `WHISKEY_AUDIO_ASYNC=1` turns all of it on. Without it (the default) [`shared`] gives no pool, and the
//! callers run each job where it is submitted ([`Lane::run_now`]), as before.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `WHISKEY_AUDIO_ASYNC` says: off unless it is `1` (or `on`). The title reads the DSP's status
/// and the Opus results at moments this layer cannot see, and a result that is late where the plain
/// path never made one is a change it may not take well; it is for trying until it has been played.
fn switch_is_on(value: Option<&str>) -> bool {
    whiskey_core::switch::switch_value(value, false)
}

/// Whether the decoder and the DSP use worker threads (`WHISKEY_AUDIO_ASYNC=1`; off by default). Read
/// once: a connection or a stream keeps the choice it was made with.
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = switch_is_on(std::env::var("WHISKEY_AUDIO_ASYNC").ok().as_deref());
        tracing::info!(
            on,
            "audio: Opus decoding and the DSP's convolution on worker threads (WHISKEY_AUDIO_ASYNC=1 to use them; off: the title's own thread)"
        );
        on
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Apu,
    Dsp,
}

/// Threads for a processor of `cpus` logical cores: the decoder takes a quarter of them (1 to 4),
/// the DSP an eighth (1 or 2); the title's own threads and the layer's keep the rest.
fn pool_size(kind: Kind, cpus: usize) -> usize {
    match kind {
        Kind::Apu => (cpus / 4).clamp(1, 4),
        Kind::Dsp => (cpus / 8).clamp(1, 2),
    }
}

/// The pool for a kind, started on first use; `None` when the switch is off or no thread started,
/// and the caller then runs its jobs itself.
pub(crate) fn shared(kind: Kind) -> Option<&'static Workers> {
    if !enabled() {
        return None;
    }
    static APU: OnceLock<Option<Workers>> = OnceLock::new();
    static DSP: OnceLock<Option<Workers>> = OnceLock::new();
    let (cell, name) = match kind {
        Kind::Apu => (&APU, "apu"),
        Kind::Dsp => (&DSP, "dsp"),
    };
    cell.get_or_init(|| {
        let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
        let count = pool_size(kind, cpus);
        let pool = Workers::start(name, count, true);
        tracing::info!(
            pool = name,
            cpus,
            threads = pool.as_ref().map_or(0, Workers::len),
            "audio: worker pool"
        );
        pool
    })
    .as_ref()
}

/// Work that a worker can be told to run: a lane, whatever its state and jobs are.
pub(crate) trait Drain: Send + Sync {
    /// Runs what is queued, if no one else is; how many jobs it ran.
    fn drain_queued(&self) -> usize;
}

pub(crate) struct Workers {
    queues: Vec<Sender<Arc<dyn Drain>>>,
    /// Jobs the workers (not the threads that helped) have run: a wake that finds nothing, because
    /// the work was taken over, adds none.
    ran: Arc<AtomicU64>,
}

impl Workers {
    /// `count` threads, fewer if the system would not start them all; `None` if it started none.
    pub(crate) fn start(name: &'static str, count: usize, tune: bool) -> Option<Self> {
        let ran = Arc::new(AtomicU64::new(0));
        let mut queues = Vec::new();
        for i in 0..count {
            let (tx, rx) = channel::<Arc<dyn Drain>>();
            let counted = Arc::clone(&ran);
            let started = std::thread::Builder::new()
                .name(format!("whiskey audio {name} {i}"))
                .spawn(move || {
                    if tune {
                        let (raised, pro_audio) = tune_for_audio();
                        tracing::debug!(
                            pool = name,
                            worker = i,
                            raised,
                            pro_audio,
                            "audio worker: started"
                        );
                    }
                    while let Ok(lane) = rx.recv() {
                        // A job that panics is caught where it runs (it must still give its
                        // result); this only keeps the thread for the next one.
                        let ran =
                            catch_unwind(AssertUnwindSafe(|| lane.drain_queued())).unwrap_or(0);
                        counted.fetch_add(ran as u64, Ordering::Relaxed);
                    }
                });
            match started {
                Ok(_) => queues.push(tx),
                Err(error) => {
                    tracing::warn!(pool = name, worker = i, %error, "audio worker: could not start")
                }
            }
        }
        (!queues.is_empty()).then_some(Self { queues, ran })
    }

    pub(crate) fn len(&self) -> usize {
        self.queues.len()
    }

    /// Wakes the worker of `key` to run `lane`; the lane back if that worker is gone.
    fn wake(&self, key: usize, lane: Arc<dyn Drain>) -> Result<(), Arc<dyn Drain>> {
        self.queues[key % self.queues.len()]
            .send(lane)
            .map_err(|e| e.0)
    }

    /// Jobs the workers have run, which the tests count.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn jobs_run(&self) -> u64 {
        self.ran.load(Ordering::Relaxed)
    }
}

/// Sets the calling thread up for audio: a high priority, and the multimedia class scheduler's
/// "Pro Audio" class, which raises it into the real-time priorities for as long as it runs, above
/// every thread of the ordinary class (the title's render threads and the layer's), which a high
/// priority alone does not do on a processor every thread wants. Whether each was taken.
///
/// The floating-point mode is left as the thread started with: the Opus decoder's output then
/// does not depend on which thread decoded it, and the convolution sets its own.
fn tune_for_audio() -> (bool, bool) {
    use windows_sys::Win32::System::Threading::{
        AvSetMmThreadCharacteristicsW, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    // SAFETY: this thread's own pseudo handle.
    let raised = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) } != 0;
    let task: Vec<u16> = "Pro Audio".encode_utf16().chain([0]).collect();
    let mut index = 0u32;
    // SAFETY: a NUL-terminated name and an index for the call to fill; the registration lasts as
    // long as the thread.
    let joined = unsafe { !AvSetMmThreadCharacteristicsW(task.as_ptr(), &mut index).is_null() };
    (raised, joined)
}

struct Mailbox<J> {
    pending: VecDeque<J>,
    /// Someone is running this lane's jobs, and will see any pushed meanwhile.
    claimed: bool,
    /// A wake is on its way to a worker, so a push need not send another.
    woken: bool,
}

/// The ordered work of one stream: its state, and the jobs that change it.
pub(crate) struct Lane<S, J> {
    key: usize,
    run: fn(&mut S, J),
    mailbox: Mutex<Mailbox<J>>,
    /// Held while one job runs, and only by the thread that holds the claim (or, for
    /// [`Lane::run_now`], by the caller of a lane that is never pushed to).
    state: Mutex<S>,
}

impl<S: Send + 'static, J: Send + 'static> Lane<S, J> {
    /// `run` is a stream's job: it must give its result even if it fails, because nothing else
    /// will. `key` picks the worker.
    pub(crate) fn new(key: usize, state: S, run: fn(&mut S, J)) -> Arc<Self> {
        Arc::new(Self {
            key,
            run,
            mailbox: Mutex::new(Mailbox {
                pending: VecDeque::new(),
                claimed: false,
                woken: false,
            }),
            state: Mutex::new(state),
        })
    }

    /// Queues a job behind those already queued, and has a worker run it. If the worker is gone,
    /// or someone is already running this lane, nothing is sent: the one running (or this
    /// thread, in the first case) sees it.
    pub(crate) fn push(self: &Arc<Self>, pool: &Workers, job: J) {
        let wake = {
            let mut mailbox = lock(&self.mailbox);
            mailbox.pending.push_back(job);
            let wake = !mailbox.claimed && !mailbox.woken;
            mailbox.woken |= wake;
            wake
        };
        if wake
            && pool
                .wake(self.key, Arc::clone(self) as Arc<dyn Drain>)
                .is_err()
        {
            lock(&self.mailbox).woken = false;
            self.drain();
        }
    }

    /// Runs one job here and now, on a lane that nothing is queued on: the synchronous path
    /// (`WHISKEY_AUDIO_ASYNC=0`), where the caller is the only thread that runs it.
    pub(crate) fn run_now(&self, job: J) {
        let mut state = lock(&self.state);
        (self.run)(&mut state, job);
    }

    /// Runs the queued jobs on this thread if no other thread is running them, in order, and
    /// says how many it ran. This is how a caller takes work over from a worker that has not
    /// started it: a lane is claimed by one thread at a time, so the order holds.
    pub(crate) fn drain(&self) -> usize {
        let mut mailbox = lock(&self.mailbox);
        mailbox.woken = false;
        if mailbox.claimed {
            return 0;
        }
        mailbox.claimed = true;
        let mut ran = 0;
        loop {
            let Some(job) = mailbox.pending.pop_front() else {
                mailbox.claimed = false;
                return ran;
            };
            drop(mailbox);
            {
                let mut state = lock(&self.state);
                // The jobs catch their own panics, to give their results; this keeps the claim
                // (a lane left claimed would hold its stream for good) if one gets away.
                if catch_unwind(AssertUnwindSafe(|| (self.run)(&mut state, job))).is_err() {
                    tracing::error!("audio worker: a job panicked past its own guard");
                }
            }
            ran += 1;
            mailbox = lock(&self.mailbox);
        }
    }

    /// Whether nothing is queued and nothing is running.
    pub(crate) fn is_idle(&self) -> bool {
        let mailbox = lock(&self.mailbox);
        mailbox.pending.is_empty() && !mailbox.claimed
    }

    /// Has everything queued run, by this thread where no other has it and by waiting where
    /// another is running it, until `deadline`. Whether the lane is idle: `false` means a job is
    /// still running on another thread, which the caller must not free the stream under.
    pub(crate) fn settle(&self, deadline: Instant) -> bool {
        let mut waits = 0u32;
        loop {
            self.drain();
            if self.is_idle() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            // A job is running on a worker: it takes microseconds to a few milliseconds.
            if waits < 64 {
                waits += 1;
                std::thread::yield_now();
            } else {
                std::thread::sleep(Duration::from_micros(100));
            }
        }
    }
}

impl<S: Send + 'static, J: Send + 'static> Drain for Lane<S, J> {
    fn drain_queued(&self) -> usize {
        self.drain()
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use super::*;

    /// A pool of `count` threads that lives as long as the test process.
    pub(crate) fn pool(count: usize) -> &'static Workers {
        Box::leak(Box::new(
            Workers::start("test", count, false).expect("test workers"),
        ))
    }

    /// Whether `condition` holds within `timeout`.
    pub(crate) fn eventually(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while !condition() {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        true
    }

    /// The state of a lane, held: the lane's next job, run by a worker or by anyone, stops at it
    /// until the guard is dropped, as a job that is still running does.
    pub(crate) fn hold<S, J>(lane: &Lane<S, J>) -> MutexGuard<'_, S> {
        lock(&lane.state)
    }

    /// Whether a thread has the lane's claim, that is, a job of it is running (or stopped at the
    /// state a test holds): from then on nothing else can take its queue over.
    pub(crate) fn running<S, J>(lane: &Lane<S, J>) -> bool {
        lock(&lane.mailbox).claimed
    }

    /// A worker held in a job that does not end until the stall is released or dropped: whatever
    /// else is woken on that worker waits behind it, as behind a long job or a busy processor.
    pub(crate) struct Stall {
        _release: Sender<()>,
        _lane: Arc<Lane<(), (Sender<()>, Receiver<()>)>>,
    }

    pub(crate) fn stall(pool: &'static Workers, key: usize) -> Stall {
        let (release, held) = channel();
        let (started, running) = channel();
        let lane = Lane::new(key, (), |_, (started, held): (Sender<()>, Receiver<()>)| {
            let _ = started.send(());
            // Ends when the sender is dropped, or after a time that fails the test, not hangs it.
            let _ = held.recv_timeout(Duration::from_secs(30));
        });
        lane.push(pool, (started, held));
        running
            .recv_timeout(Duration::from_secs(5))
            .expect("the worker took the stall");
        Stall {
            _release: release,
            _lane: lane,
        }
    }

    impl Stall {
        pub(crate) fn release(self) {}
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender};

    use super::testing::{eventually, pool, stall};
    use super::*;

    const SOON: Duration = Duration::from_secs(10);

    #[test]
    fn the_switch_is_off_unless_it_says_one() {
        assert!(!switch_is_on(None));
        assert!(switch_is_on(Some("1")));
        assert!(switch_is_on(Some(" on ")));
        assert!(switch_is_on(Some("true")));
        assert!(!switch_is_on(Some("False")));
        assert!(!switch_is_on(None));
        assert!(!switch_is_on(Some("")));
        assert!(!switch_is_on(Some("0")));
        assert!(!switch_is_on(Some("off")));
    }

    #[test]
    fn the_pools_follow_the_processor_count_within_their_limits() {
        for (cpus, apu, dsp) in [
            (0, 1, 1),
            (1, 1, 1),
            (7, 1, 1),
            (8, 2, 1),
            (12, 3, 1),
            (15, 3, 1),
            (16, 4, 2),
            (24, 4, 2),
            (128, 4, 2),
        ] {
            assert_eq!(pool_size(Kind::Apu, cpus), apu, "{cpus} cpus");
            assert_eq!(pool_size(Kind::Dsp, cpus), dsp, "{cpus} cpus");
        }
    }

    /// A lane whose state is the order its jobs ran in.
    fn recorder(key: usize) -> Arc<Lane<Vec<u32>, u32>> {
        Lane::new(key, Vec::new(), |seen: &mut Vec<u32>, n: u32| seen.push(n))
    }

    #[test]
    fn the_jobs_of_a_lane_run_in_order_under_concurrent_workers() {
        let workers = pool(4);
        let lanes: Vec<_> = (0..12).map(recorder).collect();
        let jobs = 600;
        // Producers of the lanes run at once, as a title's threads do; each lane has one.
        std::thread::scope(|scope| {
            for chunk in lanes.chunks(3) {
                scope.spawn(move || {
                    for n in 0..jobs {
                        for lane in chunk {
                            lane.push(workers, n);
                        }
                    }
                });
            }
        });
        let deadline = Instant::now() + SOON;
        for (i, lane) in lanes.iter().enumerate() {
            assert!(lane.settle(deadline), "lane {i} did not finish");
            let seen = lock(&lane.state);
            assert!(
                seen.iter().copied().eq(0..jobs),
                "lane {i} ran out of order: {:?}",
                &seen[..seen.len().min(20)]
            );
        }
        assert!(workers.jobs_run() > 0, "the workers ran something");
    }

    #[test]
    fn a_stream_is_always_woken_on_the_same_worker() {
        let workers = pool(2);
        let lanes: Vec<Arc<Lane<Vec<std::thread::ThreadId>, ()>>> = (0..6)
            .map(|key| {
                Lane::new(
                    key,
                    Vec::new(),
                    |seen: &mut Vec<std::thread::ThreadId>, _: ()| {
                        seen.push(std::thread::current().id());
                    },
                )
            })
            .collect();
        for _ in 0..50 {
            for lane in &lanes {
                lane.push(workers, ());
            }
        }
        // Only the workers run them: nothing here takes a lane over.
        assert!(eventually(SOON, || lanes
            .iter()
            .all(|l| lock(&l.state).len() == 50)));
        let thread_of = |i: usize| {
            let seen = lock(&lanes[i].state);
            assert!(
                seen.iter().all(|id| *id == seen[0]),
                "lane {i} moved between workers"
            );
            seen[0]
        };
        for i in 0..6 {
            assert_eq!(
                thread_of(i),
                thread_of(i % 2),
                "keys of one class share a worker"
            );
        }
        assert_ne!(
            thread_of(0),
            thread_of(1),
            "and the classes have a worker each"
        );
    }

    #[test]
    fn a_lane_behind_a_stalled_worker_is_run_by_the_caller_without_waiting_for_it() {
        let workers = pool(1);
        let stalled = stall(workers, 0);
        let lane = recorder(0);
        for n in 0..5 {
            lane.push(workers, n);
        }
        // Nothing has run: the worker is held in the stall.
        assert_eq!(*lock(&lane.state), Vec::<u32>::new());
        let started = Instant::now();
        assert!(lane.settle(Instant::now() + SOON));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "waited for the stalled worker"
        );
        assert_eq!(
            *lock(&lane.state),
            vec![0, 1, 2, 3, 4],
            "in the order they were pushed"
        );
        // The wake that was behind the stall finds nothing left to do.
        stalled.release();
        // The worker is free again and takes the wake that waited behind the stall; one more lane
        // woken after it is served only once that wake has been.
        let after = recorder(0);
        after.push(workers, 7);
        assert!(eventually(SOON, || *lock(&after.state) == vec![7]));
        assert_eq!(*lock(&lane.state), vec![0, 1, 2, 3, 4], "no job ran twice");
    }

    #[test]
    fn a_job_running_on_a_worker_is_waited_for_only_until_the_deadline() {
        let workers = pool(1);
        let (release, held) = channel::<()>();
        let (started, running) = channel::<()>();
        type Held = (Sender<()>, Receiver<()>);
        let lane: Arc<Lane<u32, Held>> = Lane::new(0, 0, |done, (started, held): Held| {
            let _ = started.send(());
            let _ = held.recv_timeout(Duration::from_secs(30));
            *done += 1;
        });
        lane.push(workers, (started, held));
        running.recv_timeout(SOON).unwrap();
        // The job is running on the worker: it cannot be taken over, and the wait ends at its
        // deadline instead of at the job.
        let begun = Instant::now();
        assert!(!lane.settle(Instant::now() + Duration::from_millis(50)));
        let waited = begun.elapsed();
        assert!(
            waited >= Duration::from_millis(50) && waited < Duration::from_secs(5),
            "{waited:?}"
        );
        drop(release);
        assert!(lane.settle(Instant::now() + SOON));
        assert_eq!(*lock(&lane.state), 1);
    }

    #[test]
    fn a_job_that_panics_does_not_hold_its_lane_or_its_worker() {
        let workers = pool(1);
        let lane: Arc<Lane<Vec<u32>, u32>> = Lane::new(0, Vec::new(), |seen, n| {
            assert_ne!(n, 1, "a job that fails");
            seen.push(n);
        });
        for n in 0..3 {
            lane.push(workers, n);
        }
        assert!(lane.settle(Instant::now() + SOON));
        assert_eq!(*lock(&lane.state), vec![0, 2]);
        // And the worker still serves the next lane.
        let next = recorder(0);
        next.push(workers, 9);
        assert!(eventually(SOON, || *lock(&next.state) == vec![9]));
    }

    #[test]
    fn a_lane_pushed_to_a_pool_that_is_gone_runs_on_the_pushing_thread() {
        // A pool whose only worker has ended: its receiver is dropped.
        let (tx, rx) = channel::<Arc<dyn Drain>>();
        drop(rx);
        let dead = Workers {
            queues: vec![tx],
            ran: Arc::new(AtomicU64::new(0)),
        };
        let lane = recorder(0);
        lane.push(&dead, 4);
        lane.push(&dead, 5);
        assert_eq!(*lock(&lane.state), vec![4, 5]);
        assert!(lane.is_idle());
    }
}
