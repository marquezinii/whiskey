//! The console's audio decoder (`xapu.dll`): Opus packets in, float PCM out.
//!
//! A title connects once for one kind of processing, gets a block of memory
//! for its packets and output, and then queues per-stream commands
//! (activate, process, reset, deactivate) and dequeues one result per
//! command. Each stream's commands run in order on a worker thread
//! ([`workers`]: a few threads that the streams share, a stream always on the same
//! one), off the title's audio thread; results are dequeued in the
//! order of the commands, a result being there once its command has run (a
//! dequeue before that finds none yet, which titles poll for, and the event a
//! command asked for is set when its result is ready). With
//! no `WHISKEY_AUDIO_ASYNC=1` (the default) a command runs where it is queued, and its result is
//! ready at once.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::alloc::Layout;
use std::cell::{RefCell, UnsafeCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use opus_pure::OpusDecoder;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};

use super::xasync::E_INVALIDARG;
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleModule, hle_export};

pub(super) mod workers;
use workers::{Kind, Lane, Workers};

const E_FAIL: HRESULT = 0x8000_4005_u32 as i32;
const E_NOTIMPL: HRESULT = 0x8000_4001_u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000E_u32 as i32;
const QUEUE_FULL: HRESULT = 0x8AC8_1000_u32 as i32;
/// No result yet, which titles poll for.
pub(crate) const PENDING_RESULTS: HRESULT = 0x8AC8_1001_u32 as i32;
const INVALID_COMMAND: HRESULT = 0x8AC8_1002_u32 as i32;
const INVALID_STREAM: HRESULT = 0x8AC8_1003_u32 as i32;
const ALREADY_ACTIVE: HRESULT = 0x8AC8_1005_u32 as i32;
const BAD_PACKET: HRESULT = 0x8AC8_1008_u32 as i32;

/// Processing kinds; only plain decoding is implemented.
const DECODE_OPUS: u32 = 1;

const ACTIVATE: u32 = 1;
const DEACTIVATE: u32 = 2;
const PROCESS: u32 = 3;
const NOTIFY: u32 = 4;
const RESET: u32 = 5;

/// Command option: signal the connection's event when the result is ready.
const SIGNAL: u32 = 1;
/// Connect options.
const DEINTERLEAVED_OUTPUT: u32 = 4;
const RESULT_EVENT: u32 = 8;

/// The longest Opus packet duration at 48 kHz (120 ms).
const MAX_FRAMES: usize = 5760;

#[repr(C)]
pub struct ConnectInput {
    process: u32,
    streams: u32,
    commands_per_stream: u32,
    memory: u32,
    frames_per_output: u32,
    options: u32,
}

#[repr(C)]
pub struct ConnectOutput {
    memory: *mut c_void,
    result_event: HANDLE,
}

/// What every command starts with, and what its result echoes.
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct CommandId {
    kind: u32,
    stream: u32,
    sequence: u32,
    options: u32,
    context: u64,
}

#[repr(C, packed)]
struct Activate {
    id: CommandId,
    channels: u32,
    init_length: u32,
    init: *const c_void,
    start_pitch: f32,
    processing_length: u32,
    processing: *mut c_void,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Process {
    id: CommandId,
    pitch_ramp: f32,
    target_pitch: f32,
    first_frame: u32,
    frame_count: u32,
    input_length: u32,
    input: *const u8,
    output_length: u32,
    output: *mut u8,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct ApuResult {
    id: CommandId,
    state: u32,
    state_data: u64,
    usec: u64,
    error: HRESULT,
    frames: u32,
    output_length: u32,
    output: *mut u8,
    pitch: f32,
    input_length: u32,
    input: *const u8,
}

// SAFETY: the raw pointers are title addresses carried through, never
// dereferenced after the result is made.
unsafe impl Send for ApuResult {}

/// How long a result may wait for its worker before the thread asking for it runs the stream's
/// commands itself (the synchronous path): a block of the title's mixer is 5.3 ms, and a packet
/// decodes in well under a millisecond, so a worker that has not started one by now is held up
/// by the processor and the mixer is better off doing it.
const STARVED: Duration = Duration::from_millis(2);
/// How long disconnecting waits for a command running on a worker before it gives up on
/// freeing the connection's memory under it.
const DRAIN: Duration = Duration::from_secs(5);

pub struct Connection {
    memory: *mut u8,
    layout: Layout,
    per_stream: u32,
    /// Where commands run; `None` runs each where it is queued.
    pool: Option<&'static Workers>,
    starved: Duration,
    ctx: Arc<Ctx>,
    /// One per stream: its decoder and its commands, in order.
    lanes: Box<[Arc<Lane<StreamState, Job>>]>,
    state: Mutex<State>,
}

/// What the commands of every stream share, and so what outlives the connection while a worker
/// still holds a command.
struct Ctx {
    /// The result event, as an address so that the commands can be sent between threads.
    event: usize,
    options: u32,
    /// Commands run on workers: a result can then be ready after one that was queued earlier
    /// than it.
    asynchronous: bool,
    /// One per command the title may have queued: `streams * commands_per_stream`.
    slots: Box<[Slot]>,
    /// Results that asked for the event, are ready, and have not been dequeued.
    owed: AtomicU32,
    /// Disconnecting gave up waiting: commands still queued give an error without touching the
    /// title's memory.
    cancelled: AtomicBool,
}

impl Drop for Ctx {
    fn drop(&mut self) {
        if self.event != 0 {
            // SAFETY: our event, closed once, when the last command that could set it is gone.
            unsafe { CloseHandle(self.event as HANDLE) };
        }
    }
}

/// The room for one command's result, from its being queued until it is dequeued.
struct Slot {
    done: AtomicBool,
    signal: AtomicBool,
    result: UnsafeCell<ApuResult>,
}

// SAFETY: `enqueue` initializes a free slot before the one job that fills it exists; only that job
// writes `result`, and publishes it with a Release store of `done`; `dequeue` reads it after an
// Acquire load of true and frees the slot, under the connection's lock. A slot is not reused until
// then, and no one else reads the cell.
unsafe impl Sync for Slot {}

/// A stream's decoder; it lives on the stream's lane, where only the running command touches it.
struct StreamState {
    decoder: Option<OpusDecoder>,
    ctx: Arc<Ctx>,
}

// The lane moves a stream's decoder between the threads that run its commands.
const _: fn() = || {
    fn is_send<T: Send>() {}
    is_send::<OpusDecoder>();
};

enum Command {
    Activate { channels: u32 },
    Deactivate,
    Reset,
    Notify,
    Process(Process),
}

struct Job {
    slot: u32,
    command: Command,
}

// SAFETY: a `Process` carries the addresses of buffers in the title's connection memory, which
// disconnecting leaves in place until every command has run (or leaks it, if one cannot be waited
// for).
unsafe impl Send for Job {}

struct State {
    /// Results not yet dequeued, per stream.
    queued: Vec<u32>,
    /// The commands queued and not yet dequeued, in order.
    results: VecDeque<Entry>,
    /// Slots free to take a command.
    free: Vec<u32>,
    commands: u32,
    dequeued: u32,
}

struct Entry {
    slot: u32,
    stream: u32,
    queued_at: Instant,
}

fn lock(c: &Connection) -> std::sync::MutexGuard<'_, State> {
    c.state.lock().unwrap_or_else(|e| e.into_inner())
}

fn blank(id: CommandId) -> ApuResult {
    ApuResult {
        id,
        state: 0,
        state_data: 0,
        usec: 0,
        error: S_OK,
        frames: 0,
        output_length: 0,
        output: std::ptr::null_mut(),
        pitch: 1.0,
        input_length: 0,
        input: std::ptr::null(),
    }
}

pub extern "system" fn XApuConnect(
    input: *const ConnectInput,
    output: *mut ConnectOutput,
    handle: *mut *mut Connection,
) -> HRESULT {
    if input.is_null() || output.is_null() || handle.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: checked non-null.
    let input = unsafe { &*input };
    match connect(input, workers::shared(Kind::Apu), STARVED) {
        Ok((connection, out)) => {
            // SAFETY: checked non-null.
            unsafe {
                output.write(out);
                handle.write(Box::into_raw(connection));
            }
            S_OK
        }
        Err(error) => error,
    }
}

/// A connection whose commands run on `pool`, or where they are queued if there is none.
fn connect(
    input: &ConnectInput,
    pool: Option<&'static Workers>,
    starved: Duration,
) -> Result<(Box<Connection>, ConnectOutput), HRESULT> {
    if !(1..=500).contains(&input.streams)
        || !(1..=16).contains(&input.commands_per_stream)
        || input.memory == 0
    {
        return Err(E_INVALIDARG);
    }
    if input.process != DECODE_OPUS {
        // shortcut: rate conversion (decode-convert, PCM convert) is not
        // implemented; add a resampler if a title connects for it.
        tracing::warn!(
            process = input.process,
            "audio decoder: processing kind not implemented"
        );
        return Err(E_NOTIMPL);
    }
    if input.frames_per_output != 0 {
        return Err(E_INVALIDARG);
    }
    let Ok(layout) = Layout::from_size_align(input.memory as usize, 16) else {
        return Err(E_INVALIDARG);
    };
    // SAFETY: non-zero size.
    let memory = unsafe { std::alloc::alloc_zeroed(layout) };
    if memory.is_null() {
        return Err(E_OUTOFMEMORY);
    }
    let event = if input.options & RESULT_EVENT != 0 {
        // SAFETY: plain auto-reset event, no name.
        unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) }
    } else {
        std::ptr::null_mut()
    };
    let streams = input.streams as usize;
    let commands = streams * input.commands_per_stream as usize;
    tracing::debug!(
        streams,
        memory = input.memory,
        options = input.options,
        asynchronous = pool.is_some(),
        "audio decoder: connected"
    );
    let ctx = Arc::new(Ctx {
        event: event as usize,
        options: input.options,
        asynchronous: pool.is_some(),
        slots: (0..commands)
            .map(|_| Slot {
                done: AtomicBool::new(false),
                signal: AtomicBool::new(false),
                result: UnsafeCell::new(blank(CommandId { kind: 0, stream: 0, sequence: 0, options: 0, context: 0 })),
            })
            .collect(),
        owed: AtomicU32::new(0),
        cancelled: AtomicBool::new(false),
    });
    let lanes = (0..streams)
        .map(|stream| {
            Lane::new(
                stream,
                StreamState {
                    decoder: None,
                    ctx: Arc::clone(&ctx),
                },
                run,
            )
        })
        .collect();
    let connection = Box::new(Connection {
        memory,
        layout,
        per_stream: input.commands_per_stream,
        pool,
        starved,
        ctx,
        lanes,
        state: Mutex::new(State {
            queued: vec![0; streams],
            results: VecDeque::with_capacity(commands),
            free: (0..commands as u32).rev().collect(),
            commands: 0,
            dequeued: 0,
        }),
    });
    Ok((
        connection,
        ConnectOutput {
            memory: memory.cast(),
            result_event: event,
        },
    ))
}

pub extern "system" fn XApuDisconnect(handle: *mut Connection) -> HRESULT {
    if handle.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: made by `XApuConnect`; disconnected once.
    disconnect(unsafe { Box::from_raw(handle) }, DRAIN);
    S_OK
}

/// Runs what is still queued (here, if a worker has not started it) and waits for what a worker is
/// running, up to `wait`, then frees the connection. A command that is still running after that
/// holds its stream, its result event and the connection's memory (its packet and output are in
/// it): they are left alone rather than freed under it, and the commands behind it will not touch
/// the title's memory.
fn disconnect(connection: Box<Connection>, wait: Duration) {
    let deadline = Instant::now() + wait;
    let mut settled = true;
    for lane in connection.lanes.iter() {
        settled &= lane.settle(deadline);
    }
    if settled {
        // SAFETY: allocated in `connect` with this layout; no command is running or queued.
        unsafe { std::alloc::dealloc(connection.memory, connection.layout) };
    } else {
        connection.ctx.cancelled.store(true, Ordering::Release);
        tracing::error!(
            "audio decoder: a command was still running {}s after disconnecting; its memory is left in place",
            wait.as_secs()
        );
    }
}

pub extern "system" fn XApuEnqueueCommand(
    handle: *mut Connection,
    command: *const CommandId,
    total: *mut u32,
) -> HRESULT {
    if handle.is_null() || command.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: a connection from `XApuConnect`.
    match enqueue(unsafe { &*handle }, command) {
        Ok(commands) => {
            if !total.is_null() {
                // SAFETY: optional out parameter.
                unsafe { total.write(commands) };
            }
            S_OK
        }
        Err(error) => error,
    }
}

/// Queues a command and gives its place in the results. The slot is taken and the command handed
/// to its stream under the one lock, so that two threads queueing for a stream cannot hand its
/// packet over before its activation, as the results' order says.
fn enqueue(connection: &Connection, command: *const CommandId) -> Result<u32, HRESULT> {
    // SAFETY: every command starts with an id.
    let id = unsafe { command.read_unaligned() };
    let stream = id.stream as usize;
    if stream >= connection.lanes.len() {
        return Err(INVALID_STREAM);
    }
    let mut state = lock(connection);
    if state.queued[stream] >= connection.per_stream {
        return Err(QUEUE_FULL);
    }
    let parsed = match id.kind {
        ACTIVATE => Command::Activate {
            // SAFETY: an activate command is this struct.
            channels: unsafe { command.cast::<Activate>().read_unaligned() }.channels,
        },
        DEACTIVATE => Command::Deactivate,
        RESET => Command::Reset,
        NOTIFY => Command::Notify,
        // SAFETY: a process command is this struct.
        PROCESS => Command::Process(unsafe { command.cast::<Process>().read_unaligned() }),
        _ => return Err(INVALID_COMMAND),
    };
    // There is always one: each stream holds fewer than `per_stream` slots here.
    let Some(slot) = state.free.pop() else {
        return Err(QUEUE_FULL);
    };
    let place = &connection.ctx.slots[slot as usize];
    // SAFETY: a free slot, which no job holds yet.
    unsafe { place.result.get().write(blank(id)) };
    place.signal.store(id.options & SIGNAL != 0, Ordering::Relaxed);
    place.done.store(false, Ordering::Relaxed);
    state.queued[stream] += 1;
    state.commands = state.commands.wrapping_add(1);
    state.results.push_back(Entry {
        slot,
        stream: id.stream,
        queued_at: Instant::now(),
    });
    let commands = state.commands;
    let job = Job { slot, command: parsed };
    let lane = &connection.lanes[stream];
    match connection.pool {
        Some(pool) => lane.push(pool, job),
        // Before the lock is let go, as it always was: nothing else reads this stream's result
        // until then.
        None => lane.run_now(job),
    }
    drop(state);
    Ok(commands)
}

/// A command, run by whoever holds its stream's lane. It always gives its result: an error if the
/// command cannot run (the connection gave up, or the decoder panicked), never none.
fn run(stream: &mut StreamState, job: Job) {
    let StreamState { decoder, ctx } = stream;
    let slot = &ctx.slots[job.slot as usize];
    // SAFETY: this job owns the unpublished result (see `Slot`).
    let mut result = unsafe { slot.result.get().read() };
    let signal = slot.signal.load(Ordering::Relaxed);
    if ctx.cancelled.load(Ordering::Acquire) {
        result.error = E_FAIL;
    } else {
        let ran = catch_unwind(AssertUnwindSafe(|| execute(decoder, ctx.options, job.command, &mut result)));
        if ran.is_err() {
            let stream = result.id.stream;
            tracing::error!(stream, "audio decoder: a command panicked; the stream is deactivated");
            *decoder = None;
            result.error = E_FAIL;
        }
    }
    // SAFETY: final access by this job, before it publishes `done`.
    unsafe { slot.result.get().write(result) };
    if signal {
        ctx.owed.fetch_add(1, Ordering::AcqRel);
    }
    slot.done.store(true, Ordering::Release);
    // A result held back by an earlier one that was slower has the event when that one is done: it
    // asked for it, the title woke, found the slower one not ready and went back to waiting.
    if ctx.event != 0 && (signal || (ctx.asynchronous && ctx.owed.load(Ordering::Acquire) != 0)) {
        // SAFETY: our event, closed only when the last command is gone (`Ctx`).
        unsafe { SetEvent(ctx.event as HANDLE) };
    }
}

fn execute(decoder: &mut Option<OpusDecoder>, options: u32, command: Command, result: &mut ApuResult) {
    let stream = result.id.stream as usize;
    match command {
        Command::Activate { channels } => {
            tracing::trace!(stream, channels, "Opus stream: activated");
            result.error = if decoder.is_some() {
                ALREADY_ACTIVE
            } else {
                match OpusDecoder::new(48_000, channels as usize) {
                    Ok(d) if (1..=2).contains(&channels) => {
                        *decoder = Some(d);
                        S_OK
                    }
                    _ => {
                        odd("Opus stream: activation refused", stream, format_args!("channels={channels}"));
                        E_INVALIDARG
                    }
                }
            };
        }
        Command::Deactivate => *decoder = None,
        Command::Reset => {
            if let Some(d) = decoder {
                let _ = d.reset_state();
            }
        }
        Command::Notify => {}
        Command::Process(command) => match decoder {
            Some(d) => PCM.with_borrow_mut(|pcm| process(d, options, &command, pcm, result)),
            None => {
                odd("Opus stream: packet for a stream not active", stream, format_args!(""));
                result.error = INVALID_STREAM;
            }
        },
    }
}

thread_local! {
    /// The samples of the packet being decoded, kept by the thread that decodes: a packet is up
    /// to 120 ms of two channels, and a buffer made for each one was the decoder's biggest
    /// allocation. Only what is decoded is read back, so it is not cleared.
    static PCM: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// Decodes one packet into the command's output buffer, keeping the frames
/// from `first_frame` on, at most `frame_count` of them.
fn process(decoder: &mut OpusDecoder, options: u32, command: &Process, pcm: &mut Vec<f32>, result: &mut ApuResult) {
    let channels = decoder.channels();
    let (input, input_length) = (command.input, command.input_length);
    let (output, output_length) = (command.output, command.output_length);
    result.input = input;
    result.input_length = input_length;
    result.output = output;
    if input.is_null() || output.is_null() || input_length == 0 {
        result.error = E_INVALIDARG;
        return;
    }
    // SAFETY: the title's packet in its connection memory.
    let packet = unsafe { std::slice::from_raw_parts(input, input_length as usize) };
    let needed = MAX_FRAMES * channels;
    if pcm.len() < needed {
        pcm.resize(needed, 0.0);
    }
    let decoded = match decoder.decode(packet, MAX_FRAMES, &mut pcm[..needed]) {
        Ok(n) => n,
        Err(e) => {
            odd("Opus stream: packet did not decode", command.id.stream as usize, format_args!("bytes={input_length} {e:?}"));
            result.error = BAD_PACKET;
            return;
        }
    };
    let first = (command.first_frame as usize).min(decoded);
    let frames = (decoded - first)
        .min(command.frame_count as usize)
        .min(output_length as usize / (4 * channels));
    let kept = &pcm[first * channels..(first + frames) * channels];
    // SAFETY: the title's output buffer holds `output_length` bytes.
    let out = unsafe { std::slice::from_raw_parts_mut(output.cast::<f32>(), frames * channels) };
    if options & DEINTERLEAVED_OUTPUT != 0 && channels == 2 {
        for (i, frame) in kept.as_chunks::<2>().0.iter().enumerate() {
            (out[i], out[frames + i]) = (frame[0], frame[1]);
        }
    } else {
        out.copy_from_slice(kept);
    }
    result.frames = frames as u32;
    result.output_length = (frames * channels * 4) as u32;
    if frames == 0 {
        odd(
            "Opus stream: packet gave no frames",
            command.id.stream as usize,
            format_args!(
                "decoded={decoded} first_frame={} frame_count={} output_bytes={output_length}",
                { command.first_frame },
                { command.frame_count }
            ),
        );
    }
}

/// TEMPORARY (phone audio): the first few of each kind of Opus command that gives the title no
/// sound, which the title is otherwise told only by a result's error or length.
fn odd(what: &'static str, stream: usize, detail: std::fmt::Arguments) {
    static SAID: Mutex<Vec<(&'static str, u32)>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let count = match said.iter_mut().find(|(w, _)| *w == what) {
        Some((_, n)) => n,
        None => {
            said.push((what, 0));
            &mut said.last_mut().expect("pushed").1
        }
    };
    *count += 1;
    if *count <= 20 || count.is_power_of_two() {
        tracing::debug!(stream, count = *count, "{what}: {detail}");
    }
}

/// The stream whose command is the next result, when its result is not ready and has been waiting
/// for a worker longer than [`STARVED`]: the thread asking for results runs that stream's commands
/// itself (the synchronous path), in order, so that a worker held up cannot hold a result back.
fn starved_stream(connection: &Connection, state: &State) -> Option<usize> {
    connection.pool?;
    let front = state.results.front()?;
    let ready = connection.ctx.slots[front.slot as usize].done.load(Ordering::Acquire);
    (!ready && front.queued_at.elapsed() >= connection.starved).then_some(front.stream as usize)
}

/// Runs the stream's queued commands here if no worker is running them.
fn take_over(connection: &Connection, stream: usize) {
    static TAKEN: AtomicU32 = AtomicU32::new(0);
    if connection.lanes[stream].drain() != 0 && TAKEN.fetch_add(1, Ordering::Relaxed) < 5 {
        tracing::debug!(stream, "audio decoder: commands run by the thread that asked for their results, their worker was late");
    }
}

pub extern "system" fn XApuDequeueResult(handle: *mut Connection, out: *mut ApuResult) -> HRESULT {
    if handle.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: a connection from `XApuConnect`.
    let connection = unsafe { &*handle };
    let mut taken_over = false;
    loop {
        let mut state = lock(connection);
        let Some(front) = state.results.front() else {
            return PENDING_RESULTS;
        };
        let slot = &connection.ctx.slots[front.slot as usize];
        if slot.done.load(Ordering::Acquire) {
            let Entry { slot: index, stream, .. } = state.results.pop_front().expect("checked front");
            if slot.signal.load(Ordering::Relaxed) {
                connection.ctx.owed.fetch_sub(1, Ordering::AcqRel);
            }
            // SAFETY: `done` was acquired: the job's result is published and the job is finished.
            let result = unsafe { slot.result.get().read() };
            state.queued[stream as usize] -= 1;
            state.dequeued = state.dequeued.wrapping_add(1);
            state.free.push(index);
            // SAFETY: the title passes room for one result.
            unsafe { out.write_unaligned(result) };
            return S_OK;
        }
        let late = if taken_over { None } else { starved_stream(connection, &state) };
        drop(state);
        let Some(stream) = late else {
            return PENDING_RESULTS;
        };
        take_over(connection, stream);
        taken_over = true;
    }
}

pub extern "system" fn XApuGetResultCount(handle: *mut Connection, total: *mut u32) -> u32 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: a connection from `XApuConnect`.
    let connection = unsafe { &*handle };
    let late = starved_stream(connection, &lock(connection));
    if let Some(stream) = late {
        take_over(connection, stream);
    }
    let state = lock(connection);
    if !total.is_null() {
        // SAFETY: optional out parameter.
        unsafe { total.write(state.dequeued) };
    }
    // Only the results that are ready, from the first: the title takes them in order.
    state
        .results
        .iter()
        .take_while(|e| connection.ctx.slots[e.slot as usize].done.load(Ordering::Acquire))
        .count() as u32
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "apu",
        dlls: &["xapu.dll"],
        exports: vec![
            hle_export!(XApuConnect),
            hle_export!(XApuDisconnect),
            hle_export!(XApuEnqueueCommand),
            hle_export!(XApuDequeueResult),
            hle_export!(XApuGetResultCount),
        ],
    }
}

#[cfg(test)]
mod tests {
    use std::mem::MaybeUninit;

    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    use super::workers::testing::{eventually, hold, pool, running, stall};
    use super::*;

    const SOON: Duration = Duration::from_secs(10);
    /// What an output buffer holds until a decoded packet is written into it.
    const UNTOUCHED: f32 = 9.0;
    const OUTPUT_FLOATS: usize = 960 * 2;

    #[derive(Debug, PartialEq)]
    struct Outcome {
        stream: u32,
        sequence: u32,
        kind: u32,
        error: HRESULT,
        frames: u32,
        output_length: u32,
        output: Vec<u32>,
    }

    /// A 20 ms fullband CELT packet of noise, which decodes whatever its bytes are.
    fn packet(stereo: bool, seed: u32) -> Vec<u8> {
        let mut state = seed;
        let mut bytes = vec![0xF8 | (u8::from(stereo) << 2)];
        bytes.extend((0..60).map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        }));
        bytes
    }

    enum Step {
        Activate(u32, u32),
        Process(u32, usize),
        Reset(u32),
        Deactivate(u32),
        Notify(u32),
    }

    fn id(kind: u32, stream: u32, sequence: u32, options: u32) -> CommandId {
        CommandId {
            kind,
            stream,
            sequence,
            options,
            context: 0,
        }
    }

    fn connect_input(streams: u32, per_stream: u32, options: u32) -> ConnectInput {
        ConnectInput {
            process: DECODE_OPUS,
            streams,
            commands_per_stream: per_stream,
            memory: 64,
            frames_per_output: 0,
            options,
        }
    }

    fn open(
        streams: u32,
        per_stream: u32,
        options: u32,
        pool: Option<&'static Workers>,
        starved: Duration,
    ) -> (Box<Connection>, HANDLE) {
        let (connection, out) = connect(&connect_input(streams, per_stream, options), pool, starved).expect("connected");
        (connection, out.result_event)
    }

    fn queue<T>(connection: &Connection, command: &T) -> Result<u32, HRESULT> {
        enqueue(connection, (command as *const T).cast())
    }

    fn activate_command(stream: u32, sequence: u32, options: u32, channels: u32) -> Activate {
        Activate {
            id: id(ACTIVATE, stream, sequence, options),
            channels,
            init_length: 0,
            init: std::ptr::null(),
            start_pitch: 1.0,
            processing_length: 0,
            processing: std::ptr::null_mut(),
        }
    }

    fn process_command(stream: u32, sequence: u32, options: u32, packet: &[u8], output: &mut [f32]) -> Process {
        Process {
            id: id(PROCESS, stream, sequence, options),
            pitch_ramp: 1.0,
            target_pitch: 1.0,
            first_frame: 0,
            frame_count: 960,
            input_length: packet.len() as u32,
            input: packet.as_ptr(),
            output_length: (output.len() * 4) as u32,
            output: output.as_mut_ptr().cast(),
        }
    }

    fn dequeue(connection: &Connection) -> Result<ApuResult, HRESULT> {
        let mut out = MaybeUninit::<ApuResult>::uninit();
        match XApuDequeueResult(std::ptr::from_ref(connection).cast_mut(), out.as_mut_ptr()) {
            // SAFETY: a successful dequeue wrote the whole result.
            S_OK => Ok(unsafe { out.assume_init() }),
            error => Err(error),
        }
    }

    fn outcome(result: ApuResult, outputs: &[Vec<f32>]) -> Outcome {
        let id = result.id;
        let (error, frames, output_length) = (result.error, result.frames, result.output_length);
        Outcome {
            stream: id.stream,
            sequence: id.sequence,
            kind: id.kind,
            error,
            frames,
            output_length,
            output: outputs
                .get(id.sequence as usize - 1)
                .map(|out| out.iter().map(|v| v.to_bits()).collect())
                .unwrap_or_default(),
        }
    }

    /// Every result of the connection, in the order they come, within `SOON`.
    fn collect(connection: &Connection, count: usize, outputs: &[Vec<f32>]) -> Vec<Outcome> {
        let mut got = Vec::new();
        let deadline = Instant::now() + SOON;
        while got.len() < count {
            match dequeue(connection) {
                Ok(result) => got.push(outcome(result, outputs)),
                Err(PENDING_RESULTS) => {
                    assert!(Instant::now() < deadline, "only {} of {count} results came", got.len());
                    std::thread::sleep(Duration::from_micros(50));
                }
                Err(error) => panic!("dequeue: {error:#x}"),
            }
        }
        got
    }

    /// The steps queued in order on a connection of four streams, and their results.
    fn play(pool: Option<&'static Workers>, steps: &[Step], packets: &[Vec<u8>]) -> Vec<Outcome> {
        let (connection, _) = open(4, 16, DEINTERLEAVED_OUTPUT | RESULT_EVENT, pool, STARVED);
        let mut outputs: Vec<Vec<f32>> = steps.iter().map(|_| vec![UNTOUCHED; OUTPUT_FLOATS]).collect();
        for (n, step) in steps.iter().enumerate() {
            let sequence = n as u32 + 1;
            let options = if n % 3 == 0 { SIGNAL } else { 0 };
            let queued = match *step {
                Step::Activate(stream, channels) => queue(&connection, &activate_command(stream, sequence, options, channels)),
                Step::Process(stream, packet) => {
                    let command = process_command(stream, sequence, options, &packets[packet], &mut outputs[n]);
                    queue(&connection, &command)
                }
                Step::Reset(stream) => queue(&connection, &id(RESET, stream, sequence, options)),
                Step::Deactivate(stream) => queue(&connection, &id(DEACTIVATE, stream, sequence, options)),
                Step::Notify(stream) => queue(&connection, &id(NOTIFY, stream, sequence, options)),
            };
            assert_eq!(queued, Ok(sequence));
        }
        let got = collect(&connection, steps.len(), &outputs);
        assert_eq!(dequeue(&connection).err(), Some(PENDING_RESULTS));
        disconnect(connection, DRAIN);
        got
    }

    fn scenario() -> (Vec<Step>, Vec<Vec<u8>>) {
        let packets = (0..6).map(|n| packet(n % 2 == 1, 100 + n)).collect();
        let steps = vec![
            Step::Activate(0, 1),
            Step::Activate(1, 2),
            Step::Activate(0, 1),
            Step::Process(0, 0),
            Step::Process(1, 1),
            Step::Process(0, 2),
            Step::Process(1, 3),
            Step::Process(2, 0),
            Step::Reset(0),
            Step::Process(0, 4),
            Step::Notify(1),
            Step::Process(1, 5),
            Step::Deactivate(0),
            Step::Process(0, 0),
            Step::Activate(0, 2),
            Step::Process(0, 1),
            Step::Process(1, 3),
            Step::Activate(3, 3),
            Step::Process(3, 1),
        ];
        (steps, packets)
    }

    #[test]
    fn the_results_come_in_the_order_of_the_commands_and_are_the_same_with_or_without_workers() {
        let (steps, packets) = scenario();
        let expected = play(None, &steps, &packets);
        assert_eq!(expected.len(), steps.len());
        let sequences: Vec<u32> = expected.iter().map(|o| o.sequence).collect();
        assert!(sequences.iter().copied().eq(1..=steps.len() as u32), "in the order of the commands");
        let by_sequence = |n: usize| &expected[n - 1];
        assert_eq!(by_sequence(3).error, ALREADY_ACTIVE);
        assert_eq!(by_sequence(8).error, INVALID_STREAM, "a packet for a stream that is not active");
        assert_eq!(by_sequence(14).error, INVALID_STREAM, "and one after deactivating");
        assert_eq!(by_sequence(18).error, E_INVALIDARG, "three channels");
        assert_eq!(by_sequence(19).error, INVALID_STREAM);
        for n in [4, 5, 6, 7, 10, 12, 16, 17] {
            let o = by_sequence(n);
            assert_eq!((o.error, o.frames), (S_OK, 960), "command {n}");
            assert!(o.output.iter().any(|&b| f32::from_bits(b) != UNTOUCHED), "command {n} wrote nothing");
        }
        // Mono packets give 960 floats; stereo, 1920 of two planes.
        assert_eq!(by_sequence(4).output_length, 960 * 4);
        assert_eq!(by_sequence(5).output_length, 960 * 2 * 4);
        for (name, workers) in [("one worker", pool(1)), ("two", pool(2)), ("four", pool(4))] {
            for round in 0..25 {
                let got = play(Some(workers), &steps, &packets);
                assert!(got == expected, "{name}, round {round}: the results differ from the synchronous ones");
            }
        }
    }

    #[test]
    fn a_stream_holds_no_more_commands_than_it_was_connected_for() {
        for workers in [None, Some(pool(2))] {
            let (connection, _) = open(2, 2, 0, workers, STARVED);
            for sequence in 1..=2 {
                assert!(queue(&connection, &id(NOTIFY, 0, sequence, 0)).is_ok());
            }
            assert_eq!(queue(&connection, &id(NOTIFY, 0, 3, 0)), Err(QUEUE_FULL));
            // Another stream has its own room, and the full one gets room back with a result.
            assert!(queue(&connection, &id(NOTIFY, 1, 4, 0)).is_ok());
            assert_eq!(queue(&connection, &id(NOTIFY, 0, 5, 0)), Err(QUEUE_FULL), "and full is not an unknown command");
            assert_eq!(queue(&connection, &id(77, 0, 6, 0)), Err(QUEUE_FULL), "a full stream says so first");
            let first = collect(&connection, 1, &[]);
            assert_eq!(first[0].sequence, 1);
            assert!(queue(&connection, &id(NOTIFY, 0, 7, 0)).is_ok());
            assert_eq!(queue(&connection, &id(77, 1, 8, 0)), Err(INVALID_COMMAND));
            assert_eq!(queue(&connection, &id(NOTIFY, 9, 9, 0)), Err(INVALID_STREAM));
            let rest = collect(&connection, 3, &[]);
            assert_eq!(rest.iter().map(|o| o.sequence).collect::<Vec<_>>(), [2, 4, 7]);
            disconnect(connection, DRAIN);
        }
    }

    #[test]
    fn a_result_waiting_for_a_held_worker_is_decoded_by_the_thread_that_asks_for_it() {
        let workers = pool(1);
        let held = stall(workers, 0);
        let (connection, _) = open(1, 4, 0, Some(workers), Duration::from_millis(5));
        let packet = packet(false, 5);
        let mut output = vec![UNTOUCHED; OUTPUT_FLOATS];
        assert!(queue(&connection, &activate_command(0, 1, 0, 1)).is_ok());
        let command = process_command(0, 2, 0, &packet, &mut output);
        assert!(queue(&connection, &command).is_ok());
        // Right away the worker has not done it, and the thread asking has not waited long enough
        // to do it for the worker.
        assert_eq!(dequeue(&connection).err(), Some(PENDING_RESULTS));
        assert_eq!(XApuGetResultCount(std::ptr::from_ref(&*connection).cast_mut(), std::ptr::null_mut()), 0);
        // Then it does, in order, with the worker still held.
        let got = collect(&connection, 2, &[]);
        assert_eq!((got[0].sequence, got[0].error), (1, S_OK));
        assert_eq!((got[1].sequence, got[1].error, got[1].frames), (2, S_OK, 960));
        assert_eq!(workers.jobs_run(), 0, "the worker was held the whole time");
        assert_ne!(output[0], UNTOUCHED);
        held.release();
        disconnect(connection, DRAIN);
    }

    #[test]
    fn disconnecting_runs_the_commands_a_held_worker_has_not_started_and_does_not_wait_for_it() {
        let workers = pool(1);
        let held = stall(workers, 0);
        let (connection, _) = open(1, 8, 0, Some(workers), Duration::from_secs(3600));
        let packets = [packet(false, 1), packet(false, 2)];
        let mut outputs = vec![vec![UNTOUCHED; OUTPUT_FLOATS]; 2];
        assert!(queue(&connection, &activate_command(0, 1, 0, 1)).is_ok());
        for (n, out) in outputs.iter_mut().enumerate() {
            let command = process_command(0, n as u32 + 2, 0, &packets[n], out);
            assert!(queue(&connection, &command).is_ok());
        }
        assert_eq!(outputs[0][0], UNTOUCHED, "nothing has run: the worker is held");
        let begun = Instant::now();
        disconnect(connection, DRAIN);
        assert!(begun.elapsed() < Duration::from_secs(1), "disconnecting waited for the held worker");
        // The title's buffers are free to go after this: what was to be written is written.
        assert!(outputs.iter().all(|out| out[0] != UNTOUCHED));
        held.release();
    }

    #[test]
    fn a_result_ready_behind_one_that_is_not_gets_the_event_again_when_the_slow_one_is_done() {
        let workers = pool(2);
        // Stream 0 is on worker 0, which is held; stream 1 is on worker 1.
        let held = stall(workers, 0);
        let (connection, event) = open(2, 4, RESULT_EVENT, Some(workers), Duration::from_secs(3600));
        let connection_ptr = std::ptr::from_ref(&*connection).cast_mut();
        assert!(queue(&connection, &id(NOTIFY, 0, 1, 0)).is_ok());
        assert!(queue(&connection, &id(NOTIFY, 1, 2, SIGNAL)).is_ok());
        // SAFETY: the connection's event, open until it disconnects.
        let wait = || unsafe { WaitForSingleObject(event, 5000) };
        assert_eq!(wait(), WAIT_OBJECT_0, "the second command, done, asked for the event");
        assert_eq!(dequeue(&connection).err(), Some(PENDING_RESULTS), "but the first is ahead of it");
        assert_eq!(XApuGetResultCount(connection_ptr, std::ptr::null_mut()), 0);
        held.release();
        assert_eq!(wait(), WAIT_OBJECT_0, "the first, done, has the title look again: it asked for nothing itself");
        assert!(eventually(SOON, || XApuGetResultCount(connection_ptr, std::ptr::null_mut()) == 2));
        let got = collect(&connection, 2, &[]);
        assert_eq!(got.iter().map(|o| o.stream).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(connection.ctx.owed.load(Ordering::Acquire), 0);
        disconnect(connection, DRAIN);
    }

    #[test]
    fn disconnecting_while_a_command_runs_waits_only_until_the_deadline_and_leaves_the_memory() {
        let workers = pool(1);
        let (connection, _) = open(1, 4, 0, Some(workers), Duration::from_secs(3600));
        assert!(queue(&connection, &activate_command(0, 1, 0, 1)).is_ok());
        collect(&connection, 1, &[]);
        let lane = Arc::clone(&connection.lanes[0]);
        let ctx = Arc::clone(&connection.ctx);
        let packet = packet(false, 8);
        let mut output = vec![UNTOUCHED; OUTPUT_FLOATS];
        // The worker takes the stream's lane and stops at its state, which this test holds: the
        // command is running, as far as anything else can tell, and cannot be taken over.
        let hold = hold(&lane);
        let command = process_command(0, 2, 0, &packet, &mut output);
        assert!(queue(&connection, &command).is_ok());
        let slot = lock(&connection).results.front().expect("the command").slot;
        assert!(eventually(SOON, || running(&lane)));
        let begun = Instant::now();
        disconnect(connection, Duration::from_millis(50));
        let waited = begun.elapsed();
        assert!(waited >= Duration::from_millis(50) && waited < Duration::from_secs(5), "{waited:?}");
        assert!(ctx.cancelled.load(Ordering::Acquire), "the commands that are left give up");
        // The command the worker had goes on once it can, and finds the connection gone: it gives
        // an error and does not write into the title's output (which would be freed memory).
        drop(hold);
        assert!(eventually(SOON, || lane.is_idle()));
        assert!(output.iter().all(|v| *v == UNTOUCHED));
        // Its result is there, as an error, for whoever still reads the slot.
        // SAFETY: the job finished and published; nothing else touches the slot.
        let result = unsafe { ctx.slots[slot as usize].result.get().read() };
        let error = result.error;
        assert_eq!(error, E_FAIL);
    }

    #[test]
    fn a_command_of_a_connection_that_gave_up_gives_an_error_and_leaves_the_titles_memory_alone() {
        let (connection, _) = open(1, 4, 0, None, STARVED);
        connection.ctx.cancelled.store(true, Ordering::Release);
        assert!(queue(&connection, &activate_command(0, 1, 0, 1)).is_ok());
        let packet = packet(false, 3);
        let mut output = vec![UNTOUCHED; OUTPUT_FLOATS];
        let command = process_command(0, 2, 0, &packet, &mut output);
        assert!(queue(&connection, &command).is_ok());
        let got = collect(&connection, 2, &[]);
        assert_eq!((got[0].error, got[1].error), (E_FAIL, E_FAIL));
        assert!(output.iter().all(|v| *v == UNTOUCHED));
        disconnect(connection, DRAIN);
    }

    #[test]
    fn streams_deactivated_and_activated_again_in_a_burst_keep_the_order_of_their_results() {
        // Each round activates, decodes and deactivates three streams on a pool of two workers,
        // two streams to a worker; every command of the round is queued before any result is taken.
        let workers = pool(2);
        let (connection, _) = open(3, 16, 0, Some(workers), STARVED);
        let packets = [packet(false, 11), packet(false, 12)];
        let mut outputs = vec![vec![UNTOUCHED; OUTPUT_FLOATS]; 45];
        let mut sequence = 0;
        let mut next = || {
            sequence += 1;
            sequence
        };
        for round in 0..5 {
            for stream in 0..3 {
                assert!(queue(&connection, &activate_command(stream, next(), 0, 1)).is_ok());
            }
            for stream in 0..3 {
                let n = next();
                let command = process_command(stream, n, 0, &packets[(n % 2) as usize], &mut outputs[n as usize - 1]);
                assert!(queue(&connection, &command).is_ok());
            }
            for stream in 0..3 {
                assert!(queue(&connection, &id(DEACTIVATE, stream, next(), 0)).is_ok());
            }
            let got = collect(&connection, 9, &outputs);
            assert!(got.iter().all(|o| o.error == S_OK), "round {round}: {got:?}");
            assert!(got.windows(2).all(|w| w[0].sequence + 1 == w[1].sequence), "round {round}: {got:?}");
            assert!(got.iter().filter(|o| o.kind == PROCESS).all(|o| o.frames == 960));
        }
        disconnect(connection, DRAIN);
    }
}
