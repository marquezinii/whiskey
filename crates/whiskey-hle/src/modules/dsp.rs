//! The console's audio DSP (`chad.dll`): streams that convolve blocks of
//! float samples with an impulse response (reverb), or run other block
//! transforms, on a coprocessor.
//!
//! A title connects once with a memory block for the DSP, activates
//! streams, and submits one command per block (gains, an input and an
//! output buffer). Activation hands back a status block whose second word is
//! the ticket of the last completed command and whose fourth is its result;
//! the title checks it one block later and treats a late command as an
//! overrun. A convolution is computed by a worker thread
//! ([`workers`](super::apu::workers): one or two that the streams share, a stream
//! always on the same one), off the title's mixer thread, and completes there, with `WHISKEY_AUDIO_ASYNC=1`; otherwise, and for the streams that are
//! not convolutions, a command completes when submitted, as it always did.
//!
//! Mono convolutions of 1024-frame blocks are computed on the CPU ([`conv`]):
//! the only streams the title activates (one wet-only convolution on each
//! channel of its two reverb submixes; four 256-frame mixer blocks make one
//! command, gains 1 and 1, input and output apart). The impulse response is
//! the title's wave asset as stored, in the coprocessor's own layout:
//! 2048-float partitions of interleaved complex bins (a last partition
//! starting with the word 0xFFFFACE1 is a marker, not response), convolved
//! with a ring of the input blocks' spectra. The title's code computes no
//! transform, so the layout is read off the assets, not off the code.
// shortcut: stereo and 512-frame convolutions, and the other block
// transforms, are not computed (the title activates none); their outputs
// are zeros, written where the command is submitted.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering, fence};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::apu::workers::{self, Kind, Lane, Workers};
use super::xasync::E_INVALIDARG;
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleModule, hle_export};

const E_FAIL: HRESULT = 0x8000_4005_u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003_u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000E_u32 as i32;

const CONVOLUTION: u32 = 1;
/// Option bits that need a stereo stream, and one convolution refuses.
const STEREO_OPTIONS: u32 = 2 | 8;
const NOT_FOR_CONVOLUTION: u32 = 4;

/// How long deactivating waits for a block that is running on a worker (a block takes well under
/// a millisecond) before it stops waiting and has the blocks behind it give up.
const DRAIN: Duration = Duration::from_secs(2);

pub struct Dsp {
    max_streams: u32,
    active: Mutex<u32>,
}

/// What activation describes.
#[repr(C, packed)]
pub struct StreamDesc {
    kind: u32,
    options: u32,
    frames: u32,
    channels: u32,
    ir_floats: u32,
    ir: *const f32,
}

/// The status block a stream's owner polls.
#[repr(C)]
pub struct Status {
    submitted: u32,
    completed: u32,
    reserved: u32,
    result: HRESULT,
}

pub struct Stream {
    dsp: *mut Dsp,
    shared: Arc<Shared>,
    /// Whether commands are convolved (a mono convolution of 1024-frame blocks, [`conv`]), and
    /// otherwise write silence.
    convolves: bool,
    /// Where the blocks of a convolution are computed; `None` computes each where it is submitted.
    pool: Option<&'static Workers>,
    /// The stream's convolver, and its blocks in order.
    lane: Arc<Lane<Core, Job>>,
}

/// What the title and the worker both reach: the status block the title polls, which lives as long
/// as a block that is still to complete.
struct Shared {
    status: UnsafeCell<Status>,
    /// Deactivating gave up waiting for a block: those still queued complete with an error and
    /// leave the title's buffers alone.
    cancelled: AtomicBool,
}

// SAFETY: the status block is read by title code on other threads, and written only through
// volatile stores, the submitting thread's (`submitted`) and the one that runs the stream's
// blocks (the rest), which the lane keeps to one at a time.
unsafe impl Sync for Shared {}

/// A stream's state on its lane, where only the running block touches it.
struct Core {
    /// A mono convolution of 1024-frame blocks, computed here ([`conv`]);
    /// `None` for every other stream, whose output is silence.
    conv: Option<conv::Convolver>,
    frames: u32,
    channels: u32,
    shared: Arc<Shared>,
}

/// One block of a stream.
struct Job {
    /// The block's input as it was when it was submitted, which the title may reuse as soon as
    /// the command is submitted (or convolve in place): a copy, made where it is submitted.
    input: Option<[f32; conv::BLOCK]>,
    gains: [f32; 2],
    output: *mut f32,
    ticket: u32,
    /// The status is set (`submitted`, `completed`) where the block is computed: it was not
    /// already, at submission.
    publish_submitted: bool,
}

// SAFETY: `output` is the title's buffer for this block, which it keeps until the block
// completes; the stream's `Shared` and its convolver are the lane's own.
unsafe impl Send for Job {}

/// CPU convolution of mono 1024-frame blocks with a partitioned
/// frequency-domain impulse response.
pub mod conv {
    use std::sync::OnceLock;

    /// Frames in one block.
    pub const BLOCK: usize = 1024;
    /// The transform's size, and the floats in one impulse response
    /// partition (bins 0..1024, interleaved re/im).
    const N: usize = 2 * BLOCK;
    /// The first word of a trailing partition that is not response.
    const MARKER: u32 = 0xFFFF_ACE1;

    type C = (f32, f32);

    struct Fft {
        /// `(cos, sin)` of 2πk/N for k in 0..N/2.
        twiddles: Vec<C>,
        reversed: Vec<u32>,
    }

    fn fft() -> &'static Fft {
        static FFT: OnceLock<Fft> = OnceLock::new();
        FFT.get_or_init(|| {
            let bits = N.trailing_zeros();
            Fft {
                twiddles: (0..N / 2)
                    .map(|k| {
                        let a = 2.0 * std::f64::consts::PI * k as f64 / N as f64;
                        (a.cos() as f32, a.sin() as f32)
                    })
                    .collect(),
                reversed: (0..N as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect(),
            }
        })
    }

    impl Fft {
        /// In place, unnormalized: forward with e^(-2πi kn/N), inverse
        /// with e^(+2πi kn/N).
        fn run(&self, buf: &mut [C], inverse: bool) {
            for i in 0..N {
                let j = self.reversed[i] as usize;
                if i < j {
                    buf.swap(i, j);
                }
            }
            let mut len = 2;
            while len <= N {
                let half = len / 2;
                let step = N / len;
                for start in (0..N).step_by(len) {
                    for j in 0..half {
                        let (c, s) = self.twiddles[j * step];
                        let (wr, wi) = if inverse { (c, s) } else { (c, -s) };
                        let (br, bi) = buf[start + j + half];
                        let t = (br * wr - bi * wi, br * wi + bi * wr);
                        let a = buf[start + j];
                        buf[start + j] = (a.0 + t.0, a.1 + t.1);
                        buf[start + j + half] = (a.0 - t.0, a.1 - t.1);
                    }
                }
                len *= 2;
            }
        }
    }

    pub struct Convolver {
        /// The response's partitions, `N` floats each.
        ir: Vec<f32>,
        /// The last `partitions` input spectra (bins 0..1024, interleaved),
        /// the newest at `pos`.
        ring: Vec<f32>,
        pos: usize,
        partitions: usize,
        work: Vec<C>,
        acc: Vec<C>,
    }

    /// The calling thread's floats too small to be normal taken as zero while it lives (MXCSR's
    /// FTZ and DAZ bits), and put back after: a reverb's tail fading out is made of them, an
    /// x86 processor slows down on them many times over, and the title's mixer thread (where
    /// this runs) has not asked for it.
    struct FlushDenormals(u32);

    impl FlushDenormals {
        fn set() -> Self {
            let mut csr = 0u32;
            // SAFETY: reads this thread's MXCSR through a local word, and writes it back with
            // two bits set.
            unsafe {
                std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr, options(nostack, preserves_flags));
                let flushed = csr | 0x8040;
                std::arch::asm!("ldmxcsr [{}]", in(reg) &flushed, options(nostack, preserves_flags));
            }
            Self(csr)
        }
    }

    impl Drop for FlushDenormals {
        fn drop(&mut self) {
            // SAFETY: writes back the word `set` read.
            unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &self.0, options(nostack, preserves_flags)) };
        }
    }

    impl Convolver {
        /// From the title's impulse response; `None` if it holds no whole
        /// partition of response.
        pub fn new(ir: &[f32]) -> Option<Self> {
            let mut partitions = ir.len() / N;
            if partitions > 0 && ir[(partitions - 1) * N].to_bits() == MARKER {
                partitions -= 1;
            }
            (partitions > 0).then(|| Self {
                ir: ir[..partitions * N].to_vec(),
                ring: vec![0.0; partitions * N],
                pos: 0,
                partitions,
                work: vec![(0.0, 0.0); N],
                acc: vec![(0.0, 0.0); BLOCK],
            })
        }

        /// One block: `output` is the convolution's newest 1024 samples,
        /// scaled by the gain ramping from `gains[0]` to `gains[1]`.
        pub fn process(&mut self, input: &[f32; BLOCK], gains: [f32; 2], output: &mut [f32]) {
            let _flush = FlushDenormals::set();
            let fft = fft();
            let work = &mut self.work;
            // A sample that is not a number would sit in the ring of spectra and come back in
            // every block until the ring turned over, as a stretch of silence or noise in the
            // reverb; it is taken as zero.
            for (w, &x) in work[..BLOCK].iter_mut().zip(input) {
                *w = (if x.is_finite() { x } else { 0.0 }, 0.0);
            }
            work[BLOCK..].fill((0.0, 0.0));
            fft.run(work, false);
            let slot = &mut self.ring[self.pos * N..][..N];
            for (b, &(re, im)) in work[..BLOCK].iter().enumerate() {
                slot[2 * b] = re;
                slot[2 * b + 1] = im;
            }

            self.acc.fill((0.0, 0.0));
            for k in 0..self.partitions {
                let t = (self.pos + self.partitions - k) % self.partitions;
                let x = &self.ring[t * N..][..N];
                let h = &self.ir[k * N..][..N];
                for (b, acc) in self.acc.iter_mut().enumerate() {
                    let (xr, xi) = (x[2 * b], x[2 * b + 1]);
                    let (hr, hi) = (h[2 * b], h[2 * b + 1]);
                    acc.0 += xr * hr - xi * hi;
                    acc.1 += xr * hi + xi * hr;
                }
            }

            work[..BLOCK].copy_from_slice(&self.acc);
            work[BLOCK] = (0.0, 0.0);
            for b in 1..BLOCK {
                let (re, im) = self.acc[b];
                work[N - b] = (re, -im);
            }
            fft.run(work, true);

            let scale = 2.0 / N as f32;
            let [g0, g1] = gains;
            for (i, out) in output[..BLOCK].iter_mut().enumerate() {
                let g = g0 + (g1 - g0) * i as f32 / BLOCK as f32;
                *out = work[BLOCK + i].0 * scale * g;
            }
            self.pos = (self.pos + 1) % self.partitions;
        }
    }
}

/// One block of work.
#[repr(C)]
pub struct Command {
    gains: [f32; 2],
    input: *const f32,
    output: *mut f32,
    reserved: u64,
}

pub extern "system" fn XDspConnectWithMaximumStreamLimit(
    base: *mut c_void,
    base_length: u32,
    ir_seconds: u32,
    max_streams: u32,
    max_channels: u32,
    out: *mut *mut Dsp,
) -> HRESULT {
    if base.is_null()
        || !(0x1_0000..=0x1F40_0000).contains(&base_length)
        || ir_seconds > 0x80
        || max_streams > 0x100
        || max_channels > 2
    {
        return E_INVALIDARG;
    }
    if out.is_null() {
        return E_POINTER;
    }
    tracing::debug!(
        base_length,
        ir_seconds,
        max_streams,
        max_channels,
        "audio DSP: connected"
    );
    let dsp = Box::new(Dsp {
        max_streams,
        active: Mutex::new(0),
    });
    // SAFETY: checked non-null.
    unsafe { out.write(Box::into_raw(dsp)) };
    S_OK
}

pub extern "system" fn XDspDisconnect(dsp: *mut Dsp) -> HRESULT {
    if dsp.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: made by `XDspConnectWithMaximumStreamLimit`; disconnected
    // once, after its streams.
    drop(unsafe { Box::from_raw(dsp) });
    S_OK
}

fn valid(desc: &StreamDesc) -> bool {
    let (kind, options, frames, channels) = (desc.kind, desc.options, desc.frames, desc.channels);
    let shape = if kind == CONVOLUTION {
        (1..=2).contains(&channels)
            && matches!(frames, 0x200 | 0x400)
            && options & NOT_FOR_CONVOLUTION == 0
    } else {
        channels == 1 && matches!(frames, 0x200 | 0x400 | 0x800)
    };
    shape && (options & STEREO_OPTIONS == 0 || channels == 2)
}

pub extern "system" fn XDspActivate(
    dsp: *mut Dsp,
    desc: *const StreamDesc,
    status: *mut *const Status,
    stream: *mut *mut Stream,
) -> HRESULT {
    activate(dsp, desc, status, stream, workers::shared(Kind::Dsp))
}

/// Activates a stream whose convolution runs on `pool`, or where its blocks are submitted if there
/// is none.
fn activate(
    dsp: *mut Dsp,
    desc: *const StreamDesc,
    status: *mut *const Status,
    stream: *mut *mut Stream,
    pool: Option<&'static Workers>,
) -> HRESULT {
    if status.is_null() || stream.is_null() {
        return E_POINTER;
    }
    if dsp.is_null() || desc.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: checked non-null; the title passes its description.
    let desc = unsafe { &*desc };
    if !valid(desc) {
        return E_INVALIDARG;
    }
    let (kind, options, frames, channels) = (desc.kind, desc.options, desc.frames, desc.channels);
    tracing::trace!(
        kind,
        options,
        frames,
        channels,
        "audio DSP stream: activated"
    );
    {
        // SAFETY: a connection from `XDspConnectWithMaximumStreamLimit`.
        let dsp = unsafe { &*dsp };
        let mut active = dsp.active.lock().unwrap_or_else(|e| e.into_inner());
        if *active >= dsp.max_streams {
            return E_OUTOFMEMORY;
        }
        *active += 1;
    }
    let conv = if kind == CONVOLUTION && channels == 1 && frames == conv::BLOCK as u32 {
        let (ir, ir_floats) = (desc.ir, desc.ir_floats);
        // SAFETY: the title's impulse response, `ir_floats` floats, read
        // (copied) here at activation as the hardware takes it.
        let ir = (!ir.is_null() && ir_floats != 0)
            .then(|| unsafe { std::slice::from_raw_parts(ir, ir_floats as usize) });
        ir.and_then(conv::Convolver::new)
    } else {
        None
    };
    // Streams take the workers in turn: the two channels of a reverb are on different ones when
    // there are two.
    static IDS: AtomicU32 = AtomicU32::new(0);
    let convolves = conv.is_some();
    let shared = Arc::new(Shared {
        status: UnsafeCell::new(Status {
            submitted: 0,
            completed: 0,
            reserved: 0,
            result: S_OK,
        }),
        cancelled: AtomicBool::new(false),
    });
    let new = Box::new(Stream {
        dsp,
        shared: Arc::clone(&shared),
        convolves,
        pool: pool.filter(|_| convolves),
        lane: Lane::new(
            IDS.fetch_add(1, Ordering::Relaxed) as usize,
            Core {
                conv,
                frames: desc.frames,
                channels: desc.channels,
                shared,
            },
            run,
        ),
    });
    // SAFETY: checked non-null.
    unsafe {
        status.write(new.shared.status.get().cast_const());
        stream.write(Box::into_raw(new));
    }
    S_OK
}

pub extern "system" fn XDspDeactivate(stream: *mut Stream) -> HRESULT {
    if stream.is_null() {
        return E_INVALIDARG;
    }
    deactivate(stream, DRAIN);
    S_OK
}

/// Frees a stream once its blocks have run, waiting for one that is running on a worker no longer
/// than `wait`.
fn deactivate(stream: *mut Stream, wait: Duration) {
    // SAFETY: made by `XDspActivate`; deactivated once.
    let stream = unsafe { Box::from_raw(stream) };
    // The blocks still to run write into the title's buffers, which it takes back once the stream
    // is deactivated: they run now (here, if no worker has them) and are waited for if one is
    // running. A block that is stuck is not waited for for good; its stream's state stays alive
    // for it, and the blocks behind it leave the title's buffers alone.
    if !stream.lane.settle(Instant::now() + wait) {
        stream.shared.cancelled.store(true, Ordering::Release);
        tracing::error!(
            "audio DSP: a block was still running {}s after its stream was deactivated",
            wait.as_secs()
        );
    }
    // SAFETY: the connection outlives its streams.
    let dsp = unsafe { &*stream.dsp };
    *dsp.active.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
}

/// Submits one block: a mono 1024-frame convolution is queued for its stream's worker, and
/// completes there (`submitted` moves at once, `completed` when the block is done); any other
/// stream's output is silence, written at once. With no workers (`WHISKEY_AUDIO_ASYNC` unset) the
/// convolution is computed here and the block completes before this returns.
///
/// If the previous block of the stream has not completed when the next is submitted, its worker is
/// a whole block behind (held up by the processor): this thread runs what is queued itself, in
/// order. That bounds how far a worker can fall behind the mixer; it cannot promise the title a
/// completed status when it reads one, which it does at a time we do not see.
pub extern "system" fn XDspSubmitCommand(
    stream: *mut Stream,
    command: *const Command,
    ticket: *mut u32,
) -> HRESULT {
    if stream.is_null() || command.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: a stream from `XDspActivate`, the title's command.
    let (stream, command) = unsafe { (&*stream, &*command) };
    let status = stream.shared.status.get();
    // SAFETY: only the submitting thread writes `submitted`.
    let next = unsafe { std::ptr::read_volatile(&raw const (*status).submitted) }.wrapping_add(1);
    let input = (stream.convolves && !command.output.is_null() && !command.input.is_null())
        // SAFETY: the title's input holds one block of the stream (1024 mono frames).
        .then(|| unsafe { command.input.cast::<[f32; conv::BLOCK]>().read_unaligned() });
    let job = Job {
        input,
        gains: command.gains,
        output: command.output,
        ticket: next,
        publish_submitted: stream.pool.is_none(),
    };
    match stream.pool {
        Some(pool) => {
            // SAFETY: the status block is read by title code on other threads.
            unsafe { std::ptr::write_volatile(&raw mut (*status).submitted, next) };
            stream.lane.push(pool, job);
            // SAFETY: as above; `completed` is written by whoever runs the stream's blocks.
            let done = unsafe { std::ptr::read_volatile(&raw const (*status).completed) };
            if next != 1 && done != next.wrapping_sub(1) {
                static TAKEN: AtomicU32 = AtomicU32::new(0);
                if stream.lane.drain() != 0 && TAKEN.fetch_add(1, Ordering::Relaxed) < 5 {
                    tracing::debug!(ticket = next, "audio DSP: block run on the mixer thread, its worker was a block behind");
                }
            }
        }
        None => stream.lane.run_now(job),
    }
    if !ticket.is_null() {
        // SAFETY: optional out parameter.
        unsafe { ticket.write(next) };
    }
    S_OK
}

/// A block, run by whoever holds its stream's lane: the output is written, then the status says the
/// block completed. A block always completes: with an error if it could not be computed.
fn run(core: &mut Core, job: Job) {
    let Job { input, gains, output, ticket, publish_submitted } = job;
    let mut result = S_OK;
    if core.shared.cancelled.load(Ordering::Acquire) {
        result = E_FAIL;
    } else if !output.is_null() {
        match (core.conv.as_mut(), input.as_ref()) {
            (Some(c), Some(block)) => {
                // SAFETY: the title's output buffer holds one block of the stream (1024 mono
                // frames); the input is a private copy, so the two cannot overlap.
                let out = unsafe { std::slice::from_raw_parts_mut(output, conv::BLOCK) };
                if catch_unwind(AssertUnwindSafe(|| c.process(block, gains, out))).is_err() {
                    tracing::error!("audio DSP: convolution panicked; outputting silence and disabling the stream's reverb");
                    out.fill(0.0);
                    core.conv = None;
                    result = E_FAIL;
                }
            }
            _ => {
                let samples = (core.frames * core.channels) as usize;
                // SAFETY: the title's output buffer holds one block of the stream.
                unsafe { std::ptr::write_bytes(output, 0, samples) };
            }
        }
    }
    // The output is written before the status says the command completed.
    fence(Ordering::Release);
    let status = core.shared.status.get();
    // SAFETY: the status block is read by title code on other threads; the lane keeps one thread at
    // a time here, so `completed` only moves forward.
    unsafe {
        if publish_submitted {
            std::ptr::write_volatile(&raw mut (*status).submitted, ticket);
        }
        std::ptr::write_volatile(&raw mut (*status).result, result);
        std::ptr::write_volatile(&raw mut (*status).completed, ticket);
    }
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "dsp",
        dlls: &["chad.dll"],
        exports: vec![
            hle_export!(XDspConnectWithMaximumStreamLimit),
            hle_export!(XDspDisconnect),
            hle_export!(XDspActivate),
            hle_export!(XDspDeactivate),
            hle_export!(XDspSubmitCommand),
        ],
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::conv::{BLOCK, Convolver};
    use super::*;
    use crate::modules::apu::workers::testing::{eventually, hold, pool, running, stall};

    const SOON: Duration = Duration::from_secs(10);

    /// A response of one partition whose every bin is 1: a unit impulse.
    fn impulse() -> Convolver {
        let ir: Vec<f32> = (0..BLOCK).flat_map(|_| [1.0f32, 0.0]).collect();
        Convolver::new(&ir).expect("one partition")
    }

    #[test]
    fn a_sample_that_is_not_a_number_does_not_stay_in_the_reverb() {
        let mut convolver = impulse();
        let mut input = [0.25f32; BLOCK];
        input[3] = f32::NAN;
        input[700] = f32::INFINITY;
        let mut out = vec![0f32; BLOCK];
        convolver.process(&input, [1.0, 1.0], &mut out);
        assert!(out.iter().all(|v| v.is_finite()));
        // The blocks after it, of silence, come back silent: nothing of it was kept.
        for _ in 0..3 {
            convolver.process(&[0.0; BLOCK], [1.0, 1.0], &mut out);
            assert!(out.iter().all(|v| *v == 0.0), "{:?}", out.iter().find(|v| **v != 0.0));
        }
    }

    #[test]
    fn the_floating_point_mode_is_put_back_after_a_block() {
        let read = || {
            let mut csr = 0u32;
            // SAFETY: reads this thread's MXCSR into a local word.
            unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr, options(nostack, preserves_flags)) };
            csr
        };
        let before = read();
        impulse().process(&[0.5; BLOCK], [1.0, 1.0], &mut vec![0f32; BLOCK]);
        assert_eq!(read(), before);
    }

    /// Samples that look like audio, the same for the same seed.
    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    /// A response of three partitions of noise, and the marker partition the title's assets end with.
    fn response() -> Vec<f32> {
        let mut seed = 7;
        let mut ir: Vec<f32> = (0..3 * 2 * BLOCK * 2).map(|_| noise(&mut seed) * 0.05).collect();
        ir.extend(std::iter::once(f32::from_bits(0xFFFF_ACE1)).chain(std::iter::repeat_n(0.0, 2 * BLOCK * 2 - 1)));
        ir
    }

    fn connection() -> Dsp {
        Dsp {
            max_streams: 8,
            active: Mutex::new(0),
        }
    }

    fn open(dsp: &mut Dsp, ir: &[f32], pool: Option<&'static Workers>) -> (*const Status, *mut Stream) {
        let desc = StreamDesc {
            kind: CONVOLUTION,
            options: 0,
            frames: BLOCK as u32,
            channels: 1,
            ir_floats: ir.len() as u32,
            ir: ir.as_ptr(),
        };
        let (mut status, mut stream) = (std::ptr::null(), std::ptr::null_mut());
        assert_eq!(activate(dsp, &desc, &mut status, &mut stream, pool), S_OK);
        (status, stream)
    }

    fn completed(status: *const Status) -> u32 {
        // SAFETY: the status block of a stream that is still active.
        unsafe { std::ptr::read_volatile(&raw const (*status).completed) }
    }

    fn result_of(status: *const Status) -> HRESULT {
        // SAFETY: as above.
        unsafe { std::ptr::read_volatile(&raw const (*status).result) }
    }

    /// The same blocks as the convolver alone computes them, with the gains the tests submit.
    const GAINS: [f32; 2] = [0.5, 1.0];

    fn reference(ir: &[f32], inputs: &[[f32; BLOCK]]) -> Vec<Vec<u32>> {
        let mut convolver = Convolver::new(ir).expect("a response");
        inputs
            .iter()
            .map(|input| {
                let mut out = vec![0f32; BLOCK];
                convolver.process(input, GAINS, &mut out);
                out.iter().map(|v| v.to_bits()).collect()
            })
            .collect()
    }

    fn blocks(count: usize) -> Vec<[f32; BLOCK]> {
        let mut seed = 99;
        (0..count)
            .map(|n| {
                let mut block = [0f32; BLOCK];
                if n % 7 != 6 {
                    block.iter_mut().for_each(|v| *v = noise(&mut seed));
                }
                block
            })
            .collect()
    }

    /// Submits `inputs` to a stream on `pool` (every third in place, as the title may; the others'
    /// input buffers are scribbled on at once) and gives the bits of each block's output once they
    /// are all complete; `paced` waits for each block
    /// before the next, so that the workers (not the thread submitting) are the ones that run
    /// them.
    fn convolve(ir: &[f32], inputs: &[[f32; BLOCK]], pool: Option<&'static Workers>, paced: bool) -> Vec<Vec<u32>> {
        let mut dsp = connection();
        let (status, stream) = open(&mut dsp, ir, pool);
        let mut buffers: Vec<Box<[f32; BLOCK]>> = inputs.iter().map(|b| Box::new(*b)).collect();
        let mut outputs: Vec<Box<[f32; BLOCK]>> = inputs.iter().map(|_| Box::new([9.0; BLOCK])).collect();
        for (n, (input, output)) in buffers.iter_mut().zip(outputs.iter_mut()).enumerate() {
            let in_place = n % 3 == 2;
            let command = Command {
                gains: GAINS,
                input: input.as_ptr(),
                output: if in_place { input.as_mut_ptr() } else { output.as_mut_ptr() },
                reserved: 0,
            };
            let mut ticket = 0;
            assert_eq!(XDspSubmitCommand(stream, &command, &mut ticket), S_OK);
            assert_eq!(ticket, n as u32 + 1);
            if pool.is_none() {
                assert_eq!(completed(status), ticket, "a block completes when submitted without workers");
            }
            if paced {
                assert!(eventually(SOON, || completed(status) == ticket), "block {n} did not complete");
            }
            if !in_place {
                // The title takes its input buffer back as soon as the command is submitted: what
                // the block is computed from is a copy.
                input.fill(f32::NAN);
            }
        }
        assert!(eventually(SOON, || completed(status) == inputs.len() as u32), "the blocks did not complete");
        assert_eq!(result_of(status), S_OK);
        let bits = buffers
            .iter()
            .zip(&outputs)
            .enumerate()
            .map(|(n, (input, output))| {
                let block: &[f32; BLOCK] = if n % 3 == 2 { input } else { output };
                block.iter().map(|v| v.to_bits()).collect()
            })
            .collect();
        assert_eq!(XDspDeactivate(stream), S_OK);
        assert_eq!(*dsp.active.lock().unwrap(), 0);
        bits
    }

    #[test]
    fn the_convolution_on_workers_is_the_synchronous_one_bit_for_bit() {
        let ir = response();
        let inputs = blocks(40);
        let expected = reference(&ir, &inputs);
        assert!(expected.iter().any(|b| b.iter().any(|&v| f32::from_bits(v) != 0.0)), "the blocks make sound");
        assert!(convolve(&ir, &inputs, None, false) == expected, "synchronous");
        let workers = pool(2);
        assert!(convolve(&ir, &inputs, Some(workers), true) == expected, "on workers, one block at a time");
        assert_eq!(workers.jobs_run(), inputs.len() as u64, "the workers computed every block");
        assert!(convolve(&ir, &inputs, Some(pool(4)), false) == expected, "on workers, all at once");
    }

    #[test]
    fn a_block_a_whole_block_late_is_computed_by_the_mixer_thread_in_order() {
        let ir = response();
        let inputs = blocks(3);
        let expected = reference(&ir, &inputs);
        let workers = pool(1);
        let held = stall(workers, 0);
        let mut dsp = connection();
        let (status, stream) = open(&mut dsp, &ir, Some(workers));
        let mut outputs: Vec<Vec<f32>> = inputs.iter().map(|_| vec![9.0; BLOCK]).collect();
        let submit = |n: usize, out: &mut Vec<f32>| {
            let command = Command {
                gains: GAINS,
                input: inputs[n].as_ptr(),
                output: out.as_mut_ptr(),
                reserved: 0,
            };
            assert_eq!(XDspSubmitCommand(stream, &command, std::ptr::null_mut()), S_OK);
        };
        // The worker is held: the first block waits, and says so in the status.
        submit(0, &mut outputs[0]);
        assert_eq!(completed(status), 0);
        // The next submission finds the first still not complete a block later and runs both.
        submit(1, &mut outputs[1]);
        assert_eq!(completed(status), 2);
        let bits = |out: &[f32]| out.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&outputs[0]), expected[0], "the first block was computed first");
        assert_eq!(bits(&outputs[1]), expected[1]);
        // A block submitted when the one before is complete is left to the worker.
        submit(2, &mut outputs[2]);
        assert_eq!(completed(status), 2, "left for the worker, which is held");
        held.release();
        assert!(eventually(SOON, || completed(status) == 3));
        assert_eq!(bits(&outputs[2]), expected[2]);
        assert_eq!(XDspDeactivate(stream), S_OK);
    }

    #[test]
    fn deactivating_a_stream_runs_what_is_queued_and_does_not_wait_for_a_held_worker() {
        let ir = response();
        let inputs = blocks(2);
        let expected = reference(&ir, &inputs);
        let workers = pool(1);
        let held = stall(workers, 0);
        let mut dsp = connection();
        let (_, stream) = open(&mut dsp, &ir, Some(workers));
        let mut out = vec![9.0f32; BLOCK];
        let command = Command {
            gains: GAINS,
            input: inputs[0].as_ptr(),
            output: out.as_mut_ptr(),
            reserved: 0,
        };
        assert_eq!(XDspSubmitCommand(stream, &command, std::ptr::null_mut()), S_OK);
        let begun = Instant::now();
        assert_eq!(XDspDeactivate(stream), S_OK);
        assert!(begun.elapsed() < Duration::from_secs(1), "deactivating waited for the held worker");
        // The title takes its buffers back after this: the block is already in them.
        assert_eq!(out.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), expected[0]);
        assert_eq!(*dsp.active.lock().unwrap(), 0);
        held.release();
    }

    #[test]
    fn deactivating_a_stream_whose_block_is_running_waits_only_until_the_deadline_and_cancels_the_rest() {
        let ir = response();
        let inputs = blocks(2);
        let workers = pool(1);
        let mut dsp = connection();
        let (status, stream) = open(&mut dsp, &ir, Some(workers));
        // SAFETY: the stream just activated.
        let lane = Arc::clone(&unsafe { &*stream }.lane);
        let mut outputs = vec![vec![9.0f32; BLOCK]; 2];
        // The worker takes the first block's lane and stops at its state, which this test holds:
        // the block is running, as far as anything else can tell, and cannot be taken over.
        let hold = hold(&lane);
        for (n, (input, output)) in inputs.iter().zip(outputs.iter_mut()).enumerate() {
            let command = Command {
                gains: GAINS,
                input: input.as_ptr(),
                output: output.as_mut_ptr(),
                reserved: 0,
            };
            assert_eq!(XDspSubmitCommand(stream, &command, std::ptr::null_mut()), S_OK);
            if n == 0 {
                // The worker has the lane (the second submission, finding the first block late,
                // would otherwise try to take it over, and stop at the state held here).
                assert!(eventually(SOON, || running(&lane)));
            }
        }
        let begun = Instant::now();
        deactivate(stream, Duration::from_millis(50));
        let waited = begun.elapsed();
        assert!(waited >= Duration::from_millis(50) && waited < Duration::from_secs(5), "{waited:?}");
        assert_eq!(*dsp.active.lock().unwrap(), 0);
        // The block the worker had and the one behind it give up, and leave the buffers alone; the
        // stream's state is still alive for them (the test's lane keeps it).
        drop(hold);
        assert!(eventually(SOON, || lane.is_idle()));
        assert!(outputs.iter().all(|out| out.iter().all(|v| *v == 9.0)));
        assert_eq!((completed(status), result_of(status)), (2, E_FAIL));
    }

    #[test]
    fn a_stream_that_is_not_a_convolution_completes_at_once_with_silence_even_with_workers() {
        let mut dsp = connection();
        let desc = StreamDesc {
            kind: CONVOLUTION,
            options: 0,
            frames: 0x200,
            channels: 1,
            ir_floats: 0,
            ir: std::ptr::null(),
        };
        let (mut status, mut stream) = (std::ptr::null(), std::ptr::null_mut());
        assert_eq!(activate(&mut dsp, &desc, &mut status, &mut stream, Some(pool(1))), S_OK);
        let mut out = vec![1.0f32; 0x200];
        let command = Command {
            gains: [1.0, 1.0],
            // Not a block of the stream's size: it is never read.
            input: std::ptr::null(),
            output: out.as_mut_ptr(),
            reserved: 0,
        };
        let mut ticket = 0;
        assert_eq!(XDspSubmitCommand(stream, &command, &mut ticket), S_OK);
        assert_eq!((ticket, completed(status)), (1, 1));
        assert!(out.iter().all(|v| *v == 0.0));
        assert_eq!(XDspDeactivate(stream), S_OK);
    }

    #[test]
    fn a_block_of_a_stream_that_gave_up_completes_with_an_error_and_leaves_the_buffer_alone() {
        let shared = Arc::new(Shared {
            status: UnsafeCell::new(Status {
                submitted: 0,
                completed: 0,
                reserved: 0,
                result: S_OK,
            }),
            cancelled: AtomicBool::new(true),
        });
        let mut core = Core {
            conv: Convolver::new(&response()),
            frames: BLOCK as u32,
            channels: 1,
            shared: Arc::clone(&shared),
        };
        let mut out = vec![9.0f32; BLOCK];
        run(
            &mut core,
            Job {
                input: Some([0.5; BLOCK]),
                gains: [1.0, 1.0],
                output: out.as_mut_ptr(),
                ticket: 1,
                publish_submitted: false,
            },
        );
        assert!(out.iter().all(|v| *v == 9.0));
        assert_eq!((completed(shared.status.get()), result_of(shared.status.get())), (1, E_FAIL));
    }
}
