//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! a frame and held: every reader in a frame goes by the same figures, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`whiskey run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`may_place`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   stream budget: that budget stepped down while the world ran had the
//!   title retry refused loads tens of thousands of times a frame and shed
//!   slowly, so nothing here moves it; the player can ask for coarser
//!   streamed textures (the texture detail, [`ask_texture_drop`]), which the
//!   title then streams by its own level choice;
//! - the rest is required and is never refused.
//!
//! **The guard** ([`guarding`], `WHISKEY_VRAM_GUARD`, on unless `0` or
//! `off`). The rules above make free space inside the layer's heaps, and a
//! heap goes back to the system only when it is empty (the streamed
//! textures' allocator keeps one empty heap of each of its three pools while
//! the use is under the system's budget): dropping kept textures need not
//! lower the use (a driven run with a limit of 15 GB dropped 3.4 GB of them
//! in six seconds with the use unchanged, `crate::mips`, "The limit"). One
//! run on a 12 GB card at 4K, its budget falling from 11.7 to 11.3 GB as
//! other programs took the card, stayed past it at 15 to 20 frames a second
//! with the card busy; its log did not say which pool grew, which the
//! five-second line says now. While the use is past
//! [`GUARD_ENTER_PCT`] of the budget, and until it is under
//! [`GUARD_LEAVE_PCT`], the kept textures hold at most [`GUARD_FLOOR`]
//! (`crate::mips` `kept_ceiling`), so more heaps empty and go back, and the
//! card is pressed for room whatever its size ([`pressed`]), so the layer's
//! heaps of buffers left wholly free go back too (`crate::heaps::retire_idle`).
//! Only a cache and empty heaps are given up: nothing a frame shows. What it
//! costs is a texture the title asks for again once it was dropped, read
//! from storage again and later than a kept one. The figures are the frame's,
//! so a budget that falls is followed at the next frame. The idea, its lines
//! and its floor are victory-bogdy's VRAM guard (`guard_on`, `guard_step`;
//! ByBogdy/victory-bogdy, commit 2a2bc3a, GPL-3.0-or-later; there on AMD cards
//! only, after devices removed at 95 to 97% of the budget), written anew.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`whiskey run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!("card memory: budget {} MB (--card-budget); the lower of it and the system's holds", b >> 20);
    }
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget.saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// How long figures are held when no frame begins (a load).
const HELD: Duration = Duration::from_millis(50);

/// The last look at the system: the frame and the time of it, what it
/// gave, and the bytes of the streamed textures' heaps then.
struct Look {
    frame: u64,
    at: Option<Instant>,
    figures: Option<Figures>,
    heaps: u64,
}

static LOOK: Mutex<Look> = Mutex::new(Look { frame: 0, at: None, figures: None, heaps: 0 });

/// The figures of this frame and the streamed textures' heaps' bytes at the
/// look that gave them; the system is asked at the first call of a frame
/// (and after [`HELD`] where none begins). `None`: the system reports none.
fn look() -> (Option<Figures>, u64) {
    let frame = crate::frame::current();
    let mut l = LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.at.is_some_and(|at| l.frame == frame && at.elapsed() < HELD) {
        return (l.figures, l.heaps);
    }
    let asked = ASKED.load(Relaxed);
    l.figures = crate::host::host().and_then(|h| h.video_memory()).map(|[system, used, ..]| Figures {
        budget: if asked == 0 { system } else { system.min(asked) },
        system,
        used,
    });
    l.heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    if let Some(f) = l.figures {
        guard(f);
    }
    TARGET_SEEN.store(l.figures.map_or(0, |f| f.target()), Relaxed);
    PLACED_SINCE.store(0, Relaxed);
    (l.frame, l.at) = (frame, Some(Instant::now()));
    add(LOOKS, 1);
    if l.figures.is_some_and(|f| f.used > f.target()) {
        add(LOOKS_OVER, 1);
    }
    (l.figures, l.heaps)
}

/// [`Figures::target`] at the last look, 0 before one or with no figures:
/// for the F9 panel, which reads it without a look of its own (the first
/// look of a frame asks the system, behind the present too).
static TARGET_SEEN: AtomicU64 = AtomicU64::new(0);

/// [`TARGET_SEEN`], if a look gave one.
pub(crate) fn target_seen() -> Option<u64> {
    Some(TARGET_SEEN.load(Relaxed)).filter(|&t| t > 0)
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    look().0
}

/// The texture detail the player asked for (`whiskey_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/whiskey` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

/// The levels below the title's choice; read at every band the title
/// chooses.
pub fn texture_drop() -> u32 {
    TEXTURE_DROP.load(Relaxed) as u32
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        "not in effect: the title's band choice is not the layer's on this build".to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    let (Some(f), at_look) = look() else { return true };
    let grown = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps.saturating_sub(at_look));
    f.used + grown + bytes <= f.target()
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn may_place(bytes: u64) -> bool {
    let Some(f) = figures() else { return true };
    reserve(&PLACED_SINCE, f.used, bytes, f.budget / 10 * 8)
}

/// Adds `bytes` to `placed` if `used`, `placed` and `bytes` together stay at or under `cap`, in
/// one step: the title's threads make copies at the same time, and a check followed by an add
/// let every one of them see room that only one of them could have.
fn reserve(placed: &AtomicU64, used: u64, bytes: u64, cap: u64) -> bool {
    placed
        .try_update(Relaxed, Relaxed, |since| {
            (used.saturating_add(since).saturating_add(bytes) <= cap).then(|| since.saturating_add(bytes))
        })
        .is_ok()
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `WHISKEY_ALIAS_SHARE=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| {
            let value = std::env::var("WHISKEY_ALIAS_SHARE").ok()?;
            match value.trim().to_ascii_lowercase().as_str() {
                "1" | "on" | "true" => Some(true),
                "0" | "off" | "false" => Some(false),
                _ => None,
            }
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| f.budget < SHARE_UNDER)),
    })
}

/// Whether the card is short of room, the budget being under [`SHARE_UNDER`]: where the changes that
/// trade a little time for card memory (heaps of 4 MiB of their own for chunks, the smallest-memory
/// cut of the streamed textures) are made by default. A card with room gains nothing from them and
/// pays their calls, and even frame times come before using less of the card. Known by the first
/// figures there are, and then for the run; with none yet, not short.
pub(crate) fn short_of_room() -> bool {
    static SHORT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    match SHORT.get() {
        Some(&short) => short,
        None => figures().is_some_and(|f| *SHORT.get_or_init(|| f.budget < SHARE_UNDER)),
    }
}

/// Whether the card is pressed for room now: short of room ([`short_of_room`]) and its use past
/// the target ([`Figures::target`]: less free than a sixteenth of the budget, at least
/// [`MARGIN_LEAST`]), or, whatever its size, while the guard acts ([`guarding`]). Where memory
/// kept for speed alone is given back (`crate::heaps`' empty heaps). With no figures, not pressed.
pub(crate) fn pressed() -> bool {
    // The frame's look first: it steps the guard.
    let f = figures();
    pressed_by(short_of_room(), f) || guarding()
}

/// The use, as a share of the budget, past which the guard acts (module comment, "The guard").
pub(crate) const GUARD_ENTER_PCT: u64 = 90;
/// The use under which it stops: apart from where it starts, so that a use near the line does
/// not turn it on and off at every look.
pub(crate) const GUARD_LEAVE_PCT: u64 = 85;
/// The most bytes of kept textures while it acts.
pub(crate) const GUARD_FLOOR: u64 = 256 << 20;

/// Whether the guard acts now, as the frame's look left it.
static GUARDING: AtomicBool = AtomicBool::new(false);

/// Whether the guard acts (module comment, "The guard"): the use went past
/// [`GUARD_ENTER_PCT`] of the budget at a look and has not been under [`GUARD_LEAVE_PCT`] at one
/// since. Never with `WHISKEY_VRAM_GUARD=0`.
pub(crate) fn guarding() -> bool {
    GUARDING.load(Relaxed)
}

/// `WHISKEY_VRAM_GUARD`: on unless `0`, `off`, `false` or blank (read once).
fn guard_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = crate::perf_flags::switch("WHISKEY_VRAM_GUARD", true);
        if !on {
            tracing::info!(
                "card memory: no guard past {GUARD_ENTER_PCT}% of the budget (WHISKEY_VRAM_GUARD=0): the kept textures \
                 are cut for the target only"
            );
        }
        on
    })
}

/// The guard's state after a look that found `used` bytes in use of a budget of `budget`, from
/// `active`: on past [`GUARD_ENTER_PCT`], off under [`GUARD_LEAVE_PCT`], else as it was; with no
/// budget, as it was.
fn guard_step(active: bool, used: u64, budget: u64) -> bool {
    if budget == 0 {
        return active;
    }
    let (used, budget) = (u128::from(used) * 100, u128::from(budget));
    if active { used >= budget * u128::from(GUARD_LEAVE_PCT) } else { used > budget * u128::from(GUARD_ENTER_PCT) }
}

/// The guard's step at a look of figures `f`, said when it turns (the first [`GUARD_SAID`] times
/// each way; every turn is counted on the account's line).
fn guard(f: Figures) {
    if !guard_on() {
        return;
    }
    let was = GUARDING.load(Relaxed);
    let now = guard_step(was, f.used, f.budget);
    if now == was {
        if now {
            add(GUARD_LOOKS, 1);
        }
        return;
    }
    GUARDING.store(now, Relaxed);
    let mb = |b: u64| b >> 20;
    if now {
        add(GUARD_TURNED_ON, 1);
        add(GUARD_LOOKS, 1);
        if GUARD_ONS.fetch_add(1, Relaxed) < GUARD_SAID {
            tracing::warn!(
                "card memory: {} MB in use of a budget of {} MB, past {GUARD_ENTER_PCT}%: the kept mip textures hold at most \
                 {} MB and the layer's empty heaps go back until the use is under {GUARD_LEAVE_PCT}% (WHISKEY_VRAM_GUARD=0: \
                 not done)",
                mb(f.used),
                mb(f.budget),
                mb(GUARD_FLOOR),
            );
        }
    } else if GUARD_OFFS.fetch_add(1, Relaxed) < GUARD_SAID {
        tracing::info!(
            "card memory: {} MB in use of a budget of {} MB, under {GUARD_LEAVE_PCT}%: the kept mip textures may grow again",
            mb(f.used),
            mb(f.budget),
        );
    }
}

/// How many times the guard's turns are said each way.
const GUARD_SAID: u64 = 16;
static GUARD_ONS: AtomicU64 = AtomicU64::new(0);
static GUARD_OFFS: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
#[test]
fn the_guard_acts_past_ninety_percent_of_the_budget_until_the_use_is_under_eighty_five() {
    assert!(!guard_step(false, 90, 100), "at the line: not past it");
    assert!(guard_step(false, 91, 100));
    assert!(guard_step(true, 97, 100));
    assert!(guard_step(true, 85, 100), "between the lines it stays as it was");
    assert!(!guard_step(false, 88, 100), "between the lines it stays as it was");
    assert!(!guard_step(true, 84, 100));
    // No budget reported: as it was.
    assert!(!guard_step(false, 5, 0));
    assert!(guard_step(true, 5, 0));
    // Past the budget on a card of 12 GB, with no overflow.
    let budget = 11_300u64 << 20;
    assert!(guard_step(false, 12_050 << 20, budget));
    assert!(guard_step(false, u64::MAX, u64::MAX / 100 * 97));
}

/// [`pressed`] of a card short of room or not, with figures `f`.
fn pressed_by(short: bool, f: Option<Figures>) -> bool {
    short && f.is_some_and(|f| f.used > f.target())
}

#[cfg(test)]
#[test]
fn a_card_is_pressed_only_when_short_of_room_and_past_its_target() {
    const MB: u64 = 1 << 20;
    let at = |budget: u64, free: u64| Some(Figures { budget, system: budget, used: budget - free });
    // 8 GB: the target leaves a sixteenth, 512 MB.
    assert!(pressed_by(true, at(8192 * MB, 400 * MB)));
    assert!(!pressed_by(true, at(8192 * MB, 600 * MB)));
    // A card with room, or no figures, is never pressed.
    assert!(!pressed_by(false, at(8192 * MB, 100 * MB)));
    assert!(!pressed_by(true, None));
    // A small budget keeps the least margin.
    assert!(pressed_by(true, at(3072 * MB, 250 * MB)));
    assert!(!pressed_by(true, at(3072 * MB, 300 * MB)));
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): as a Series S, with a host copy each, the layer held
/// 9.4 to 9.7 GB on the card. (The system's budget is under the card's
/// size: a card of 10 GB has about 9.)
const SHARE_UNDER: u64 = 10 << 30;

/// The bytes [`may_place`] allowed since the last look at the system.
static PLACED_SINCE: AtomicU64 = AtomicU64::new(0);

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
/// Kept textures dropped for their ceiling (`crate::mips` `kept_ceiling`), and their bytes;
/// changes answered from a kept texture, and changes whose texture the store did not have
/// (new to it, or dropped: read from storage).
pub(crate) const KEPT_CEILING_DROPPED: usize = 9;
pub(crate) const KEPT_CEILING_DROPPED_BYTES: usize = 10;
pub(crate) const KEPT_FOUND: usize = 11;
pub(crate) const KEPT_NOT_FOUND: usize = 12;
/// The guard's turns on, and the looks it acted at ([`guard`]).
const GUARD_TURNED_ON: usize = 13;
const GUARD_LOOKS: usize = 14;
const COUNTS: usize = 15;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return "; the card's budget: the system reports no figures, so nothing is bounded".to_owned();
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES.iter().map(|&(class, name)| format!("{name} {}", mb(by[class as usize]))).collect::<Vec<_>>().join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::BLOCK),
            mb(all.saturating_sub(pooled))
        )
    });
    format!(
        "; the card's budget: target {} of a budget of {}{}, the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} for their ceiling ({} MB), changes answered from a kept texture {}, not found kept {} (read from \
         storage), the guard past {GUARD_ENTER_PCT}% turned on {} times and acting at {} looks{}, {} textures placed in \
         a heap made past it, {} given a heap of their own; of {} streamed textures placed {} on 4 KiB, {} MB less than at \
         64 KiB",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system { " (--card-budget)" } else { "" },
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[KEPT_CEILING_DROPPED],
        mb(c[KEPT_CEILING_DROPPED_BYTES]),
        c[KEPT_FOUND],
        c[KEPT_NOT_FOUND],
        c[GUARD_TURNED_ON],
        c[GUARD_LOOKS],
        if guarding() { " (acting now)" } else { "" },
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_made_at_the_same_time_do_not_all_see_the_same_room() {
        const MIB: u64 = 1 << 20;
        // Room for exactly 100 copies of 1 MiB under the cap, asked for by eight threads at once.
        let placed = AtomicU64::new(0);
        let allowed = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        if reserve(&placed, 900 * MIB, MIB, 1000 * MIB) {
                            allowed.fetch_add(1, Relaxed);
                        }
                    }
                });
            }
        });
        assert_eq!(allowed.load(Relaxed), 100);
        assert_eq!(placed.load(Relaxed), 100 * MIB);
    }

    #[test]
    fn a_copy_past_the_cap_is_refused_and_counts_for_nothing() {
        let placed = AtomicU64::new(10);
        assert!(!reserve(&placed, 95, 10, 100));
        assert_eq!(placed.load(Relaxed), 10);
        assert!(reserve(&placed, 80, 10, 100));
        assert_eq!(placed.load(Relaxed), 20);
        assert!(!reserve(&placed, u64::MAX, 1, u64::MAX - 1));
    }
}
