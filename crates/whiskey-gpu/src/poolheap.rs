//! The title's alias pool on the host: its resources' host copies share
//! memory where the title has them share physical pages.
//!
//! The title's render targets, the other textures its passes write and its
//! pass-lifetime buffers lie in one reservation, the alias pool, whose
//! address pages show few physical pages: resources whose passes do not
//! overlap are given the same pages.
//! A drive as a Series S had 1,739 MiB of addresses over 360 MiB of pages.
//! A host copy of memory of its own for each resource holds what the
//! addresses come to, not what the pages do: 1,072 MiB for the 530
//! resources used in one run, 1,645 for all 644.
//!
//! Here the pool's resources are placed in one heap, and two of them
//! overlap in it only if the title has them share a physical page. That
//! restriction is what makes the title's own records enough: the title
//! takes a resource into use by a barrier from the undefined layout, with
//! the discard flag or a clear behind it for a texture, and at that barrier
//! puts every resource that shares a page with it back to undefined
//! (`crate::barriers` passes them unchanged), which is what D3D12 asks of
//! resources that share memory. Two resources the title does not have
//! share get no such barriers between them, however far apart their passes
//! are, so they never overlap here. The title's pages cannot be followed
//! page by page: it gives a resource pages that are not next to each
//! other, and a placed resource is one range of its heap. So the layer
//! packs them itself under the restriction, which came to 387 MiB for
//! those 530 resources and 476 for the 644.
//!
//! **The members** are the title's objects at addresses in the pool
//! ([`member`], at `crate::resource` `create_at_address`; [`gone`] at their
//! end). The title places the pool and creates every object of it before
//! any is used, at start-up and again at a frame reset, where it frees the
//! reservation and takes a new one.
//!
//! **The layout** of a reservation is made at the first host copy asked
//! for in it ([`texture`], [`buffer`]): each member's size and alignment
//! from the device, the physical pages under it from `whiskey_hle`
//! (`crate::regions::pool_pages`), the members packed largest first at the
//! lowest offset where everything they would overlap shares a page with
//! them, and a heap of what that comes to. A host whose heaps hold one kind
//! of resource gets a heap for targets, one for other textures and one for
//! buffers. A member made after the layout, or whose description is not
//! the one laid out, gets memory of its own as before (counted).
//!
//! A placed resource holds its heap (private data), so a layout whose
//! reservation the title freed is dropped here and its heap goes with the
//! last resource in it.
//!
//! Sharing is for a card that has no room for a host copy each
//! (`crate::cardmem::share_pool`); with room, nothing here is used.
//!
//! **Kept apart** (`WHISKEY_ALIAS_GUARDS=0` lays the pool out as before):
//! the PC's texel layout of a texture is the card's own, not the console's,
//! so two members laid over each other on the host do not hold each
//! other's bytes where the console's do, and a member the title reads
//! across a discard (counting on what its pages held) reads the other's
//! texels instead. Three kinds are kept from that:
//! - a member of a format [`own_formats`] names (by default R11G11B10, the
//!   copy of the scene the water reads in the next frame: shared, it drew
//!   coloured dots along waterlines) overlaps no other;
//! - so does a target of the output's size in a format [`screen_formats`]
//!   names (by default the RGBA8 and RG8 pair the Focus view's composite
//!   reads: shared, it drew full-screen bands);
//! - the shoreline pair ([`kept_apart`]) overlaps only where the title lays
//!   the two over each other whole, each all in what they have in common
//!   (in part, a blue fringe at the shore).
//!
//! Memory of their own is taken where the bytes it costs fit the card's room
//! ([`fits`]; else the layout is made without, and the log says so), or
//! whatever it costs where a variable names the formats. Asked for
//! (`WHISKEY_ALIAS_BYTES=1`, [`bytes_on`]), any two overlap by no more than
//! the bytes they have in common on the console's pages, at the cost of
//! some hundreds of MB more.
//!
//! Lock order: [`STATE`] is taken under a texture's own lock
//! (`crate::resource` `hosted`); a buffer's copy asks for its place with no
//! lock of `crate::shadow`'s held. Under it only the reservations' lock
//! (`crate::regions`) is taken, and `whiskey_hle`'s table of pages is
//! asked without waiting for it. A place is fixed per member and nothing
//! is reserved by asking: a copy made and let go unused (another thread's
//! was stored first) leaves nothing behind.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS, D3D12_FEATURE_DATA_D3D12_OPTIONS, D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_HEAP_TIER_2, ID3D12Heap,
    ID3D12Resource,
};

const PAGE: usize = 64 << 10;

/// A title object at an address of the pool.
struct Member {
    /// The object (several may be made at one address; the last is the
    /// member).
    object: usize,
    /// The end of its title memory.
    end: usize,
    /// Its host copy's description (a buffer's: its bytes on 64 KiB), and
    /// the formats a texture's host copy is made castable to
    /// (`crate::formatviews::casts_for`).
    desc: D3D12_RESOURCE_DESC,
    casts: Box<[u32]>,
}

/// Where a member's host copy lies.
struct Place {
    heap: usize,
    offset: u64,
    desc: D3D12_RESOURCE_DESC,
    /// Laid out with memory of its own (the guards' members, module
    /// comment): what another member wrote is never in it.
    alone: bool,
}

/// A reservation's layout.
struct Layout {
    range: (usize, usize),
    /// Which placement of the pool it is of
    /// (`crate::regions::pool_placements`).
    placement: u64,
    heaps: Vec<ID3D12Heap>,
    places: HashMap<usize, Place>,
}

#[derive(Default)]
struct State {
    /// By address.
    members: BTreeMap<usize, Member>,
    layouts: Vec<Layout>,
    /// Reservations (with their placement) no heap could be made for: not
    /// tried again.
    refused: Vec<(usize, usize, u64)>,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

// Since the start.
const LAID_OUT: usize = 0;
const PLACED_TEXTURES: usize = 1;
const PLACED_BUFFERS: usize = 2;
/// A host copy asked for at a pool address that the layout does not have
/// (made after it), and one whose description is not the one laid out.
const LATE: usize = 3;
const UNLIKE: usize = 4;
/// The pages could not be asked without waiting; a heap was refused; a
/// placement was refused (the caller then makes the copy on its own).
const BUSY: usize = 5;
const NO_HEAP: usize = 6;
const REFUSED: usize = 7;
/// Members given memory of their own ([`own_formats`]); layouts made without
/// that because its bytes did not fit the card's room ([`fits`]).
const ISOLATED: usize = 8;
const ISOLATION_REFUSED: usize = 9;
const COUNTS: usize = 10;
static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// Of the layout made last: members, the bytes of a host copy each, the
/// heaps' bytes.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The title made `object`, of host description `desc`, at `[address,
/// end)` (a buffer's: its bytes on 64 KiB): a member, if the address is in
/// the pool.
/// `casts`: the formats a texture's host copy is made castable to.
pub(crate) fn member(object: usize, address: usize, end: usize, desc: D3D12_RESOURCE_DESC, casts: Box<[u32]>) {
    if crate::regions::pool_range_of(address).is_none() {
        return;
    }
    state().get_or_insert_with(State::default).members.insert(address, Member { object, end, desc, casts });
}

/// `object` at `address` ended.
pub(crate) fn gone(object: usize, address: usize) {
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    if s.members.get(&address).is_some_and(|m| m.object == object) {
        s.members.remove(&address);
    }
}

/// Where the host copy of the texture at `address`, of host description
/// `desc`, is placed: the heap and the offset. `None`: it is made with
/// memory of its own.
pub(crate) fn texture(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<(ID3D12Heap, u64)> {
    let found = place(address, desc);
    if found.is_some() {
        COUNT[PLACED_TEXTURES].fetch_add(1, Relaxed);
    }
    found
}

/// As [`texture`], for the host copy of the buffer at `address` of `size`
/// bytes (on 64 KiB).
pub(crate) fn buffer(address: usize, size: u64) -> Option<(ID3D12Heap, u64)> {
    let found = place(address, &buffer_desc(size));
    if found.is_some() {
        COUNT[PLACED_BUFFERS].fetch_add(1, Relaxed);
    }
    found
}

/// A placement the host refused: the caller made the copy on its own.
pub(crate) fn refused() {
    COUNT[REFUSED].fetch_add(1, Relaxed);
}

/// Whether each texture placed in the pool's heap is initialised before its
/// first use (`WHISKEY_ALIAS_INIT`; `0` turns it off): a barrier from the
/// undefined layout to the one it was made in, with the discard flag, on
/// the graphics queue ahead of the first submission after it was made
/// ([`to_init`], `crate::host` `pool_init_send`). D3D12 asks it of a placed
/// target or depth texture (cleared, discarded or copied into whole before
/// it is used: its compression data is made no other way); a committed one
/// comes ready. The console's memory needs nothing of the sort, and the
/// title was seen to take a target of the pool into use at its first frame
/// without it: on an 8 GB budget the device was lost at the world's first
/// frames in 12 of 62 runs with the pool shared, in 0 of 25 with this, and
/// the frame times alike (clancy-larp's runs). From clancy-larp
/// (ka1qux/clancy-larp, GPL-3.0-or-later) 6944a2d and 848fdc1.
pub(crate) fn init_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let on = crate::perf_flags::switch("WHISKEY_ALIAS_INIT", true);
        if !on {
            tracing::info!("alias pool: textures placed in its heap are not initialised before their first use (WHISKEY_ALIAS_INIT=0)");
        }
        on
    });
    *ON
}

/// Textures placed in the pool's heap and not initialised yet, each with
/// the host layout it was made in ([`init_on`]).
static TO_INIT: Mutex<Vec<(ID3D12Resource, u32)>> = Mutex::new(Vec::new());

/// `texture`, just placed in the pool's heap in host layout `layout`, is
/// initialised ahead of the next submission ([`init_on`]).
pub(crate) fn to_init(texture: &ID3D12Resource, layout: u32) {
    TO_INIT.lock().unwrap_or_else(|e| e.into_inner()).push((texture.clone(), layout));
}

/// The textures [`to_init`] gave since the last call.
pub(crate) fn take_to_init() -> Vec<(ID3D12Resource, u32)> {
    let mut all = TO_INIT.lock().unwrap_or_else(|e| e.into_inner());
    if all.is_empty() {
        return Vec::new();
    }
    std::mem::take(&mut *all)
}

/// `resource`, placed in `heap`, holds it until the host destroys it.
/// `false` where it cannot be made to (said once): the caller lets the
/// resource go and makes the copy on its own.
pub(crate) fn hold(resource: &ID3D12Resource, heap: &ID3D12Heap) -> bool {
    // SAFETY: a plain call on a live object; the host takes a reference of
    // its own to the heap and releases it when it destroys the resource.
    match unsafe { resource.SetPrivateDataInterface(&KEY, heap) } {
        Ok(()) => true,
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "alias pool: a resource placed in its heap could not be made to hold the heap: made on its own (said once)"));
            false
        }
    }
}

/// The private data a resource placed in the pool's heap holds the heap by
/// ([`hold`]).
// {8E0B2F64-6C1D-4E57-9A33-51D0C7A4E2B9}
const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x8e0b2f64_6c1d_4e57_9a33_51d0c7a4e2b9);

/// Whether the member at `address` shares its memory with others in the
/// layout it was placed by: `false` only for one the guards gave memory of
/// its own, which `WHISKEY_POOL_ZEROS` then leaves alone (`crate::barriers`
/// `zeros_on`): the title reads those through the discard, and zeros there
/// are the bands and the dots the guards take away. A member no layout
/// knows of is taken to share.
pub(crate) fn shares(address: usize) -> bool {
    let g = state();
    let Some(s) = g.as_ref() else { return true };
    !s.layouts.iter().filter_map(|l| l.places.get(&address)).any(|p| p.alone)
}

/// Whether `resource` was placed in the pool's heap ([`hold`]): memory it
/// may share with other members.
pub(crate) fn in_heap(resource: &ID3D12Resource) -> bool {
    let mut size = 0u32;
    // SAFETY: a size query on a live object; no data is written.
    unsafe { resource.GetPrivateData(&KEY, &mut size, None) }.is_ok() && size > 0
}

/// The description of a host buffer of `size` bytes, as
/// `Host::uav_buffer_from` makes it.
pub(crate) fn buffer_desc(size: u64) -> D3D12_RESOURCE_DESC {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

fn same(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    (a.Dimension, a.Width, a.Height, a.DepthOrArraySize, a.MipLevels, a.Format, a.SampleDesc.Count, a.SampleDesc.Quality, a.Flags)
        == (b.Dimension, b.Width, b.Height, b.DepthOrArraySize, b.MipLevels, b.Format, b.SampleDesc.Count, b.SampleDesc.Quality, b.Flags)
}

fn place(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<(ID3D12Heap, u64)> {
    let range = crate::regions::pool_range_of(address)?;
    if !crate::cardmem::share_pool() {
        return None;
    }
    let placement = crate::regions::pool_placements();
    // The card's figures, for a layout to be made here ([`fits`]): asked
    // with no lock of ours held (`crate::cardmem` takes its own).
    let figures = crate::cardmem::figures();
    let mut g = state();
    let s = g.as_mut()?;
    if !s.layouts.iter().any(|l| l.range == range && l.placement == placement) {
        // The layouts of placements before this one go, and of reservations
        // the title freed: their heaps stay with what is still placed in
        // them.
        let live = crate::regions::pool_ranges();
        s.layouts.retain(|l| l.placement == placement && live.contains(&l.range));
        s.refused.retain(|r| r.2 == placement && live.contains(&(r.0, r.1)));
        if s.refused.contains(&(range.0, range.1, placement)) {
            return None;
        }
        match lay_out(&s.members, range, placement, figures) {
            Ok(layout) => s.layouts.push(layout),
            Err(Why::Busy) => {
                COUNT[BUSY].fetch_add(1, Relaxed);
                return None;
            }
            Err(Why::NoHeap) => {
                COUNT[NO_HEAP].fetch_add(1, Relaxed);
                s.refused.push((range.0, range.1, placement));
                return None;
            }
        }
    }
    let layout = s.layouts.iter().find(|l| l.range == range && l.placement == placement)?;
    let Some(place) = layout.places.get(&address) else {
        COUNT[LATE].fetch_add(1, Relaxed);
        return None;
    };
    if !same(&place.desc, desc) {
        COUNT[UNLIKE].fetch_add(1, Relaxed);
        return None;
    }
    Some((layout.heaps[place.heap].clone(), place.offset))
}

enum Why {
    Busy,
    NoHeap,
}

/// Which heap a resource of `desc` goes in on a host whose heaps hold one
/// kind: targets, other textures, buffers.
fn kind(desc: &D3D12_RESOURCE_DESC) -> usize {
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        2
    } else if (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0 {
        0
    } else {
        1
    }
}

/// The card's budget under which the alias pool's heaps are asked to be the
/// last of the layer's memory Windows moves out of the card ([`keep_resident`]).
const TIGHT_BUDGET: u64 = 10 << 30;

/// Asks Windows to keep `heap`, one of the alias pool's, in the card's own
/// memory before the layer's other memory, on a card whose budget is under
/// [`TIGHT_BUDGET`]. The title draws every frame's passes in the pool, and an
/// 8 GB card runs at its budget in town: past it Windows moves what it
/// likes to the PC's memory, and with the pool among that every frame
/// slowed after 15 to 20 minutes of play (the report of larp issue #186).
fn keep_resident(host: &crate::host::Host, heap: &ID3D12Heap) {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESIDENCY_PRIORITY_HIGH, ID3D12Device1, ID3D12Pageable};
    use windows::core::Interface;
    if !host.video_memory_groups().is_some_and(|g| g[0][0] > 0 && g[0][0] < TIGHT_BUDGET) {
        return;
    }
    let (Ok(device), Ok(pageable)) = (host.device.cast::<ID3D12Device1>(), heap.cast::<ID3D12Pageable>()) else {
        return;
    };
    let objects = [Some(pageable)];
    let priority = D3D12_RESIDENCY_PRIORITY_HIGH;
    // SAFETY: one live object and its priority, read during the call.
    match unsafe { device.SetResidencyPriority(1, objects.as_ptr(), &priority) } {
        Ok(()) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::info!("alias pool: its heaps kept in the card's memory first (a budget under 10 GB)"));
        }
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "alias pool: its heaps' residency priority not set (said once)"));
        }
    }
}

/// The layout of reservation `range`, the pool's `placement`th, for
/// `members` (module comment), with the card's `figures` of the moment.
fn lay_out(
    members: &BTreeMap<usize, Member>,
    range: (usize, usize),
    placement: u64,
    figures: Option<crate::cardmem::Figures>,
) -> Result<Layout, Why> {
    let host = crate::host::host().ok_or(Why::NoHeap)?;
    let pages = crate::regions::pool_pages(range.0, range.1).ok_or(Why::Busy)?;
    // (The pages come in address order, each with its address.)
    let under = |from: usize, to: usize| {
        let first = pages.partition_point(|p| p.0 < from & !(PAGE - 1));
        pages[first..].iter().take_while(move |p| p.0 < to).copied()
    };
    struct One {
        address: usize,
        desc: D3D12_RESOURCE_DESC,
        size: u64,
        alignment: u64,
        heap: usize,
        /// Its bytes of title memory (its host copy's are `size`).
        bytes: u64,
        /// Each of the title's pages under it, with the bytes of it the
        /// member has.
        spans: Vec<Span>,
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a structure of the size given.
    let one_heap = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    }
    .is_ok()
        && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0;
    let mut ones: Vec<One> = Vec::new();
    for (&address, m) in members.range(range.0..range.1) {
        let spans: Vec<Span> =
            under(address, m.end).map(|(at, page)| (page, address.max(at) - at, m.end.min(at + PAGE) - at)).collect();
        // One the title gave no pages has no memory of the pool's.
        if spans.is_empty() {
            continue;
        }
        let (size, alignment) = if m.desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
            (m.desc.Width.next_multiple_of(PAGE as u64), PAGE as u64)
        } else {
            // SAFETY: a plain query on a live device.
            let info = unsafe { host.device.GetResourceAllocationInfo(0, &[m.desc]) };
            if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
                continue;
            }
            // What it takes made castable, where the host says: no less
            // than that.
            let castable = castable_info(host, &m.desc, &m.casts);
            (
                info.SizeInBytes.max(castable.map_or(0, |c| c.0)),
                info.Alignment.max(castable.map_or(0, |c| c.1)).max(PAGE as u64),
            )
        };
        ones.push(One {
            address,
            desc: m.desc,
            size,
            alignment,
            heap: if one_heap { 0 } else { kind(&m.desc) },
            bytes: (m.end - address) as u64,
            spans,
        });
    }
    let spans: Vec<&[Span]> = ones.iter().map(|o| o.spans.as_slice()).collect();
    let (shares, common) = sharing(&spans);
    // What is kept apart (module comment): members of their own, and the
    // shoreline pair where it overlaps in part.
    let guards = guards_on();
    let (policy, screen, output) = (own_formats(), screen_formats(), run_output());
    let by_format: Vec<bool> = ones.iter().map(|o| guards && policy.formats.contains(&o.desc.Format.0)).collect();
    let by_size: Vec<bool> = ones.iter().map(|o| guards && screen_member(&o.desc, &screen.formats, output)).collect();
    // Named by a variable, whatever they cost; else where that fits.
    let forced: Vec<bool> =
        (0..ones.len()).map(|i| (by_format[i] && policy.named) || (by_size[i] && screen.named)).collect();
    let wanted: Vec<bool> = (0..ones.len()).map(|i| by_format[i] || by_size[i]).collect();
    let apart = |i: usize, j: usize| {
        guards && kept_apart((&ones[i].desc, ones[i].bytes), (&ones[j].desc, ones[j].bytes), common[i][j])
    };
    let slots: Vec<Slot> =
        ones.iter().map(|o| Slot { size: o.size, alignment: o.alignment, heap: o.heap, address: o.address }).collect();
    let heaps_n = if one_heap { 1 } else { 3 };
    // With `WHISKEY_ALIAS_BYTES=1`, how far two may overlap ([`room`]).
    let room = bytes_on().then(|| room(&common, &ones.iter().map(|o| (o.size, o.bytes)).collect::<Vec<_>>()));
    // Largest first, each at the lowest offset (0, or the end of one
    // placed) where everything placed that it would overlap shares a page
    // with it and may overlap it (by no more than their room, where that is
    // asked); the members `own` overlap none.
    let packed = |own: &[bool]| {
        pack(&slots, heaps_n, |i, j, bytes| {
            shares[i][j] && !own[i] && !own[j] && !apart(i, j) && room.as_ref().is_none_or(|r| bytes <= r[i][j])
        })
    };
    let total = |placed: &[Vec<(u64, u64, usize)>]| placed.iter().map(|there| heap_size(there, &slots).0).sum::<u64>();
    let mut own: &[bool] = &wanted;
    let (offsets, placed) = if wanted != forced {
        // Their own memory costs what the layout grows by: taken where that
        // fits the card's room, else the layout without it.
        let with = packed(&wanted);
        let without = packed(&forced);
        let more = total(&with.1).saturating_sub(total(&without.1));
        if fits(figures, more) {
            with
        } else {
            own = &forced;
            COUNT[ISOLATION_REFUSED].fetch_add(1, Relaxed);
            tracing::info!(
                more_mb = more >> 20,
                used_mb = figures.map(|f| f.used >> 20),
                target_mb = figures.map(|f| f.target() >> 20),
                "alias pool: its members of their own formats share as the others do, the bytes that takes not fitting \
                 the card's room (the water's copy of the scene may show dots along waterlines, the Focus view bands)"
            );
            without
        }
    } else {
        packed(&forced)
    };
    let of_their_own = |rule: &[bool]| (0..ones.len()).filter(|&i| own[i] && rule[i]).count();
    let (by_format_n, by_size_n) = (of_their_own(&by_format), of_their_own(&by_size));
    COUNT[ISOLATED].fetch_add(own.iter().filter(|&&b| b).count() as u64, Relaxed);
    let pairs_apart =
        (0..ones.len()).map(|i| (i + 1..ones.len()).filter(|&j| shares[i][j] && apart(i, j)).count()).sum::<usize>();
    let flags: [D3D12_HEAP_FLAGS; 3] = if one_heap {
        [D3D12_HEAP_FLAG_NONE; 3]
    } else {
        [D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS]
    };
    let mut heaps: Vec<ID3D12Heap> = Vec::new();
    let mut held = 0u64;
    for (n, there) in placed.iter().enumerate() {
        let (size, alignment) = heap_size(there, &slots);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: size,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: alignment,
            Flags: flags[n],
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
        let Some(heap) = made.as_ref().ok().and(heap) else {
            tracing::warn!(
                error = ?made.err(),
                bytes = desc.SizeInBytes,
                "alias pool: no heap for its host copies: each gets memory of its own"
            );
            return Err(Why::NoHeap);
        };
        crate::hostmem::heap(crate::hostmem::Pool::AliasPool, &heap);
        crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, heap {n}", range.0, range.1 - range.0));
        keep_resident(host, &heap);
        held += desc.SizeInBytes;
        heaps.push(heap);
    }
    let alone: Vec<bool> = own.to_vec();
    let own: u64 = ones.iter().map(|o| o.size).sum();
    COUNT[LAID_OUT].fetch_add(1, Relaxed);
    LAST[0].store(ones.len() as u64, Relaxed);
    LAST[1].store(own, Relaxed);
    LAST[2].store(held, Relaxed);
    // (Once a layout, a few a run: what was kept apart is for a reader of
    // the log to see.)
    tracing::info!(
        guards,
        own_formats = ?policy.formats,
        members_of_their_own = by_format_n,
        screen_formats = ?screen.formats,
        output = ?output,
        screen_members = by_size_n,
        shoreline_pairs_apart = pairs_apart,
        "alias pool: {:#x}+{:#x} laid out on the host: {} members of {} with pages under them, {} MB with memory of its \
         own each, {} MB in {} heap(s), members overlapping only where the title has them share a page",
        range.0,
        range.1 - range.0,
        ones.len(),
        members.range(range.0..range.1).count(),
        own >> 20,
        held >> 20,
        heaps.len(),
    );
    let places = ones
        .iter()
        .enumerate()
        .map(|(i, o)| (o.address, Place { heap: o.heap, offset: offsets[i], desc: o.desc, alone: alone[i] }))
        .collect();
    Ok(Layout { range, placement, heaps, places })
}

/// One of the title's pages under a member: the page, and the bytes of it
/// the member has (from, to).
type Span = ([usize; 2], usize, usize);

/// Over the title's pages under each member (`spans`), which two share a
/// page (`[i][j]`), and the bytes they have in common in those pages (where
/// their ranges of one page meet, summed over the pages): two that share a
/// page may have none in common.
fn sharing(spans: &[&[Span]]) -> (Vec<Vec<bool>>, Vec<Vec<u64>>) {
    let n = spans.len();
    let mut by_page: HashMap<[usize; 2], Vec<(usize, usize, usize)>> = HashMap::new();
    for (i, its) in spans.iter().enumerate() {
        for &(page, from, to) in its.iter() {
            by_page.entry(page).or_default().push((i, from, to));
        }
    }
    let mut shares = vec![vec![false; n]; n];
    let mut common = vec![vec![0u64; n]; n];
    for there in by_page.values() {
        for &(i, from_i, to_i) in there {
            for &(j, from_j, to_j) in there {
                if i != j {
                    shares[i][j] = true;
                    common[i][j] += to_i.min(to_j).saturating_sub(from_i.max(from_j)) as u64;
                }
            }
        }
    }
    (shares, common)
}

/// How far the host copies of two members may overlap, in bytes (`[i][j]`),
/// with `WHISKEY_ALIAS_BYTES=1` ([`bytes_on`]): the bytes the two have in
/// common on the console's pages (`common`, [`sharing`]), scaled to each
/// one's host copy (`sizes`: host bytes, title bytes), the smaller of the
/// two. Two with no byte in common get none.
fn room(common: &[Vec<u64>], sizes: &[(u64, u64)]) -> Vec<Vec<u64>> {
    let host = |bytes: u64, k: usize| (u128::from(bytes) * u128::from(sizes[k].0) / u128::from(sizes[k].1.max(1))) as u64;
    (0..sizes.len()).map(|i| (0..sizes.len()).map(|j| host(common[i][j], i).min(host(common[i][j], j))).collect()).collect()
}

/// Whether two members overlap by no more than their bytes in common
/// ([`room`]): `WHISKEY_ALIAS_BYTES=1`; off unless asked.
///
/// Where the console leaves part of a member's memory to it alone, what it
/// held there is still there at its next use, and the title may read it
/// whatever its barriers say: overlapping two anywhere they share a page
/// left coloured outlines along edges, on cards that share the pool. Kept
/// within their bytes in common, the pool grows: on an 8 GB card's limits
/// (Series S, 1440p) it came to 1,928 MB against 1,287 MB, the card's use
/// to 7.8 GB against 7.1 GB, past the layer's target of 6.7 GB, frame rates
/// the same (clancy-larp's runs). So it is a choice for a card with memory
/// to spare, not checked against the card's room. From clancy-larp
/// (ka1qux/clancy-larp, GPL-3.0-or-later) af2b98c and f09c5c2, VODKA's
/// overlap limit (skuza-oss/vodka, GPL-3.0-or-later).
fn bytes_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let on = std::env::var("WHISKEY_ALIAS_BYTES").is_ok_and(|v| matches!(v.trim(), "1" | "on"));
        if on {
            tracing::info!(
                "alias pool: members overlap by no more than the bytes they share on the console (WHISKEY_ALIAS_BYTES=1): \
                 more card memory"
            );
        }
        on
    });
    *ON
}

/// What [`pack`] needs of a member: its host copy's size and alignment, its
/// heap, and its address (the order among members of one size).
#[derive(Clone, Copy)]
struct Slot {
    size: u64,
    alignment: u64,
    heap: usize,
    address: usize,
}

/// `slots` packed in `heaps` heaps: largest first (by address among equal
/// sizes), each at the lowest offset on its alignment, 0 or the end of one
/// placed, where every member placed that it would overlap lets it
/// (`allow(i, j, bytes)`, for `bytes` of overlap). Each one's offset, and
/// each heap's members as (from, to, member).
fn pack(slots: &[Slot], heaps: usize, allow: impl Fn(usize, usize, u64) -> bool) -> (Vec<u64>, Vec<Vec<(u64, u64, usize)>>) {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(slots[i].size), slots[i].address));
    let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps];
    let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps];
    let mut offsets = vec![0u64; slots.len()];
    for &i in &order {
        let one = slots[i];
        let there = &mut placed[one.heap];
        // (The end of the last one placed always takes it: nothing lies
        // past that.)
        let at = ends[one.heap]
            .iter()
            .map(|&end| end.next_multiple_of(one.alignment))
            .find(|&at| {
                there.iter().all(|&(from, to, j)| {
                    to <= at || from >= at + one.size || allow(i, j, to.min(at + one.size) - from.max(at))
                })
            })
            .unwrap_or(0);
        offsets[i] = at;
        there.push((at, at + one.size, i));
        let end = at + one.size;
        let ends = &mut ends[one.heap];
        if let Err(spot) = ends.binary_search(&end) {
            ends.insert(spot, end);
        }
    }
    (offsets, placed)
}

/// The size and alignment of a heap of the members `there` of `slots`
/// ([`pack`]): to the end of the last, on 64 KiB and on the largest
/// alignment among them.
fn heap_size(there: &[(u64, u64, usize)], slots: &[Slot]) -> (u64, u64) {
    let top = there.iter().map(|p| p.1).max().unwrap_or(0).max(PAGE as u64).next_multiple_of(PAGE as u64);
    let alignment = there.iter().map(|p| slots[p.2].alignment).max().unwrap_or(PAGE as u64);
    (top.next_multiple_of(alignment), alignment)
}

/// Whether members are kept apart (module comment): unless
/// `WHISKEY_ALIAS_GUARDS=0`, which lays the pool out as before.
fn guards_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let on = crate::perf_flags::switch("WHISKEY_ALIAS_GUARDS", true);
        if !on {
            tracing::info!("alias pool: nothing kept apart, laid out as before (WHISKEY_ALIAS_GUARDS=0)");
        }
        on
    });
    *ON
}

/// The formats whose members overlap no other (module comment).
struct OwnFormats {
    formats: Vec<i32>,
    /// Named by `WHISKEY_ALIAS_OWN`: taken whatever they cost, not only
    /// where that fits the card's room ([`fits`]).
    named: bool,
}

/// The formats `WHISKEY_ALIAS_OWN` names (DXGI format numbers by commas or
/// spaces; empty, or no number: none), else R11G11B10 (26).
///
/// R11G11B10 is the copy of the scene the water reads in the next frame.
/// Shared with another member, it took that one's texels at its edge:
/// coloured dots along waterlines. Sharing only where the title shares all
/// of the smaller one's pages did not take them away on every card (an RX
/// 9070 XT still showed some); memory of its own did. It costs the copy's
/// size, about 20 MB at 1440p. From clancy-larp (ka1qux/clancy-larp,
/// GPL-3.0-or-later) 4a46881 and adae0ed, with the room it must fit from
/// VODKA (skuza-oss/vodka, GPL-3.0-or-later).
fn own_formats() -> &'static OwnFormats {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R11G11B10_FLOAT;
    static OWN: std::sync::LazyLock<OwnFormats> = std::sync::LazyLock::new(|| {
        let named = std::env::var("WHISKEY_ALIAS_OWN").ok();
        OwnFormats { formats: formats_named(named.as_deref(), &[DXGI_FORMAT_R11G11B10_FLOAT.0]), named: named.is_some() }
    });
    &OWN
}

/// The formats whose targets of the output's size overlap no other
/// ([`screen_member`]): those `WHISKEY_ALIAS_OWN_SCREEN` names (as
/// [`formats_named`] reads them; empty: none), else R8G8B8A8 (28) and R8G8
/// (49).
///
/// With the title's own upscaler at the full size, the composite of the
/// Focus view samples two targets of the output's size, of these formats,
/// across a discard: while they shared host memory with other members it
/// was drawn with full-screen bands, and clean once they did not (zeroed on
/// the discard instead, still banded). That the title counts on their bytes
/// across the discard is inferred from that, not seen. They cost their
/// memory: about 13 MB at 1080p, four times that at 4K. From VODKA
/// (skuza-oss/vodka, GPL-3.0-or-later) pull request 2434.
fn screen_formats() -> &'static OwnFormats {
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM};
    static SCREEN: std::sync::LazyLock<OwnFormats> = std::sync::LazyLock::new(|| {
        let named = std::env::var("WHISKEY_ALIAS_OWN_SCREEN").ok();
        let default = [DXGI_FORMAT_R8G8B8A8_UNORM.0, DXGI_FORMAT_R8G8_UNORM.0];
        OwnFormats { formats: formats_named(named.as_deref(), &default), named: named.is_some() }
    });
    &SCREEN
}

/// Whether a member of `desc` is a target of the output's size (`output`,
/// once known) in one of `formats`: one 2D slice, one level.
fn screen_member(desc: &D3D12_RESOURCE_DESC, formats: &[i32], output: Option<(u32, u32)>) -> bool {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DIMENSION_TEXTURE2D;
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.DepthOrArraySize == 1
        && desc.MipLevels == 1
        && formats.contains(&desc.Format.0)
        && output.is_some_and(|(w, h)| (desc.Width, desc.Height) == (u64::from(w), h))
}

/// The run's output size ([`output_is`]).
static OUTPUT: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();

/// The run's output size, once the title's first settings apply has made it
/// current (`whiskey_hle` settings): the size the title makes its
/// screen-sized targets at, for the run (it makes its back buffers once).
/// The first size given stays; a size of 0 is none.
pub fn output_is(width: u32, height: u32) {
    if width > 0 && height > 0 && OUTPUT.set((width, height)).is_ok() {
        tracing::debug!(width, height, "alias pool: the run's output size");
    }
}

/// The run's output size, if [`output_is`] has given it: until then the
/// rule of [`screen_formats`] is off.
fn run_output() -> Option<(u32, u32)> {
    OUTPUT.get().copied()
}

/// DXGI format numbers by commas or spaces (empty, or no number: none);
/// `default` where the variable is not set.
fn formats_named(var: Option<&str>, default: &[i32]) -> Vec<i32> {
    match var {
        None => default.to_vec(),
        Some(v) => v.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|w| w.trim().parse::<i32>().ok()).collect(),
    }
}

/// Whether the members of `a` and `b`, each with its bytes of title memory,
/// `common` of them in common on the title's pages, are kept apart on the
/// host though they share a page: the shoreline pair ([`shoreline_pair`]),
/// unless each lies whole in what they have in common (the title lays the
/// two exactly over each other). One whole in the other is not enough: the
/// larger still holds bytes the console leaves to it alone.
fn kept_apart((a, bytes_a): (&D3D12_RESOURCE_DESC, u64), (b, bytes_b): (&D3D12_RESOURCE_DESC, u64), common: u64) -> bool {
    if common >= bytes_a && common >= bytes_b {
        return false;
    }
    shoreline_pair(a, b)
}

/// The shoreline pair: an RGBA32F texture the title writes as unordered
/// access and samples later, and an R11G11B10 target it draws into and
/// writes, of which the console has part in the other's pages. The card's
/// layout of each is its own: laid over each other on the host even at the
/// console's offsets, they left a blue fringe along the shore. Told by
/// format, dimension and use, whatever other uses either allows. From VODKA
/// (skuza-oss/vodka, GPL-3.0-or-later) pull requests 443 and 2209.
fn shoreline_pair(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS};
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT};
    let (storage, target) = match (a.Format, b.Format) {
        (DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R11G11B10_FLOAT) => (a, b),
        (DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT) => (b, a),
        _ => return false,
    };
    let unordered = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    let drawn = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | unordered;
    storage.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && target.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && (storage.Flags & unordered) == unordered
        && (target.Flags & drawn) == drawn
}

/// Whether `bytes` more of the pool fit the card's room by `figures`: under
/// the layer's target with the streamed textures' reserve kept
/// (`crate::cardmem`). No figures: not known to, so they do not. An 8 GB
/// card that took more of the pool than it had room for went past its
/// budget and lost the device (VODKA pull request 1596).
fn fits(figures: Option<crate::cardmem::Figures>, bytes: u64) -> bool {
    figures.is_some_and(|f| bytes <= f.target().saturating_sub(f.used).saturating_sub(f.reserve()))
}

#[cfg(test)]
mod kept_apart_tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        D3D12_RESOURCE_FLAG_NONE,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    };

    #[test]
    fn the_water_copy_has_its_own_memory_by_default_and_the_variable_wins() {
        assert_eq!(formats_named(None, &[26]), vec![26]);
        assert_eq!(formats_named(Some(""), &[26]), Vec::<i32>::new());
        assert_eq!(formats_named(Some("26, 10 24"), &[26]), vec![26, 10, 24]);
        assert_eq!(formats_named(Some("none"), &[26]), Vec::<i32>::new());
    }

    #[test]
    fn pages_shared_and_bytes_in_common_are_told_apart() {
        // Page A: member 0 all of it, member 1 its first 16 KiB. Page B: member
        // 1 alone. Page C: member 2 its first half, member 3 its second half.
        let a = [([0, 1], 0, 0x10000)];
        let b = [([0, 1], 0, 0x4000), ([0, 2], 0, 0x10000)];
        let c = [([0, 3], 0, 0x8000)];
        let d = [([0, 3], 0x8000, 0x10000)];
        let (shares, common) = sharing(&[&a, &b, &c, &d]);
        assert!(shares[0][1] && shares[1][0]);
        assert_eq!((common[0][1], common[1][0]), (0x4000, 0x4000));
        assert!(!shares[0][2] && !shares[1][3]);
        // Two of one page with no byte in common share it all the same.
        assert!(shares[2][3]);
        assert_eq!(common[2][3], 0);
        assert!(!shares[0][0]);
    }

    #[test]
    fn members_overlap_only_where_they_are_let() {
        let slot = |size: u64, address: usize| Slot { size, alignment: 1, heap: 0, address };
        // A (8) may overlap C (4); B (6) none.
        let slots = [slot(8, 0), slot(6, 1), slot(4, 2)];
        let a_and_c = |i: usize, j: usize| matches!((i, j), (0, 2) | (2, 0));
        let (offsets, placed) = pack(&slots, 1, |i, j, _| a_and_c(i, j));
        assert_eq!(offsets, [0, 8, 0]);
        assert_eq!(heap_size(&placed[0], &slots), (PAGE as u64, 1));
        // Let by no more than 2 bytes, C goes past B.
        let (offsets, _) = pack(&slots, 1, |i, j, bytes| a_and_c(i, j) && bytes <= 2);
        assert_eq!(offsets, [0, 8, 14]);
        // In heaps of their own, none meets another.
        let apart = [Slot { heap: 1, ..slots[0] }, slots[1], Slot { heap: 2, ..slots[2] }];
        let (offsets, placed) = pack(&apart, 3, |_, _, _| false);
        assert_eq!(offsets, [0, 0, 0]);
        assert_eq!(placed.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 1]);
    }

    #[test]
    fn the_shoreline_pair_is_kept_apart_only_where_it_overlaps_in_part() {
        let storage = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let target = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            Flags: storage.Flags | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..storage
        };
        let (full, part) = (4 << 20, 960 << 10);
        assert!(kept_apart((&storage, full), (&target, part), part));
        assert!(kept_apart((&target, part), (&storage, full), part));
        assert!(!kept_apart((&storage, full), (&target, full), full));
        // Other uses allowed besides change nothing.
        let both = D3D12_RESOURCE_DESC { Flags: target.Flags | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS, ..target };
        assert!(kept_apart((&storage, full), (&both, part), part));
        // Another format, a target only drawn into or only written, or one
        // that is only sampled, is no shoreline pair.
        let mask = D3D12_RESOURCE_DESC { Format: DXGI_FORMAT_R8_UNORM, ..target };
        let drawn = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..target };
        let sampled = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..target };
        for other in [mask, drawn, sampled] {
            assert!(!kept_apart((&storage, full), (&other, part), part));
        }
    }

    #[test]
    fn members_overlap_by_no_more_than_the_bytes_they_share_on_the_console() {
        // Page A: member 0 has all of it, member 1 its first 16 KiB. Page B:
        // member 1 alone. Member 2 has a page of its own.
        let a = [([0, 1], 0, 0x10000)];
        let b = [([0, 1], 0, 0x4000), ([0, 2], 0, 0x10000)];
        let c = [([0, 3], 0, 0x8000)];
        let (_, common) = sharing(&[&a, &b, &c]);
        // Host copies the size of the title's, but member 1's twice its.
        let room = room(&common, &[(0x10000, 0x10000), (0x28000, 0x14000), (0x8000, 0x8000)]);
        // 16 KiB in common: 16 KiB of member 0's copy, 32 KiB of member 1's;
        // the smaller.
        assert_eq!((room[0][1], room[1][0]), (0x4000, 0x4000));
        assert_eq!((room[0][2], room[2][1]), (0, 0));
        // Packed with that room: member 1 goes past member 0's first 48 KiB.
        let slot = |size: u64, address: usize| Slot { size, alignment: 0x4000, heap: 0, address };
        let slots = [slot(0x10000, 0), slot(0x28000, 1)];
        let (offsets, _) = pack(&slots, 1, |i, j, bytes| bytes <= room[i][j]);
        assert_eq!(offsets, [0x28000, 0]);
        let (offsets, _) = pack(&slots, 1, |_, _, _| true);
        assert_eq!(offsets, [0, 0]);
    }

    #[test]
    fn output_sized_targets_of_the_screen_formats_are_told_and_no_others() {
        use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_DIMENSION_TEXTURE3D};
        let formats = formats_named(None, &[28, 49]);
        let output = Some((1920, 1080));
        let target = |format: i32, width: u64, height: u32| D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(format),
            Width: width,
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            ..Default::default()
        };
        assert!(screen_member(&target(28, 1920, 1080), &formats, output));
        assert!(screen_member(&target(49, 1920, 1080), &formats, output));
        // Another size, another format, or the output not known yet.
        assert!(!screen_member(&target(28, 2048, 2048), &formats, output));
        assert!(!screen_member(&target(28, 1080, 1920), &formats, output));
        assert!(!screen_member(&target(10, 1920, 1080), &formats, output));
        assert!(!screen_member(&target(28, 1920, 1080), &formats, None));
        // Slices, levels or depth make it another kind of member.
        let one = target(28, 1920, 1080);
        assert!(!screen_member(&D3D12_RESOURCE_DESC { DepthOrArraySize: 2, ..one }, &formats, output));
        assert!(!screen_member(&D3D12_RESOURCE_DESC { MipLevels: 11, ..one }, &formats, output));
        assert!(!screen_member(&D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D, ..one }, &formats, output));
        // Named empty: none.
        assert!(!screen_member(&one, &formats_named(Some(""), &[28, 49]), output));
    }

    #[test]
    fn memory_of_their_own_is_taken_only_where_its_bytes_fit_the_room() {
        use crate::cardmem::Figures;
        let f = Figures { budget: 8 << 30, system: 8 << 30, used: 5 << 30 };
        let room = f.target() - f.used - f.reserve();
        assert!(fits(Some(f), room));
        assert!(!fits(Some(f), room + 1));
        assert!(!fits(Some(Figures { used: 8 << 30, ..f }), 1));
        assert!(!fits(None, 1));
    }
}

/// The size and alignment of a texture of `desc` made castable to `casts`,
/// where there are any and the host has the call that says.
fn castable_info(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC, casts: &[u32]) -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_MIP_REGION, D3D12_RESOURCE_DESC1, ID3D12Device12};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
    use windows::core::Interface;
    if casts.is_empty() {
        return None;
    }
    let device: ID3D12Device12 = host.device.cast().ok()?;
    let desc1 = D3D12_RESOURCE_DESC1 {
        Dimension: desc.Dimension,
        Alignment: desc.Alignment,
        Width: desc.Width,
        Height: desc.Height,
        DepthOrArraySize: desc.DepthOrArraySize,
        MipLevels: desc.MipLevels,
        Format: desc.Format,
        SampleDesc: desc.SampleDesc,
        Layout: desc.Layout,
        Flags: desc.Flags,
        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
    };
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let (count, list) = (formats.len() as u32, formats.as_ptr());
    // SAFETY: one description, its one list of `count` formats.
    let info = unsafe { device.GetResourceAllocationInfo3(0, 1, &desc1, Some(&count), Some(&list), None) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some((info.SizeInBytes, info.Alignment))
}

/// The diagnostics report's line.
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].load(Relaxed));
    let members = state().as_ref().map_or(0, |s| s.members.len());
    tracing::debug!(
        "memory of the alias pool, shared on the host (on: {}): {members} title objects in it now; layouts made {}, the last \
         of {} members, {} MB with memory of its own each, {} MB in its heaps; host copies placed in a heap since the start: \
         {} textures, {} buffers; made with memory of their own: {} not in the layout (made after it), {} of another \
         description than laid out, {} whose placement the host refused (each expected 0); layouts put off because the \
         pages' table was busy {}, heaps refused {}; members given memory of their own {}, layouts made without that \
         for want of room {}",
        u8::from(crate::cardmem::share_pool()),
        c[LAID_OUT],
        LAST[0].load(Relaxed),
        LAST[1].load(Relaxed) >> 20,
        LAST[2].load(Relaxed) >> 20,
        c[PLACED_TEXTURES],
        c[PLACED_BUFFERS],
        c[LATE],
        c[UNLIKE],
        c[REFUSED],
        c[BUSY],
        c[NO_HEAP],
        c[ISOLATED],
        c[ISOLATION_REFUSED],
    );
}
