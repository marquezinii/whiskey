//! A count many threads add to at once, spread over lines of memory: each
//! thread adds to a place of its own and the count is the sum of the
//! places. With one atomic that every recording thread added to at each
//! draw, their cores passed its line of memory from one to the next at every
//! draw (`crate::draw`'s benchmarks time both).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// Places of a count: more than the threads that record at once on the
/// processors the layer runs on. Threads past that share places, which
/// stays exact (the adds are atomic) and only shares lines again.
const PLACES: usize = 16;

/// A place on lines of its own (two: neighbouring lines are fetched
/// together).
#[repr(align(128))]
struct Place(AtomicU64);

pub(crate) struct Spread([Place; PLACES]);

impl Spread {
    pub(crate) const fn new() -> Spread {
        Spread([const { Place(AtomicU64::new(0)) }; PLACES])
    }

    /// Adds `n` (relaxed, as `AtomicU64::fetch_add`).
    #[inline]
    pub(crate) fn add(&self, n: u64) {
        self.0[place()].0.fetch_add(n, Relaxed);
    }

    /// The count: every add made before, as a relaxed load of one atomic
    /// gives it.
    pub(crate) fn sum(&self) -> u64 {
        self.0.iter().fold(0, |sum, p| sum.wrapping_add(p.0.load(Relaxed)))
    }

    /// The count, set to 0 (as `AtomicU64::swap(0)`): an add made meanwhile
    /// goes to this count or the next, never to neither.
    pub(crate) fn take(&self) -> u64 {
        self.0.iter().fold(0, |sum, p| sum.wrapping_add(p.0.swap(0, Relaxed)))
    }
}

/// The calling thread's place, given out in turn at its first add.
fn place() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static PLACE: usize = NEXT.fetch_add(1, Relaxed) % PLACES;
    }
    PLACE.with(|p| *p)
}

#[cfg(test)]
mod tests {
    use super::Spread;

    #[test]
    fn a_spread_count_sums_every_threads_adds() {
        static COUNT: Spread = Spread::new();
        let threads: Vec<_> = (0..24)
            .map(|_| {
                std::thread::spawn(|| {
                    for _ in 0..1000 {
                        COUNT.add(1);
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(COUNT.sum(), 24_000);
        assert_eq!(COUNT.take(), 24_000);
        assert_eq!(COUNT.sum(), 0);
        COUNT.add(3);
        assert_eq!(COUNT.take(), 3);
    }
}
