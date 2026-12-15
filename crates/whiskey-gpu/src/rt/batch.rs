//! Scratch limits and write hazards in one batch of ray-tracing builds.

use std::collections::BTreeSet;

/// Every description bounds its predecessor, even if its own build is refused later.
/// Keep the original addresses in build order. Only a batch out of address order needs
/// a second list.
pub(super) struct Scratch {
    addresses: Vec<u64>,
    sorted: Option<Vec<u64>>,
}

impl Scratch {
    // For a short batch a scan costs less than allocating and sorting another list.
    const SMALL: usize = 16;

    pub(super) fn new(addresses: Vec<u64>) -> Self {
        let sorted = (addresses.len() > Self::SMALL && !addresses.is_sorted()).then(|| {
            let mut sorted = addresses.clone();
            sorted.sort_unstable();
            sorted
        });
        Self { addresses, sorted }
    }

    /// The start and the distance to the next strictly greater start. Two builds may
    /// share scratch. The buffer's own end still limits both.
    pub(super) fn at(&self, i: usize) -> (u64, u64) {
        let at = self.addresses[i];
        let next = match &self.sorted {
            None if self.addresses.len() <= Self::SMALL => {
                self.addresses.iter().filter(|&&s| s > at).min()
            }
            None if self.addresses.get(i + 1) != Some(&at) => self.addresses.get(i + 1),
            sorted => {
                let starts = sorted.as_ref().unwrap_or(&self.addresses);
                starts.get(starts.partition_point(|&s| s <= at))
            }
        };
        (at, next.map_or(u64::MAX, |&end| end - at))
    }
}

/// Writes since the last barrier. Short batches fit on the stack. Scratch
/// normally advances with each build, so grow a sorted list by appending.
/// Only a large batch written out of order needs a tree.
pub(super) enum Active {
    Short {
        writes: [(u64, u64); Self::SHORT],
        len: usize,
    },
    Ordered(Vec<(u64, u64)>),
    Scattered(BTreeSet<(u64, u64)>),
}

impl Active {
    const SHORT: usize = 8;

    // Above this, inserting at the front moves over 2 KiB of earlier writes.
    const LINEAR: usize = 128;

    pub(super) fn new(builds: usize) -> Self {
        if builds <= Self::SHORT {
            Self::Short {
                writes: [(0, 0); Self::SHORT],
                len: 0,
            }
        } else {
            Self::Ordered(Vec::with_capacity(builds.min(Self::LINEAR)))
        }
    }

    pub(super) fn clear(&mut self) {
        match self {
            Self::Short { len, .. } => *len = 0,
            Self::Ordered(v) => v.clear(),
            Self::Scattered(tree) => tree.clear(),
        }
    }

    fn overlaps(&self, (start, end): (u64, u64)) -> bool {
        // Active writes are disjoint, so their ends are in order too. Only the last
        // start strictly below end can reach past start. Ties sort by end, keeping
        // the same test even for zero-byte scratch at the start of another write.
        let previous = match self {
            Self::Short { writes, len } => {
                return writes[..*len].iter().any(|&(a, b)| start < b && a < end);
            }
            Self::Ordered(v) => {
                if v.last().is_none_or(|&(_, last)| last <= start) {
                    return false;
                }
                v[..v.partition_point(|&(at, _)| at < end)].last()
            }
            Self::Scattered(tree) => tree.range(..(end, 0)).next_back(),
        };
        previous.is_some_and(|&(_, last)| last > start)
    }

    fn insert(&mut self, range: (u64, u64)) {
        match self {
            Self::Short { writes, len } => {
                writes[*len] = range;
                *len += 1;
            }
            Self::Ordered(v) if v.last().is_none_or(|&last| last <= range) => v.push(range),
            Self::Ordered(v) if v.len() < Self::LINEAR => {
                let i = v.partition_point(|&r| r < range);
                v.insert(i, range);
            }
            Self::Ordered(v) => {
                let mut tree = BTreeSet::from_iter(std::mem::take(v));
                tree.insert(range);
                *self = Self::Scattered(tree);
            }
            Self::Scattered(tree) => {
                tree.insert(range);
            }
        }
    }

    #[cfg(test)]
    fn short(&self) -> &[(u64, u64)] {
        let Self::Short { writes, len } = self else {
            panic!("expected a short batch")
        };
        &writes[..*len]
    }
}

/// A barrier orders both kinds of write. This build is the first after it.
pub(super) fn batch_needs_barrier(
    active_scratch: &mut Active,
    active_dest: &mut Active,
    scratch: (u64, u64),
    dest: (u64, u64),
) -> bool {
    let overlaps = active_scratch.overlaps(scratch) || active_dest.overlaps(dest);
    if overlaps {
        active_scratch.clear();
        active_dest.clear();
    }
    active_scratch.insert(scratch);
    active_dest.insert(dest);
    overlaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_ends_at_the_next_distinct_address_in_any_order() {
        for starts in [
            vec![0],
            (0..128).map(|i| i / 3).collect(),
            vec![0, 2, 2, 3, 4, 5, u64::MAX, u64::MAX],
            vec![u64::MAX, 8, 8, 0, 10, 2, 0, 8],
            (0..4096).map(|i| (i * 2657) % 4096).collect(),
        ] {
            let batch = Scratch::new(starts.clone());
            for (i, &at) in starts.iter().enumerate() {
                let next = starts.iter().copied().filter(|&s| s > at).min();
                assert_eq!(batch.at(i), (at, next.map_or(u64::MAX, |s| s - at)));
            }
        }
    }

    #[test]
    fn indexed_writes_give_the_same_barriers_as_comparing_every_pair() {
        let mut scratch = Active::new(4096);
        let mut dest = Active::new(4096);
        let mut writes = Vec::new();
        let meets = |(a, b), (c, d)| a < d && c < b;
        let mut check = |s, d| {
            let expected = writes.iter().any(|&(x, y)| meets(s, x) || meets(d, y));
            assert_eq!(
                batch_needs_barrier(&mut scratch, &mut dest, s, d),
                expected,
                "{s:?} {d:?}"
            );
            if expected {
                writes.clear();
            }
            writes.push((s, d));
        };
        for i in 0..4096u64 {
            let j = (i * 2657) % 4096;
            check((i * 4, i * 4 + 4), (j * 4, j * 4 + 3));
        }
        check((16384, 16385), (1, 2));
        check((0, 0), (u64::MAX, u64::MAX));
        check((0, 4), (u64::MAX - 3, u64::MAX));
        check((0, 0), (0, 0));
        check((2, 2), (0, 0));
        let mut seed = 1u64;
        let mut range = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let start = seed >> 52;
            (start, start + ((seed >> 32) & 15))
        };
        for _ in 0..20000 {
            check(range(), range());
        }
    }

    #[test]
    fn batch_needs_barrier_only_on_scratch_or_dest_overlap() {
        let mut scratch = Active::new(8);
        let mut dest = Active::new(8);

        // Disjoint scratch and destination ranges emit zero barriers.
        assert!(!batch_needs_barrier(
            &mut scratch,
            &mut dest,
            (0x1000, 0x2000),
            (0x10000, 0x11000)
        ));
        assert!(!batch_needs_barrier(
            &mut scratch,
            &mut dest,
            (0x2000, 0x3000),
            (0x11000, 0x12000)
        ));
        assert_eq!(scratch.short().len(), 2);
        assert_eq!(dest.short().len(), 2);

        // Overlapping title-supplied scratch range triggers a barrier and resets active sets.
        assert!(batch_needs_barrier(
            &mut scratch,
            &mut dest,
            (0x1800, 0x2800),
            (0x12000, 0x13000)
        ));
        assert_eq!(scratch.short(), &[(0x1800, 0x2800)]);
        assert_eq!(dest.short(), &[(0x12000, 0x13000)]);

        // Previous ranges before the barrier no longer collide.
        assert!(!batch_needs_barrier(
            &mut scratch,
            &mut dest,
            (0x1000, 0x1800),
            (0x10000, 0x11000)
        ));

        // Overlapping destination range (e.g. build + update on same AS) triggers a barrier.
        assert!(batch_needs_barrier(
            &mut scratch,
            &mut dest,
            (0x4000, 0x5000),
            (0x12800, 0x13800)
        ));
        assert_eq!(scratch.short(), &[(0x4000, 0x5000)]);
        assert_eq!(dest.short(), &[(0x12800, 0x13800)]);
    }
}
