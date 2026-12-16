//! Microbenchmarks of pieces of the per-draw path (`crate::draw`), run by
//! hand in a release build:
//!
//! ```text
//! cargo test --release -p whiskey-gpu --lib draw::bench -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Each one times a single piece in a loop, with made-up addresses and no
//! title: what the piece costs on this machine, not what a frame of the game
//! gains. The full path of a draw cannot be run here: it needs a host
//! pipeline, which is made from a translated program of the title's. Those
//! marked as needing D3D12 take a real host list and real buffers of the
//! host GPU; the others need nothing.

use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Nanoseconds per call of `f`, the best of `rounds` rounds of `n` calls
/// after a warm-up of a tenth of that: the least disturbed round.
pub(super) fn per_call(n: u64, rounds: u32, mut f: impl FnMut(u64)) -> f64 {
    for i in 0..n / 10 {
        f(i);
    }
    (0..rounds)
        .map(|_| {
            let began = Instant::now();
            for i in 0..n {
                f(i);
            }
            began.elapsed().as_nanos() as f64 / n as f64
        })
        .fold(f64::INFINITY, f64::min)
}

/// The two counters every draw adds to on whichever thread records it
/// (`crate::list`'s count of draws and this module's count of draws run):
/// shared atomics, one thread alone and six at once (the processor of the
/// runs this was written for has six cores). A model with counters of its
/// own, not the layer's.
#[test]
#[ignore = "benchmark: run by hand in release"]
fn bench_the_per_draw_shared_counters() {
    static CALLED: AtomicU64 = AtomicU64::new(0);
    static RAN: AtomicU64 = AtomicU64::new(0);
    let draw = |_| {
        CALLED.fetch_add(1, Ordering::Relaxed);
        RAN.fetch_add(1, Ordering::Relaxed);
    };
    let alone = per_call(10_000_000, 5, draw);
    let threads: Vec<_> = (0..6).map(|_| std::thread::spawn(move || per_call(10_000_000, 5, draw))).collect();
    let six: Vec<f64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let six = six.iter().sum::<f64>() / six.len() as f64;
    println!("bench: the per-draw shared counters: {alone:.1} ns a draw on one thread, {six:.1} ns on each of six");
    // The same two counts as the layer keeps them now (`crate::spread`).
    static CALLED_SPREAD: crate::spread::Spread = crate::spread::Spread::new();
    static RAN_SPREAD: crate::spread::Spread = crate::spread::Spread::new();
    let draw = |_| {
        CALLED_SPREAD.add(1);
        RAN_SPREAD.add(1);
    };
    let alone = per_call(10_000_000, 5, draw);
    let threads: Vec<_> = (0..6).map(|_| std::thread::spawn(move || per_call(10_000_000, 5, draw))).collect();
    let six: Vec<f64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let six = six.iter().sum::<f64>() / six.len() as f64;
    println!("bench: the per-draw counters spread: {alone:.1} ns a draw on one thread, {six:.1} ns on each of six");
}

/// One count shared by every recording thread, taken and given back at a
/// find: what a bind's find of a root view, a vertex or index buffer or a
/// table's constants in the fed heap did with the heap's one copy
/// ([`super::Memo::find`], `crate::heapfeed::copy_holding`). A model with
/// an `Arc` of its own, one thread alone and six at once.
#[test]
#[ignore = "benchmark: run by hand in release"]
fn bench_a_shared_count_taken_at_each_find() {
    static ONE: std::sync::OnceLock<std::sync::Arc<u64>> = std::sync::OnceLock::new();
    let one = ONE.get_or_init(|| std::sync::Arc::new(7));
    let find = |_| {
        black_box(std::sync::Arc::clone(black_box(one)));
    };
    let alone = per_call(10_000_000, 5, find);
    let threads: Vec<_> = (0..6).map(|_| std::thread::spawn(move || per_call(10_000_000, 5, find))).collect();
    let six: Vec<f64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let six = six.iter().sum::<f64>() / six.len() as f64;
    println!("bench: a shared count taken and given back at a find: {alone:.1} ns on one thread, {six:.1} ns on each of six");
    // What a find in the fed heap does now (`super::FoundCopy::Fed`): the
    // copy lent, nothing written.
    let lend = move |_| {
        black_box(&**black_box(one));
    };
    let alone = per_call(10_000_000, 5, lend);
    let threads: Vec<_> = (0..6).map(|_| std::thread::spawn(move || per_call(10_000_000, 5, lend))).collect();
    let six: Vec<f64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    let six = six.iter().sum::<f64>() / six.len() as f64;
    println!("bench: the copy lent at a find: {alone:.1} ns on one thread, {six:.1} ns on each of six");
}

/// A host copy over a test buffer of the host GPU, of `len` bytes of
/// made-up title memory at `start`.
fn test_copy(len: u64, start: u64) -> std::sync::Arc<crate::shadow::Shadow> {
    let (buffer, _) = crate::host::host()
        .expect("a host GPU")
        .shared_buffer(crate::hostmem::Pool::Copies, len)
        .expect("a test buffer");
    std::sync::Arc::new(crate::shadow::Shadow::for_test(buffer, start, len))
}

/// A root view's refresh asked again by later draws of the same host list,
/// with nothing between them that empties the list's refreshes: what the
/// bind path does for a root shader resource view the title binds at the
/// same address draw after draw ([`super::refresh_root_srv`]). One address,
/// then three in turn.
#[test]
#[ignore = "benchmark: run by hand in release; requires D3D12"]
fn bench_a_root_view_refresh_asked_again() {
    let list = crate::host::host().expect("a host GPU").new_list().expect("a host list");
    const START: u64 = 0x7_0000_0000;
    let copy = test_copy(1 << 20, START);
    let at = [START + 0x100, START + 0x4100, START + 0x8100];
    for &a in &at {
        super::refresh_root_srv(&list, &copy, a, 0, copy.left(a));
    }
    let one = per_call(2_000_000, 5, |_| {
        super::refresh_root_srv(&list, black_box(&copy), black_box(at[0]), 0, copy.left(at[0]));
    });
    let three = per_call(2_000_000, 5, |i| {
        let a = at[(i % 3) as usize];
        super::refresh_root_srv(&list, black_box(&copy), black_box(a), 0, copy.left(a));
    });
    println!("bench: a root view's refresh asked again: {one:.1} ns (one address), {three:.1} ns (three in turn)");
    list.close();
    list.release();
}

/// A root view inside a block the list handed out to the title, found
/// draw after draw ([`super::State::upload_view`]; the block's copy is made
/// at the first).
#[test]
#[ignore = "benchmark: run by hand in release; requires D3D12"]
fn bench_a_root_view_in_a_list_block() {
    let list = crate::host::host().expect("a host GPU").new_list().expect("a host list");
    let block = vec![0u8; 1 << 16];
    let start = block.as_ptr() as u64;
    let mut state = Box::<super::State>::default();
    state.upload_block(start, block.len() as u64);
    let at = start + 0x200;
    assert!(state.upload_view(&list, at).is_some());
    let found = per_call(5_000_000, 5, |_| {
        black_box(state.upload_view(&list, black_box(at)));
    });
    println!("bench: a root view in a list's block: {found:.1} ns a find");
    drop(state);
    list.close();
    list.release();
}
