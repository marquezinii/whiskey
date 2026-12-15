//! Upload memory for bytes the CPU sends to buffers in the card's memory.
//! A user cuts a piece of `n` bytes, writes the bytes into it, and queues a
//! copy out of it; the submission that takes the copy marks the piece taken
//! by its number. Pieces are cut from arenas of [`ARENA`] bytes, and an arena
//! is cut from again once nothing waits in it and the highest submission
//! that took a piece of it has finished. A piece of more than
//! [`ARENA_PIECE_MOST`] bytes is an upload buffer of its own, which the
//! caller retires once its copy is on a queue.
//!
//! Each user keeps its own [`Staging`] behind its own lock (the buffer
//! objects' uploads, `crate::shadow`; the fed heap, `crate::heapfeed`): the
//! arenas are written only under it.
//!
//! The lock protects the arenas; the host's call that makes upload memory is
//! made with no lock held, since the submitting thread waits for the users'
//! locks. So [`Staging::cut`] never makes memory: where no arena has room
//! and none is free, or the piece is a buffer of its own, it says what is
//! wanted ([`Want`]). The user lets its lock go, has it made
//! ([`Want::make`]), takes the lock again and cuts the piece from what was
//! made ([`Staging::cut_with`]). An arena made by a thread that another
//! thread's arena overtook meanwhile is a spare.
//!
//! **Arenas go back.** A load sends hundreds of MB in a few seconds and
//! leaves as many arenas as it had copies in flight at once; the frames after
//! it use a few. Once a sweep ([`Staging::trim`]), arenas with nothing
//! waiting in them and no submission in flight that took a piece of them,
//! unused for [`IDLE_MS`], are let go of, but for the [`KEEP_IDLE`] used last
//! and the one pieces are cut from now. An arena's place in the list stays
//! its own while it lives (a piece names it by its index until it is taken);
//! a place let go of is taken by the next arena made.
//! Off unless `WHISKEY_STAGING_TRIM=1`: an arena made again when copies come back after a quiet
//! spell is made on the thread that uploads, a cost in frame time for memory of the PC that only
//! goes back to Windows when a whole upload heap empties; even frames come before that.
//!
//! What the users keep for it: a piece's bytes are read and its copy queued
//! in one section of the user's lock, the cut included, so that a later
//! copy holds later bytes whichever threads make them.

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::host;

/// Bytes of an upload arena.
const ARENA: u64 = 16 << 20;
/// An upload of more than this gets a buffer of its own.
const ARENA_PIECE_MOST: u64 = 4 << 20;
/// How long an arena stays unused before [`Staging::trim`] may let it go, in milliseconds.
const IDLE_MS: u64 = 5_000;
/// How many unused arenas [`Staging::trim`] keeps, the ones used last: the next burst of
/// uploads takes them with no host call.
const KEEP_IDLE: usize = 4;

/// Upload memory cut for one upload: the CPU writes the piece, and the
/// copy of the submission that takes it reads it.
pub(crate) struct Piece {
    pub(crate) buffer: ID3D12Resource,
    /// Where the piece begins in `buffer`.
    pub(crate) offset: u64,
    /// Where the CPU writes it (`buffer`'s mapping at `offset`).
    pub(crate) data: *mut u8,
    /// The arena it was cut from; none for a buffer of its own.
    pub(crate) arena: Option<usize>,
}

/// One arena of upload memory.
struct Arena {
    buffer: ID3D12Resource,
    data: *mut u8,
    /// Bytes cut since it was last (re)started.
    used: u64,
    /// Pieces cut and not yet taken by a submission.
    waiting: u32,
    /// The highest submission that took a piece of it: it is used again
    /// once that one has finished and nothing waits in it.
    sent_in: u64,
    /// When a trim first found it unused ([`Staging::trim`]'s clock); `None` once a piece is
    /// cut from it.
    idle_since: Option<u64>,
}

impl Arena {
    /// Whether it may be cut from again, or let go of: nothing waits in it, and the submissions
    /// that took its pieces have finished by `finished`.
    fn reusable(&self, finished: u64) -> bool {
        reusable(self.waiting, self.sent_in, finished)
    }
}

/// [`Arena::reusable`] of an arena with `waiting` pieces not taken, the last taken by submission
/// `sent_in`, with submissions up to `finished` finished.
fn reusable(waiting: u32, sent_in: u64, finished: u64) -> bool {
    waiting == 0 && sent_in <= finished
}

/// A user's arenas.
pub(crate) struct Staging {
    /// By index (a [`Piece`]'s `arena`); `None`: let go of, the place free for the next.
    arenas: Vec<Option<Arena>>,
    /// The arena pieces are cut from now.
    current: Option<usize>,
    /// The name its arenas are given on the host.
    name: &'static str,
    /// Told of every upload buffer made: whether an arena, and its bytes.
    made: fn(bool, u64),
}

// SAFETY: the arenas' mappings are written only by the holder of the
// `Staging` (each user keeps it behind its own lock); D3D12 objects are
// free-threaded.
unsafe impl Send for Staging {}

impl Staging {
    /// No arenas yet. `name`: what its arenas are called on the host;
    /// `made`: told of each upload buffer made (whether an arena, bytes).
    pub(crate) const fn new(name: &'static str, made: fn(bool, u64)) -> Staging {
        Staging { arenas: Vec::new(), current: None, name, made }
    }

    /// Upload memory for `len` bytes: from an arena, or a buffer of its own
    /// over [`ARENA_PIECE_MOST`]. Makes nothing: where that takes upload
    /// memory not yet made, what is wanted, which the caller makes with its
    /// lock let go and cuts from with [`Staging::cut_with`].
    pub(crate) fn cut(&mut self, len: u64) -> Result<Piece, Want> {
        let (name, made) = (self.name, self.made);
        let want = |own| Want { len, own, name, made };
        if len > ARENA_PIECE_MOST {
            return Err(want(true));
        }
        let piece = len.max(1).next_multiple_of(16);
        if !self.has_room(piece) {
            let finished = crate::host::finished();
            let current = self.current;
            let free = self
                .arenas
                .iter()
                .enumerate()
                .position(|(i, a)| Some(i) != current && a.as_ref().is_some_and(|a| a.reusable(finished)));
            let Some(i) = free else {
                return Err(want(false));
            };
            if let Some(a) = self.arenas[i].as_mut() {
                a.used = 0;
            }
            self.current = Some(i);
        }
        Ok(self.cut_current(piece))
    }

    /// Upload memory for `len` bytes from `made` (a [`Want`]'s, made with
    /// no lock held): a buffer of its own is the piece; an arena is added
    /// to the arenas (in the first place free), becomes the current one if
    /// that has no room for the piece, and the piece is cut from the current
    /// one. `Err(made)`, with nothing changed, where `made` cannot hold the
    /// piece (an arena for a piece over [`ARENA_PIECE_MOST`], a buffer of its
    /// own shorter than `len`): never for the `len` of the [`Want`] it was
    /// made for. The caller drops it with its lock let go.
    pub(crate) fn cut_with(&mut self, len: u64, made: Made) -> Result<Piece, Made> {
        if made.own {
            if made.len < len {
                return Err(made);
            }
            return Ok(Piece { buffer: made.buffer, offset: 0, data: made.data, arena: None });
        }
        if len > ARENA_PIECE_MOST {
            return Err(made);
        }
        let arena = Arena { buffer: made.buffer, data: made.data, used: 0, waiting: 0, sent_in: 0, idle_since: None };
        let i = match self.arenas.iter().position(Option::is_none) {
            Some(i) => {
                self.arenas[i] = Some(arena);
                i
            }
            None => {
                self.arenas.push(Some(arena));
                self.arenas.len() - 1
            }
        };
        let piece = len.max(1).next_multiple_of(16);
        if !self.has_room(piece) {
            self.current = Some(i);
        }
        Ok(self.cut_current(piece))
    }

    /// [`Staging::cut_with`] of `made` where there is some and it holds the
    /// piece, else [`Staging::cut`]. What of `made` is not used stays in it,
    /// for the caller to drop with its lock let go.
    pub(crate) fn cut_from(&mut self, len: u64, made: &mut Option<Made>) -> Result<Piece, Want> {
        match made.take().map(|m| self.cut_with(len, m)) {
            Some(Ok(piece)) => Ok(piece),
            Some(Err(m)) => {
                *made = Some(m);
                self.cut(len)
            }
            None => self.cut(len),
        }
    }

    /// Whether the current arena has room for `piece` bytes.
    fn has_room(&self, piece: u64) -> bool {
        self.current
            .and_then(|i| self.arenas.get(i)?.as_ref())
            .is_some_and(|a| a.used + piece <= ARENA)
    }

    /// A piece of `piece` bytes (on 16) from the current arena, which has
    /// room for it.
    fn cut_current(&mut self, piece: u64) -> Piece {
        let i = self.current.expect("an arena with room is current");
        let a = self.arenas[i].as_mut().expect("the current arena is alive");
        let at = a.used;
        a.used += piece;
        a.waiting += 1;
        a.idle_since = None;
        // SAFETY: inside the arena's mapping (`ARENA` bytes).
        Piece { buffer: a.buffer.clone(), offset: at, data: unsafe { a.data.add(at as usize) }, arena: Some(i) }
    }

    /// A piece cut from arena `arena` (a [`Piece`]'s) is taken by
    /// submission `number`: the arena is used again once that one has
    /// finished. Nothing for a buffer of its own. (An arena with a piece not
    /// taken is never let go of, so the arena is there.)
    pub(crate) fn taken(&mut self, arena: Option<usize>, number: u64) {
        if let Some(a) = arena.and_then(|i| self.arenas.get_mut(i)?.as_mut()) {
            a.waiting = a.waiting.saturating_sub(1);
            a.sent_in = a.sent_in.max(number);
        }
    }

    /// Takes out the arenas unused for [`IDLE_MS`] at `now` (milliseconds, `crate::host::now_ms`)
    /// with no piece waiting and none in a submission past `finished`, but for the
    /// [`KEEP_IDLE`] unused ones used last and the current one (module comment, "Arenas go
    /// back"). An unused arena's clock starts at the first trim that finds it so. The caller
    /// drops what is returned with its lock let go (the host's release of the buffers).
    pub(crate) fn trim(&mut self, finished: u64, now: u64) -> Vec<ID3D12Resource> {
        let mut idle = Vec::new();
        for (i, slot) in self.arenas.iter_mut().enumerate() {
            if Some(i) == self.current {
                continue;
            }
            if let Some(a) = slot.as_mut().filter(|a| a.reusable(finished)) {
                idle.push((i, *a.idle_since.get_or_insert(now)));
            }
        }
        let gone = released(idle, now);
        gone.into_iter().filter_map(|i| self.arenas[i].take()).map(|a| a.buffer).collect()
    }
}

/// Of the unused arenas `idle` (each its index and since when it is unused), the indices of
/// those to let go of at `now`: all but the [`KEEP_IDLE`] used last, and of those only the ones
/// unused for [`IDLE_MS`].
fn released(mut idle: Vec<(usize, u64)>, now: u64) -> Vec<usize> {
    idle.sort_unstable_by_key(|&(i, since)| (std::cmp::Reverse(since), i));
    idle.into_iter()
        .skip(KEEP_IDLE)
        .filter(|&(_, since)| now.saturating_sub(since) >= IDLE_MS)
        .map(|(i, _)| i)
        .collect()
}

/// `WHISKEY_STAGING_TRIM`: whether the sweep lets unused arenas go ([`Staging::trim`]): off
/// but for `1` or `on` (read once).
pub(crate) fn trim_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| trim_of(std::env::var("WHISKEY_STAGING_TRIM").ok().as_deref()))
}

/// What a value of `WHISKEY_STAGING_TRIM` (`None`: not set) says: off unless it is on
/// (`whiskey_core::switch::switch_value`: `1`, `on`, `true` and any word but the off ones).
fn trim_of(value: Option<&str>) -> bool {
    whiskey_core::switch::switch_value(value, false)
}

/// Upload memory a [`Staging::cut`] wants made: an arena, or a buffer of
/// its own of `len` bytes.
pub(crate) struct Want {
    len: u64,
    own: bool,
    name: &'static str,
    made: fn(bool, u64),
}

impl Want {
    /// The bytes of the upload buffer it asks for.
    fn bytes(&self) -> u64 {
        if self.own { self.len } else { ARENA }
    }

    /// [`Want::make`] for an upload that must take its bytes now, before
    /// the caller lets them change (a write lock's close): where a whole
    /// arena cannot be made, a buffer of its own of just this piece's bytes,
    /// with no lock held either. An arena is 16 MiB of upload memory at once,
    /// and where there is none to spare a few hundred bytes still fit; the
    /// bytes would otherwise not go up at all.
    ///
    /// From larp-amd (iceboerg00/larp-amd, pull request 1400, a port of vodka
    /// 0.7.1), GPL-3.0; written anew.
    pub(crate) fn make_for_close(self) -> Option<Made> {
        self.make_for_close_with(Want::make)
    }

    /// [`Want::make_for_close`] with `make` for the host's call.
    fn make_for_close_with<T>(self, mut make: impl FnMut(Self) -> Option<T>) -> Option<T> {
        if self.own {
            return make(self);
        }
        let dedicated = Self { own: true, ..self };
        make(self).or_else(|| make(dedicated))
    }

    /// Makes it on the host, with no lock of the user's held (the host's
    /// call may wait). `None` if the host made no upload buffer.
    pub(crate) fn make(self) -> Option<Made> {
        let host = host()?;
        let bytes = self.bytes();
        let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, bytes)?;
        if !self.own {
            let name = self.name;
            crate::host::name(&buffer, || name.into());
        }
        (self.made)(!self.own, bytes);
        Some(Made { buffer, data, own: self.own, len: bytes })
    }
}

/// Upload memory made for a [`Want`], for [`Staging::cut_with`].
pub(crate) struct Made {
    buffer: ID3D12Resource,
    data: *mut u8,
    own: bool,
    len: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_upload_that_finds_no_arena_asks_again_for_a_buffer_of_its_own_size() {
        const SMALL: u64 = 4099;
        const LARGE: u64 = ARENA_PIECE_MOST + 1;
        // What was asked, in order, as (a buffer of its own, bytes), and which ask the host answers.
        for (len, answers_on, asked) in [
            (SMALL, Some(1), &[(false, ARENA)][..]),
            (SMALL, Some(2), &[(false, ARENA), (true, SMALL)][..]),
            (SMALL, None, &[(false, ARENA), (true, SMALL)][..]),
            (LARGE, Some(1), &[(true, LARGE)][..]),
            (LARGE, None, &[(true, LARGE)][..]),
        ] {
            let mut staging = Staging::new("close test", |_, _| {});
            let Err(want) = staging.cut(len) else {
                panic!("a staging with no arena needs backing");
            };
            let mut attempts = Vec::new();
            let made = want.make_for_close_with(|request| {
                attempts.push((request.own, request.bytes()));
                (Some(attempts.len()) == answers_on).then_some(request.bytes())
            });
            assert_eq!(attempts, asked);
            assert_eq!(made, answers_on.map(|i| asked[i - 1].1));
        }
    }

    #[test]
    fn a_trim_keeps_the_four_unused_arenas_used_last_and_lets_go_only_of_old_ones() {
        let now = 100_000;
        // Six unused: the two unused longest go once they are unused for five seconds.
        let six: Vec<(usize, u64)> = vec![(0, now - 9_000), (1, now - 100), (2, now - 6_000), (3, now), (4, now - 200), (5, now - 300)];
        let mut gone = released(six, now);
        gone.sort_unstable();
        assert_eq!(gone, [0, 2]);
        // Past the four kept, one not unused for long enough yet stays.
        let young = vec![(0, now - 4_999), (1, now), (2, now), (3, now), (4, now)];
        assert!(released(young, now).is_empty());
        assert_eq!(released(vec![(0, now - IDLE_MS), (1, now), (2, now), (3, now), (4, now)], now), [0]);
        // Four or fewer unused: every one stays, however old.
        assert!(released((0..KEEP_IDLE).map(|i| (i, 0)).collect(), now).is_empty());
        assert!(released(Vec::new(), now).is_empty());
    }

    #[test]
    fn an_arena_goes_only_with_nothing_waiting_and_its_last_submission_finished() {
        assert!(!reusable(1, 5, 9), "a piece not taken");
        assert!(!reusable(0, 10, 9), "a submission in flight");
        assert!(reusable(0, 9, 9));
    }

    #[test]
    fn arenas_go_back_only_when_the_switch_asks() {
        assert!(!trim_of(None));
        assert!(trim_of(Some("1")));
        assert!(trim_of(Some(" on")));
        assert!(!trim_of(Some("0")));
        assert!(!trim_of(Some(" 0")));
    }
}
