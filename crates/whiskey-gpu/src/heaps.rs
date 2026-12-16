//! Host buffers cut from heaps of ours, for the buffers a frame makes and
//! lets go.
//!
//! A committed buffer is an allocation of the graphics kernel's on
//! Microsoft's runtime (`crate::made`): made and freed every frame by the
//! hundred, they keep the card at paging work. A placed buffer is a piece of
//! a heap that stays: making one maps nothing, and letting it go gives its
//! piece back for the next. vkd3d-proton cuts its buffers so by itself.
//!
//! A piece is whole multiples of 64 KiB, the alignment D3D12 places a
//! buffer on; it is given back when the host destroys the buffer, by a
//! private-data object of the buffer's that the host releases then (as
//! `crate::host`'s `Gone`). The layer lets a buffer go only once the
//! submissions that name it have finished (`crate::host::retire`, a list's
//! reset), so a piece is never taken again while the card may use it.
//!
//! What a piece holds when it is taken again is what the buffer before it
//! held: a committed buffer starts zeroed, a placed one does not. So only
//! buffers whose taker writes every byte it reads later are cut here: upload
//! memory the CPU fills, read-back buffers a copy fills, ray tracing's
//! structures, scratch, decoded inputs, instance arrays and compacted sizes
//! (zeroed by their maker), and a list's indirect arguments. Host copies of
//! title memory, which are read where nothing was written, stay committed
//! (the fed graphics heap's is placed over a heap of its own, new and
//! zeroed: `Host::uav_buffer_in_heap`).
//!
//! A piece may also be taken with no buffer in it ([`Tiles`]): the memory
//! that tiles of a reserved buffer are mapped to, ray tracing's structure
//! memory and positions' pool (`crate::sparse`), whose takers write every
//! byte before it is read too.
//!
//! **Heaps go back.** A piece is taken from the fullest heap that has room
//! for it, so that pieces gather in few heaps and the others empty. A heap
//! with every piece free is released, but for one spare of each kind kept
//! empty for the next buffers: made and let go every frame, they would
//! otherwise make and release a heap at the boundary, also while the card's
//! use is past the layer's target, where it stays on a small card. So
//! memory the reserved buffers give back is the card's again, but for one
//! heap; where the card is pressed for room, a spare of the card's left
//! wholly free for two seconds goes too ([`retire_idle`]). A heap's number stays its own while it lives (pieces name it); a released
//! one's number is taken by the next heap made. Releasing is safe once every
//! piece is free: a buffer's piece is given back when the host destroys the
//! buffer, and a [`Tiles`] only once no tile is mapped to it and no
//! submission may use it.
//!
//! **Heaps of their own for chunks.** The chunks of ray tracing's buffers and of streamed
//! geometry's ([`Tiles`], `crate::sparse`) are let go in no order and never move, so a heap
//! they share with the buffers a frame makes goes back only when the last of them does: one
//! chunk kept a whole 128 MiB heap. They are taken from heaps of [`TILE_HEAP`] of their own
//! ([`Kind::CardTiles`] for ray tracing's, [`Kind::CardGeometry`] for geometry's, apart so
//! that the heaps kept spare are not shared), where a heap holds a few chunks and is released
//! when they go. Where such a heap cannot be made, the chunk is taken from the card's buffer
//! heaps as it was ([`tile_kind`]), so a chunk is refused no more often than before.
//! That is so where the card is short of room (`crate::cardmem::short_of_room`): a card with room
//! gains nothing from it and would pay for more heaps made and more mapping calls.
//! `WHISKEY_FIXED_TILE_HEAP=1` or `0` says it for any card.
//!
//! The idea is that of two sibling projects, GPL-3.0: LarpCity pull request 5692 (commit
//! 15e0c686: heaps of 4 MiB for ray tracing's chunks, as vodka carries it) and vodka pull
//! request 2457 (Arkenoz: heaps of their own for streamed geometry's chunks), written anew.
//!
//! **The lock.** `POOLS` protects the table of heaps and their free pieces.
//! The driver call that makes a heap is made with no lock held; the heap is
//! installed under the lock afterwards, its number looked for again there
//! ([`take`]). A heap is released after the lock is let go ([`put_back`]).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// The largest buffer cut from a heap (larger ones are committed, as
/// before).
const MOST: u64 = 32 << 20;

/// A heap's size: 128 MiB on the card, 32 MiB (the largest piece) in the
/// PC's memory. Each kind keeps one empty heap spare and the free room of
/// the heaps it cuts from; with 128 MiB heaps that was 0.58 GB of the PC's
/// memory taken and unused of 0.90 GB (one run, a 15 GB PC left with half
/// a gigabyte free), and the PC's are the RAM the title runs short of.
fn heap_size(kind: Kind) -> u64 {
    match kind {
        Kind::Card => 128 << 20,
        Kind::Upload | Kind::ReadBack | Kind::Shared => MOST,
        Kind::CardTiles | Kind::CardGeometry => TILE_HEAP,
    }
}

/// A heap's size for the chunks of ray tracing's buffers and streamed geometry's: the
/// largest chunk of either (`crate::pieces`' 4 MiB), so that one chunk of it is one heap and
/// goes back with it. In 4 MiB heaps of their own, ray tracing's chunks (64 KiB and 1 MiB)
/// left 90 MB free to the texture streamer in LarpCity's runs (pull request 5692) where
/// 16 MiB heaps kept 125 to 145 MB, with the frame rate as it was there.
const TILE_HEAP: u64 = 4 << 20;

/// How many empty heaps of `kind` are kept for the next chunks before one is released
/// ([`release_on_put_back`]): a chunk of geometry is let go and another taken as the player
/// moves, and a heap made and released at each would be a driver call on the thread that
/// asked. Geometry's are kept 4 (16 MiB at most), ray tracing's 2; the others one, as ever.
/// (Vodka's pull request 2457 keeps 8, 4 or 2 by the card's memory use; that is not done here
/// because a chunk is given back under the locks of `crate::sparse`, where the system is not asked
/// for the card's use.)
fn spares(kind: Kind) -> usize {
    match kind {
        Kind::CardGeometry => 4,
        Kind::CardTiles => 2,
        Kind::Card | Kind::Upload | Kind::ReadBack | Kind::Shared => 1,
    }
}

/// Whether a heap that has just been emptied is released, given how many other empty heaps
/// of its kind there are and how many the kind keeps ([`spares`], at least 1).
fn release_on_put_back(spares: usize, others_empty: usize) -> bool {
    others_empty >= spares.max(1)
}
/// What a buffer is placed on (`D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT`).
const STEP: u64 = 64 << 10;

/// Where a buffer's memory is and how it is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum Kind {
    /// The card's memory; shaders may write it.
    Card = 0,
    /// Upload memory, mapped for writing.
    Upload = 1,
    /// Read-back memory.
    ReadBack = 2,
    /// System memory the CPU maps (write-back) and shaders read and write
    /// (`Host::shared_buffer`'s).
    Shared = 3,
    /// The card's memory, in heaps of [`TILE_HEAP`] for the chunks of ray tracing's buffers
    /// ([`Tiles`]). Chosen by [`tiles`] only; callers ask for [`Kind::Card`].
    CardTiles = 4,
    /// As [`Kind::CardTiles`], for the chunks of streamed geometry's buffers.
    CardGeometry = 5,
}

/// How many [`Kind`]s there are.
const KINDS: usize = 6;

impl Kind {
    /// Where its heaps lie, for `crate::hostmem`.
    fn place(self) -> crate::hostmem::Place {
        if self.on_card() { crate::hostmem::Place::Card } else { crate::hostmem::Place::Pc }
    }

    /// Whether its heaps are in the card's own memory.
    fn on_card(self) -> bool {
        matches!(self, Kind::Card | Kind::CardTiles | Kind::CardGeometry)
    }
}

struct Heap {
    heap: ID3D12Heap,
    /// Its size ([`heap_size`]).
    size: u64,
    /// Free pieces: offset to length, none touching another.
    free: BTreeMap<u64, u64>,
    /// Their bytes.
    free_bytes: u64,
    /// When its last piece was given back, while every piece is free; `None` once one is taken
    /// ([`retire_idle`]).
    vacant_since: Option<Instant>,
}

impl Heap {
    fn empty(&self) -> bool {
        self.free_bytes == self.size
    }

    /// Whether it is wholly free (one free piece, the whole heap) and has been for
    /// [`IDLE_RETIRE`] at `now`.
    fn idle(&self, now: Instant) -> bool {
        self.empty() && self.free.get(&0) == Some(&self.size) && idle_since(self.vacant_since, now)
    }
}

/// How long a heap of the card stays wholly free before [`retire_idle`] may release it.
const IDLE_RETIRE: Duration = Duration::from_secs(2);

/// Whether a heap vacant since `since` has been for [`IDLE_RETIRE`] at `now`.
fn idle_since(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|at| now.saturating_duration_since(at) >= IDLE_RETIRE)
}

/// Whether a kind of heap may be made. A growth that fails for want of memory only pauses new
/// heaps of the kind for a second (the ranges already made stay in use): in a large place under
/// pressure the room comes back as textures are let go, and one failure that left every later
/// buffer committed for the rest of the run took that room's worth of placement with it. Any
/// other failure stops it for good, as it always did. Epochs tell an attempt begun before a
/// failure, still in the driver, from the ones after.
///
/// From DarlingLucia (Praisser/DarlingLucia) commit ffa230a, GPL-3.0.
enum Growth {
    Ready(u64),
    Cooling(u64, Instant),
    Retrying(u64),
    Refused,
}

impl Growth {
    /// The attempt's number, if a heap may be made now.
    fn begin(&mut self, now: impl FnOnce() -> Instant) -> Option<u64> {
        match *self {
            Self::Ready(epoch) => Some(epoch),
            Self::Cooling(epoch, due) if now() >= due => {
                *self = Self::Retrying(epoch);
                Some(epoch)
            }
            _ => None,
        }
    }

    fn success(&mut self, attempt: u64) {
        if matches!(*self, Self::Retrying(epoch) if epoch == attempt) {
            *self = Self::Ready(attempt);
        }
    }

    /// What to say about a failed attempt, if anything.
    fn failure(&mut self, attempt: u64, error: Option<HRESULT>, now: Instant) -> Option<&'static str> {
        if matches!(self, Self::Refused) {
            return None;
        }
        if error != Some(HRESULT(crate::object::E_OUTOFMEMORY)) {
            *self = Self::Refused;
            return Some("no heap for placed buffers: buffers of this kind are committed from now on");
        }
        let first = match *self {
            Self::Ready(epoch) if epoch == attempt => true,
            Self::Retrying(epoch) if epoch == attempt => false,
            _ => return None,
        };
        *self = Self::Cooling(attempt.wrapping_add(1), now + Duration::from_secs(1));
        first.then_some("placed buffer heap out of memory, retrying growth after one second")
    }
}

struct Pool {
    /// By number; `None`: released, the number free for the next heap made.
    heaps: Vec<Option<Heap>>,
    growth: Growth,
}
// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Pool {}

static POOLS: Mutex<[Pool; KINDS]> = Mutex::new([const { Pool { heaps: Vec::new(), growth: Growth::Ready(0) } }; KINDS]);

/// Buffers placed, buffers given back, buffers that took no private data
/// (given back at once, a committed buffer made instead), heaps released.
static COUNT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn pools() -> std::sync::MutexGuard<'static, [Pool; KINDS]> {
    POOLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A piece of `len` bytes of a heap of `kind`: the heap, its number and the
/// offset. Taken from the fullest heap with a free piece that long (module
/// comment, "Heaps go back"), first fit within it; a heap is made when none
/// has room.
///
/// `POOLS` protects the table only: the heap is made with no lock held, so
/// that a creation (a driver call of up to 128 MiB) never holds up the buffers the
/// host gives back ([`put_back`]) or another take that finds room. The made
/// heap is then installed under the lock, in a free number looked for again
/// (one may have been released meanwhile), with its first piece cut from it.
/// A heap is in `POOLS` only once installed, so nothing cuts from it or
/// releases it before. Two takes short of room at once make a heap each; one
/// that empties goes by the rule for empty heaps, as any other.
#[track_caller]
fn take(device: &ID3D12Device, kind: Kind, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    // (A kind's heaps are one size: a piece longer than it has no heap to be in.)
    if len > heap_size(kind) {
        return None;
    }
    let attempt = {
        let mut pools = pools();
        let pool = &mut pools[kind as usize];
        let fullest = pool
            .heaps
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let h = h.as_ref()?;
                let (&at, &n) = h.free.iter().find(|&(_, &n)| n >= len)?;
                Some((h.free_bytes, i, at, n))
            })
            .min_by_key(|&(free, ..)| free);
        if let Some((_, i, at, n)) = fullest
            && let Some(h) = pool.heaps[i].as_mut()
        {
            h.free.remove(&at);
            if n > len {
                h.free.insert(at + len, n - len);
            }
            h.free_bytes -= len;
            h.vacant_since = None;
            return Some((h.heap.clone(), i, at));
        }
        pool.growth.begin(Instant::now)?
    };
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: heap_size(kind),
        Properties: match kind {
            Kind::Card | Kind::CardTiles | Kind::CardGeometry => {
                D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }
            }
            Kind::Upload => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() },
            Kind::ReadBack => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
            Kind::Shared => D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_CUSTOM,
                CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
                MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
                ..Default::default()
            },
        },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    let made = unsafe { device.CreateHeap(&desc, &mut heap) };
    let error = made.as_ref().err().map(|e| e.code());
    let Some(heap) = made.ok().and(heap) else {
        let notice = pools()[kind as usize].growth.failure(attempt, error, Instant::now());
        if let Some(message) = notice {
            tracing::warn!(kind = kind as usize, ?error, "{message}");
        }
        return None;
    };
    let size = heap_size(kind);
    crate::made::at("heap of placed buffers", size);
    crate::hostmem::heap_of_pieces(kind.place(), size);
    crate::host::name(&heap, || "a heap of placed buffers".into());
    let mut free = BTreeMap::new();
    if size > len {
        free.insert(len, size - len);
    }
    let made = Heap { heap: heap.clone(), size, free, free_bytes: size - len, vacant_since: None };
    let mut pools = pools();
    let pool = &mut pools[kind as usize];
    pool.growth.success(attempt);
    let number = match pool.heaps.iter().position(Option::is_none) {
        Some(i) => {
            pool.heaps[i] = Some(made);
            i
        }
        None => {
            pool.heaps.push(Some(made));
            pool.heaps.len() - 1
        }
    };
    Some((heap, number, 0))
}

/// Gives a placed buffer's piece back ([`put_back`]), counted.
fn give(kind: Kind, heap: usize, at: u64, len: u64) {
    put_back(kind, heap, at, len);
    COUNT[1].fetch_add(1, Ordering::Relaxed);
}

/// A piece free again: joined with the free pieces beside it. A heap it
/// leaves empty is released unless it is one of its kind's spares
/// ([`spares`]; module comment, "Heaps go back").
fn put_back(kind: Kind, heap: usize, mut at: u64, mut len: u64) {
    let released = {
        let mut pools = pools();
        let pool = &mut pools[kind as usize];
        let Some(Some(h)) = pool.heaps.get_mut(heap) else { return };
        h.free_bytes += len;
        if let Some((&before, &n)) = h.free.range(..at).next_back()
            && before + n == at
        {
            h.free.remove(&before);
            at = before;
            len += n;
        }
        if let Some(&n) = h.free.get(&(at + len)) {
            h.free.remove(&(at + len));
            len += n;
        }
        h.free.insert(at, len);
        if h.empty() {
            h.vacant_since = Some(Instant::now());
        }
        let others_empty = || {
            pool.heaps
                .iter()
                .enumerate()
                .filter(|&(i, h)| i != heap && h.as_ref().is_some_and(Heap::empty))
                .count()
        };
        if pool.heaps[heap].as_ref().is_some_and(Heap::empty) && release_on_put_back(spares(kind), others_empty()) {
            pool.heaps[heap].take()
        } else {
            None
        }
    };
    // Dropped outside the lock: the host's release of the heap.
    if let Some(h) = released {
        release(kind, h);
    }
}

/// Releases `h`, a heap of `kind` taken out of the table, counted: called with no lock held
/// (the host's release of the heap).
fn release(kind: Kind, h: Heap) {
    crate::hostmem::heap_of_pieces_gone(kind.place(), h.size);
    COUNT[3].fetch_add(1, Ordering::Relaxed);
    drop(h);
}

/// Once a sweep (`crate::host`, once a second), where the card is pressed for room
/// (`crate::cardmem::pressed`: its budget under 10 GiB and its use past the target, or any card
/// while the card's guard acts, its use past 90% of the budget and not yet back under 85%): of each
/// kind of heap in the card's memory, one that has been wholly free for [`IDLE_RETIRE`] is
/// released. Those are the spares [`put_back`] keeps for the next buffers ([`spares`]): a
/// 128 MiB heap, and up to 6 of 4 MiB for chunks, that hold nothing while the card is at its
/// budget, past which the system moves memory to the PC's and frames take seconds. A heap
/// made again later is a driver call, which a card with room, or one under its target, is not
/// asked to pay. The heaps in the PC's memory are left alone: the card's budget says nothing
/// of them.
///
/// Never waits: a table in use (a buffer being cut or given back) is left for the next sweep.
/// A kind whose growth is paused or refused ([`Growth`]) keeps its spare, its only room until
/// a heap can be made again. Only a heap with no piece taken goes, so no buffer moves.
/// `WHISKEY_HEAP_RETIRE_IDLE=0` turns it off.
///
/// The idea is that of Kestrel-Next (v0.20.2, commit 1ac5261: `retire_idle`) and vodka-rdna
/// (commit 9cd83d0: empty card heaps trimmed past the budget), GPL-3.0, written anew.
pub(crate) fn retire_idle() {
    if !retire_idle_on() || !crate::cardmem::pressed() {
        return;
    }
    let now = Instant::now();
    let taken: Vec<(Kind, Heap)> = {
        let Ok(mut pools) = POOLS.try_lock() else { return };
        [Kind::Card, Kind::CardTiles, Kind::CardGeometry]
            .into_iter()
            .filter_map(|kind| take_idle(&mut pools[kind as usize], now).map(|h| (kind, h)))
            .collect()
    };
    if taken.is_empty() {
        return;
    }
    let bytes: u64 = taken.iter().map(|(_, h)| h.size).sum();
    for (kind, h) in taken {
        release(kind, h);
    }
    let all = RETIRED_IDLE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    tracing::debug!(
        mb = bytes >> 20,
        since_start_mb = all >> 20,
        "heaps of placed buffers: heaps of the card wholly free for 2 s released, the card pressed for room \
         (WHISKEY_HEAP_RETIRE_IDLE=0 keeps them)"
    );
}

/// Bytes of heaps [`retire_idle`] released since the start.
static RETIRED_IDLE: AtomicU64 = AtomicU64::new(0);

/// The first heap of `pool` idle at `now` ([`Heap::idle`]), taken out of it, if the pool may
/// make another ([`may_retire`]).
fn take_idle(pool: &mut Pool, now: Instant) -> Option<Heap> {
    if !may_retire(&pool.growth) {
        return None;
    }
    pool.heaps.iter_mut().find(|h| h.as_ref().is_some_and(|h| h.idle(now)))?.take()
}

/// Whether a kind whose growth is `growth` may give a spare up: only where a heap can be made
/// at once again.
fn may_retire(growth: &Growth) -> bool {
    matches!(growth, Growth::Ready(_))
}

/// `WHISKEY_HEAP_RETIRE_IDLE`: [`retire_idle`] is on unless it is `0` (read once).
fn retire_idle_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| retire_idle_of(std::env::var("WHISKEY_HEAP_RETIRE_IDLE").ok().as_deref()))
}

/// What a value of `WHISKEY_HEAP_RETIRE_IDLE` (`None`: not set) says: on, but for `0`, `off`,
/// `false` or `no`; a blank is taken as unset (`whiskey_core::switch::switch_value`).
fn retire_idle_of(value: Option<&str>) -> bool {
    whiskey_core::switch::switch_value(value, true)
}

/// The piece a placed buffer lies in, given back when the host destroys the
/// buffer: private data of the buffer, a minimal COM object (its first
/// field the table of `IUnknown`'s three methods). Its bytes are counted in
/// `pool` (`crate::hostmem`) while it is taken.
#[repr(C)]
struct Piece {
    methods: &'static Methods,
    refs: AtomicU32,
    pool: crate::hostmem::Pool,
    kind: Kind,
    heap: usize,
    at: u64,
    len: u64,
}

#[repr(C)]
struct Methods {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

static METHODS: Methods = Methods { query: Piece::query, add_ref: Piece::add_ref, release: Piece::release };

/// The key of a [`Piece`] in a buffer's private data.
const KEY: GUID = GUID::from_u128(0x8f3a_2c51_6d0b_4e7a_9c14_5b2e_71d8_a6f3);

impl Piece {
    unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        if out.is_null() {
            return windows::Win32::Foundation::E_POINTER;
        }
        // SAFETY: the caller's pointers; `this` is a live `Piece`.
        unsafe {
            if !iid.is_null() && *iid == IUnknown::IID {
                Piece::add_ref(this);
                *out = this;
                return windows::Win32::Foundation::S_OK;
            }
            *out = std::ptr::null_mut();
        }
        windows::Win32::Foundation::E_NOINTERFACE
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        // SAFETY: a live `Piece`.
        unsafe { &*this.cast::<Piece>() }.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        // SAFETY: a live `Piece`.
        let left = unsafe { &*this.cast::<Piece>() }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            // SAFETY: the last reference: made by `Box::into_raw` in `buffer`.
            let piece = unsafe { Box::from_raw(this.cast::<Piece>()) };
            crate::hostmem::piece_back(piece.pool, piece.kind.place(), piece.len);
            give(piece.kind, piece.heap, piece.at, piece.len);
        }
        left
    }
}

/// A buffer of `size` bytes of `kind` for `pool`, placed in a heap of ours,
/// starting in `state` with `flags`; `None` where it is too large for one
/// or no heap can be made (the caller makes a committed one, as before).
/// Its bytes are not zeroed.
#[track_caller]
pub(crate) fn buffer(
    device: &ID3D12Device,
    kind: Kind,
    pool: crate::hostmem::Pool,
    size: u64,
    state: D3D12_RESOURCE_STATES,
    flags: D3D12_RESOURCE_FLAGS,
) -> Option<ID3D12Resource> {
    let len = size.max(1).next_multiple_of(STEP);
    if len > MOST {
        return None;
    }
    let (heap, number, at) = take(device, kind, len)?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a heap of ours and a piece of it nothing else lies in.
    let placed = unsafe { device.CreatePlacedResource(&heap, at, &desc, state, None, &mut made) };
    let Some(buffer) = placed.as_ref().ok().and(made) else {
        give(kind, number, at, len);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                error = ?placed.err(),
                size,
                kind = kind as usize,
                "a buffer could not be placed in a heap of ours: committed instead (said once)"
            );
        });
        return None;
    };
    let piece = Box::into_raw(Box::new(Piece {
        methods: &METHODS,
        refs: AtomicU32::new(1),
        pool,
        kind,
        heap: number,
        at,
        len,
    }));
    // SAFETY: a COM object of ours, its first field its method table; the
    // `IUnknown` made here owns the reference it was made with.
    let unknown = unsafe { IUnknown::from_raw(piece.cast()) };
    // Counted while taken, before either way out: the piece's last release
    // takes the count back, on both.
    crate::hostmem::piece(pool, kind.place(), len);
    COUNT[0].fetch_add(1, Ordering::Relaxed);
    // SAFETY: a plain call on a live buffer; the host takes a reference of
    // its own, and releases it when it destroys the buffer.
    if unsafe { buffer.SetPrivateDataInterface(&KEY, &unknown) }.is_err() {
        // Nothing else has the buffer yet: it goes first, then the piece
        // with it (given back to its heap as `unknown` goes), and the caller
        // makes a committed buffer. The piece was kept out of the heap for
        // the rest of the run before, lost.
        drop(buffer);
        drop(unknown);
        COUNT[2].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    Some(buffer)
}

/// A piece of a heap of ours with no buffer placed in it: memory that tiles of a reserved
/// resource are mapped to (`crate::sparse`). Counted in its pool (`crate::hostmem`) while it is
/// held, and given back when it is dropped: its holder drops it only once no tile is mapped to
/// it and no submission that may use it is running, so a piece is never another buffer's while
/// the card may reach it through a mapping.
/// A piece that was one buffer's is another's only in a later submission: D3D12 needs no
/// aliasing barrier there ("the synchronization definition of ExecuteCommandLists is equivalent
/// to an aliasing barrier", `CreatePlacedResource`), and a buffer needs no initialization.
pub(crate) struct Tiles {
    heap: ID3D12Heap,
    number: usize,
    at: u64,
    len: u64,
    kind: Kind,
    pool: crate::hostmem::Pool,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Tiles {}
// SAFETY: as above.
unsafe impl Sync for Tiles {}

impl Tiles {
    /// The heap it lies in.
    pub(crate) fn heap(&self) -> &ID3D12Heap {
        &self.heap
    }

    /// Its offset in the heap, in bytes (on 64 KiB, a tile's size).
    pub(crate) fn at(&self) -> u64 {
        self.at
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        crate::hostmem::piece_back(self.pool, self.kind.place(), self.len);
        put_back(self.kind, self.number, self.at, self.len);
    }
}

/// A piece of `len` bytes (whole 64 KiB tiles, at most the largest piece a buffer is cut from)
/// of a heap of `kind` for `pool`, with no buffer in it; `None` where it is larger or no heap
/// has room and none can be made.
///
/// The chunks of ray tracing's and geometry's buffers asked of [`Kind::Card`] are taken from
/// heaps of their own ([`tile_kind`]); where one cannot be had (no room, and a heap cannot be
/// made, as under a card's memory pressure) it is taken from the card's buffer heaps, as it
/// was before those heaps were, so a chunk is refused no sooner than it was.
pub(crate) fn tiles(device: &ID3D12Device, kind: Kind, pool: crate::hostmem::Pool, len: u64) -> Option<Tiles> {
    if len == 0 || !len.is_multiple_of(STEP) || len > MOST {
        return None;
    }
    let chosen = tile_kind(kind, pool, len, fixed_tile_heaps());
    let (kind, (heap, number, at)) = match take(device, chosen, len) {
        Some(taken) => (chosen, taken),
        None if chosen != kind => (kind, take(device, kind, len)?),
        None => return None,
    };
    crate::hostmem::piece(pool, kind.place(), len);
    Some(Tiles { heap, number, at, len, kind, pool })
}

/// The kind of heap a chunk of `len` bytes for `pool`, asked of `kind`, is taken from: the card's
/// chunks of ray tracing's and geometry's buffers that fit [`TILE_HEAP`], where `fixed` (the
/// switch, [`fixed_tile_heaps`]) is on, from heaps of their own; the rest as asked.
fn tile_kind(kind: Kind, pool: crate::hostmem::Pool, len: u64, fixed: bool) -> Kind {
    use crate::hostmem::Pool;
    match (kind, pool) {
        (Kind::Card, Pool::RayTracing) if fixed && len <= TILE_HEAP => Kind::CardTiles,
        (Kind::Card, Pool::Geometry) if fixed && len <= TILE_HEAP => Kind::CardGeometry,
        _ => kind,
    }
}

/// Whether chunks are taken from heaps of their own: by default where the card is short of room
/// ([`crate::cardmem::short_of_room`]; more heaps made and more mapping calls are the price, which a
/// card with room need not pay); `WHISKEY_FIXED_TILE_HEAP=1` on any card, `0` on none (read once).
fn fixed_tile_heaps() -> bool {
    static ASKED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    match *ASKED.get_or_init(|| fixed_tile_heaps_of(std::env::var("WHISKEY_FIXED_TILE_HEAP").ok().as_deref())) {
        Some(asked) => asked,
        None => crate::cardmem::short_of_room(),
    }
}

/// What a value of `WHISKEY_FIXED_TILE_HEAP` (`None`: not set) says: `Some(true)` for `1` or
/// `on`, `Some(false)` for `0` or `off`, `None` for the card to decide
/// (`whiskey_core::switch::switch_said`).
fn fixed_tile_heaps_of(value: Option<&str>) -> Option<bool> {
    whiskey_core::switch::switch_said(value)
}

/// For the line of `crate::made`: buffers placed and given back since the
/// start, buffers that took no private data, heaps held, heaps released
/// since the start.
pub(crate) fn counts() -> [u64; 5] {
    let heaps = pools().iter().map(|p| p.heaps.iter().flatten().count() as u64).sum();
    [
        COUNT[0].load(Ordering::Relaxed),
        COUNT[1].load(Ordering::Relaxed),
        COUNT[2].load(Ordering::Relaxed),
        heaps,
        COUNT[3].load(Ordering::Relaxed),
    ]
}

#[cfg(test)]
mod growth_tests {
    use super::*;

    const OOM: Option<HRESULT> = Some(HRESULT(crate::object::E_OUTOFMEMORY));

    #[test]
    fn a_growth_that_ran_out_of_memory_is_tried_again_after_a_second() {
        let now = Instant::now();
        let due = now + Duration::from_secs(1);
        let mut growth = Growth::Ready(0);
        let first = growth.begin(|| now).unwrap();
        assert!(growth.failure(first, OOM, now).is_some(), "said once");
        assert_eq!(growth.begin(|| now), None, "paused");
        let retry = growth.begin(|| due).unwrap();
        growth.success(retry);
        assert!(matches!(growth, Growth::Ready(_)));
        assert!(growth.begin(|| now).is_some());
    }

    #[test]
    fn a_retry_that_fails_again_pauses_again_without_saying_it_twice() {
        let now = Instant::now();
        let mut growth = Growth::Ready(0);
        let first = growth.begin(|| now).unwrap();
        assert!(growth.failure(first, OOM, now).is_some());
        let later = now + Duration::from_secs(1);
        let retry = growth.begin(|| later).unwrap();
        assert!(growth.failure(retry, OOM, later).is_none());
        assert_eq!(growth.begin(|| later), None);
        assert!(growth.begin(|| later + Duration::from_secs(1)).is_some());
    }

    #[test]
    fn an_attempt_begun_before_a_failure_cannot_undo_or_repeat_it() {
        let now = Instant::now();
        let mut growth = Growth::Ready(0);
        let a = growth.begin(|| now).unwrap();
        let b = growth.begin(|| now).unwrap();
        assert!(growth.failure(a, OOM, now).is_some());
        // The second attempt, from before the failure, fails or succeeds with nothing changed.
        assert!(growth.failure(b, OOM, now).is_none());
        growth.success(b);
        assert!(matches!(growth, Growth::Cooling(..)));
    }

    #[test]
    fn only_a_heap_free_for_two_seconds_of_a_kind_that_can_grow_may_be_released() {
        let now = Instant::now();
        assert!(!idle_since(None, now + Duration::from_secs(60)), "a heap in use");
        assert!(!idle_since(Some(now), now));
        assert!(!idle_since(Some(now), now + IDLE_RETIRE - Duration::from_millis(1)));
        assert!(idle_since(Some(now), now + IDLE_RETIRE));
        // A kind that could not make a heap again keeps its spare.
        assert!(may_retire(&Growth::Ready(3)));
        for growth in [Growth::Cooling(1, now), Growth::Retrying(1), Growth::Refused] {
            assert!(!may_retire(&growth));
        }
    }

    #[test]
    fn idle_heaps_are_released_unless_the_switch_says_0() {
        assert!(retire_idle_of(None));
        assert!(retire_idle_of(Some("1")));
        assert!(!retire_idle_of(Some("0")));
        assert!(!retire_idle_of(Some(" 0 ")));
    }

    #[test]
    fn any_other_failure_stops_the_kind_for_good() {
        let now = Instant::now();
        let mut growth = Growth::Ready(0);
        let a = growth.begin(|| now).unwrap();
        let other = Some(HRESULT(crate::object::E_INVALIDARG));
        assert!(growth.failure(a, other, now).is_some());
        assert_eq!(growth.begin(|| now + Duration::from_secs(60)), None);
        assert!(growth.failure(a, other, now).is_none(), "said once");
    }
}

#[cfg(test)]
mod tile_tests {
    use super::*;
    use crate::hostmem::Pool;

    #[test]
    fn chunks_of_rays_and_geometry_go_to_heaps_of_their_own_only_when_they_fit_one() {
        assert_eq!(tile_kind(Kind::Card, Pool::RayTracing, 64 << 10, true), Kind::CardTiles);
        assert_eq!(tile_kind(Kind::Card, Pool::RayTracing, 1 << 20, true), Kind::CardTiles);
        assert_eq!(tile_kind(Kind::Card, Pool::Geometry, TILE_HEAP, true), Kind::CardGeometry);
        assert_eq!(tile_kind(Kind::Card, Pool::Geometry, TILE_HEAP + STEP, true), Kind::Card);
        assert_eq!(tile_kind(Kind::Card, Pool::RayTracing, 8 << 20, true), Kind::Card);
        // Another pool's, or another kind's, are as asked.
        assert_eq!(tile_kind(Kind::Card, Pool::Bind, 64 << 10, true), Kind::Card);
        assert_eq!(tile_kind(Kind::Upload, Pool::Geometry, 64 << 10, true), Kind::Upload);
    }

    #[test]
    fn with_the_switch_off_every_chunk_is_taken_as_asked() {
        for pool in [Pool::RayTracing, Pool::Geometry] {
            assert_eq!(tile_kind(Kind::Card, pool, 64 << 10, false), Kind::Card);
        }
        assert_eq!(fixed_tile_heaps_of(None), None, "the card decides");
        assert_eq!(fixed_tile_heaps_of(Some("1")), Some(true));
        assert_eq!(fixed_tile_heaps_of(Some("0")), Some(false));
        assert_eq!(fixed_tile_heaps_of(Some(" 0 ")), Some(false));
        assert_eq!(fixed_tile_heaps_of(Some("maybe")), None);
    }

    #[test]
    fn a_heap_of_chunks_is_one_size_in_the_card_and_holds_the_largest_chunk() {
        for kind in [Kind::CardTiles, Kind::CardGeometry] {
            assert_eq!(heap_size(kind), TILE_HEAP);
            assert!(kind.on_card());
            assert!(matches!(kind.place(), crate::hostmem::Place::Card));
            assert!((kind as usize) < KINDS);
        }
        assert!(TILE_HEAP.is_multiple_of(STEP) && TILE_HEAP < heap_size(Kind::Card));
        assert!(!Kind::Upload.on_card() && !Kind::ReadBack.on_card() && !Kind::Shared.on_card());
    }

    #[test]
    fn an_emptied_heap_is_released_once_its_kind_keeps_its_spares() {
        assert!(!release_on_put_back(1, 0));
        assert!(release_on_put_back(1, 1));
        for spares in [2, 4] {
            assert!(!release_on_put_back(spares, spares - 1));
            assert!(release_on_put_back(spares, spares));
        }
        assert!(release_on_put_back(0, 1), "a kind keeps at least one");
        assert_eq!(spares(Kind::Card), 1);
        assert!(spares(Kind::CardGeometry) > spares(Kind::CardTiles) && spares(Kind::CardTiles) > 1);
    }
}
