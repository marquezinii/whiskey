//! The game's wet weathers rain, and a watch on who holds the weather
//! (`WHISKEY_WEATHER_FIX`: `0` leaves the title alone, `1` asks for it, and
//! with neither [`ON_BY_DEFAULT`] decides).
//!
//! In this build of the game (1.0.2.1, before its update 1.003, whose notes
//! say it fixed weather that stayed stuck or changed too fast) the weather
//! types of the season cycles whose kind is wet (rain, showers, drizzle,
//! storms) mostly show a precipitation preset in which it does not rain: a
//! player counted 53 of 55 at 0. Rain clouds come and nothing falls. On the
//! console today it rains.
//!
//! At the entry of the game's weather update, while the weather is the
//! game's own schedule's and nothing else's, each of the two types the
//! schedule is blending whose kind is wet and whose preset does not rain is
//! pointed at the preset of the game's own base type of that kind, if that
//! one rains, and the falling rain's intensity is the blend's rain while one
//! is. It is the whole preset that is taken, its sky, light and fog with its
//! rain: the game has no rain of their own for those types. When the type
//! leaves the blend, or anything else holds the weather, the type gets its
//! own preset back and the intensity the value that leaves it to the game.
//!
//! What it never does:
//!
//! - Choose the weather. Which type comes, when and for how long, and the
//!   season, are the game's schedule as it is; nothing is forced or drawn.
//! - Touch what a script or a mission holds. While a mission is on, a
//!   cutscene's or a mission's atmosphere presets are in use, a type is
//!   forced, overridden, frozen or locked, a timed transition, its release
//!   or the hold after it runs, or a scripted transition ([`Held::by`]),
//!   every type changed is given back at that update's entry and nothing
//!   else is done. The base types, which scripts and the game's set-now pick
//!   by name, are never changed.
//! - Change a hurricane or a tropical storm: those kinds are left as the
//!   game has them, and while one is in the blend nothing is done. Thunder
//!   and thunder with lightning are not taken for wet: the game's own base
//!   thunder does not rain.
//!
//! Left out on purpose, of what other projects change for the same
//! complaint: letting go of a type a script forced once it has been on a
//! while (a guess at what a script still means to hold; with one such fix
//! on, a scripted hurricane did not come, VODKA #1805), the season of the story's chapter
//! (it needs the story's flags, known only from a source without a
//! licence), and a script's transition made not to persist (it changes how
//! every script's request plays out). The watch writes to the log who holds
//! the weather, from when to when in the game's time, and the season in use,
//! so a run can show whether the schedule is stuck there.
//!
//! The game keeps the names of weathers and kinds only as their hashes;
//! those here are made from the words ([`joaat`]), and the base types are
//! found in the game's own table by their names at every look, none taken
//! for found unless it is there once. Reads of the game's records go
//! through the kernel (`ReadProcessMemory` of this process), which fails on
//! a page that is gone instead of faulting; a write is a compare-exchange on
//! a slot the kernel says is writable.
//!
//! The idea is KetcappDev's Larp Universal Rain Fix (MIT), as Enlil's rain
//! fix and VODKA's `rain.rs` (GPL-3.0-or-later, kGierek's pull request 2326)
//! carry it: the game's own rainy presets for the wet types, and the falling
//! rain's intensity set while they rain. Written anew, with the yield turned
//! the other way (theirs keeps going under a forced or frozen weather). The
//! account of what holds the weather is sov87's weather fix's and
//! a sibling layer's. The hook: `apps/whiskey` `hooks.rs` `weather`; the table:
//! `whiskey_game::hooks::Weather`.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use whiskey_game::hooks::Weather;

/// Whether the fix is on where `WHISKEY_WEATHER_FIX` says neither `0` nor
/// `1`. Off until a run in the game shows it: it takes the whole preset of
/// a rainy type (sky, light and fog with the rain), which may not be what
/// the console's update shows, and the places it reads to know that a script
/// holds the weather come from other projects' tables, not yet seen at work
/// here. Once a run shows the rain falling, a scripted hurricane coming, and
/// nothing else of the world changed, this is the one line that makes it the
/// layer's own, with no option to show.
pub const ON_BY_DEFAULT: bool = false;

/// How often the blend is looked at while its two types stay the same (its
/// weight moves slowly); a new type in it is looked at at once.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The most types a table is taken to have.
const MOST_TYPES: u32 = 512;
/// More rain than this is not a preset's.
const MOST_RAIN: f32 = 16.0;
/// The falling rain's intensity that leaves it to the weather at the
/// camera: the only value it is taken from.
const RAIN_FX_UNUSED: u32 = (-1.0f32).to_bits();

/// The game's hash of a name: Jenkins' one-at-a-time over its letters in
/// lower case.
pub const fn joaat(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        h = h.wrapping_add(bytes[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The wet kinds, each with the base type whose preset it takes. The heavy
/// ones take their light kind's, not a storm's: no lightning is added.
const WET: [(&str, &str); 7] = [
    ("rain", "rain"),
    ("heavyrain", "rain"),
    ("drizzle", "drizzle"),
    ("shower", "shower"),
    ("showers", "shower"),
    ("heavyshower", "shower"),
    ("thunderstorm", "thunderstorm"),
];
/// The base types the wet kinds take presets from.
const BASES: [&str; 4] = ["rain", "drizzle", "shower", "thunderstorm"];
/// Kinds that are the game's rare events: never changed, and nothing done
/// while one is in the blend.
const RARE: [&str; 2] = ["hurricane", "tropicalstorm"];

/// Whether `WHISKEY_WEATHER_FIX` (its value, `None` unset) asks for the
/// fix: `0`, `off`, `false` or `no` no, `1`, `on` or another word yes,
/// unset or blank [`ON_BY_DEFAULT`] (`whiskey_core::switch`).
pub fn wanted(value: Option<&str>) -> bool {
    whiskey_core::switch::switch_value(value, ON_BY_DEFAULT)
}

/// What the game's scripts and missions hold the weather by, as one look
/// found it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Held {
    on_mission: bool,
    /// A cutscene's or a mission's atmosphere presets in use, or their
    /// manager not readable.
    atmosphere: bool,
    forced: i32,
    overridden: i32,
    frozen: bool,
    locked: bool,
    over: i32,
    release_pending: bool,
    hold: i32,
    transition: [i32; 2],
}

impl Held {
    /// Nothing holds the weather.
    #[cfg(test)]
    const NOTHING: Self = Self {
        on_mission: false,
        atmosphere: false,
        forced: -1,
        overridden: -1,
        frozen: false,
        locked: false,
        over: -1,
        release_pending: false,
        hold: 0,
        transition: [-1, -1],
    };

    /// What holds the weather (the first found), `None` when it is the
    /// game's own schedule's. Anything but each field's "none" counts.
    fn by(&self) -> Option<&'static str> {
        if self.on_mission {
            Some("a mission")
        } else if self.atmosphere {
            Some("a cutscene's or a mission's atmosphere")
        } else if self.forced != -1 {
            Some("a type a script forced")
        } else if self.overridden != -1 {
            Some("an override")
        } else if self.frozen {
            Some("the weather frozen")
        } else if self.locked {
            Some("the weather locked")
        } else if self.over != -1 {
            Some("a timed transition")
        } else if self.release_pending {
            Some("a timed transition's release")
        } else if self.hold != 0 {
            Some("the hold after a release")
        } else if self.transition != [-1, -1] {
            Some("a scripted transition")
        } else {
            None
        }
    }
}

/// The schedule's blend: the type it comes from, the one it goes to (-1
/// none) and how far it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Blend {
    from: i32,
    to: i32,
    weight: f32,
}

/// A weather type's record, as copied: its name's hash, its preset and
/// where its kind's hash is (0 for a base type).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    hash: u32,
    preset: usize,
    kind_at: usize,
}

/// A type pointed at another preset: which, of what kind, the preset it
/// had and the one it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Patch {
    index: usize,
    kind: u32,
    original: usize,
    replacement: usize,
}

/// What a look decides: the patches the blend's two types are to have and
/// the falling rain's intensity (`None`: left to the game).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    patches: [Option<Patch>; 2],
    fx: Option<f32>,
}

/// A base type found once in the table: its index, its preset and its rain.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Base {
    index: usize,
    preset: usize,
    rain: f32,
}

/// The base types of [`BASES`] that are in `records` exactly once and rain.
fn bases(records: &[Record], rain: &dyn Fn(usize) -> Option<f32>) -> [Option<Base>; BASES.len()] {
    BASES.map(|word| {
        let hash = joaat(word);
        let mut found = records
            .iter()
            .enumerate()
            .filter(|(_, r)| r.hash == hash && r.kind_at == 0);
        let (index, record) = found.next()?;
        if found.next().is_some() || record.preset == 0 {
            return None;
        }
        let rain = rain(record.preset).filter(|r| r.is_finite() && *r > 0.0 && *r <= MOST_RAIN)?;
        Some(Base {
            index,
            preset: record.preset,
            rain,
        })
    })
}

/// What a table holds for the fix, said once for each table (a run that
/// never rains can tell from it whether the fix sees the game's table):
/// how many types, each base type found once with its rain, and how many
/// types of the cycles are of a wet kind, how many of them with a preset
/// that does not rain.
fn survey(
    records: &[Record],
    kind: &dyn Fn(usize) -> Option<u32>,
    rain: &dyn Fn(usize) -> Option<f32>,
) -> String {
    let found = bases(records, rain);
    let bases: Vec<String> = BASES
        .iter()
        .zip(found)
        .map(|(word, base)| match base {
            Some(b) => format!("{word} #{} ({:.2})", b.index, b.rain),
            None => format!("{word} not found once with rain"),
        })
        .collect();
    let wet: Vec<&Record> = records
        .iter()
        .filter(|r| r.kind_at != 0)
        .filter(|r| kind(r.kind_at).is_some_and(|k| WET.iter().any(|(w, _)| joaat(w) == k)))
        .collect();
    let dry = wet
        .iter()
        .filter(|r| r.preset != 0 && rain(r.preset).is_some_and(|a| a <= 0.0))
        .count();
    format!(
        "a table of {} weathers; base types {}; {} of the cycles' types of a wet kind, {dry} of them with a preset that does not rain",
        records.len(),
        bases.join(", "),
        wet.len()
    )
}

/// One look at the blend: what its types are to have. `kind` reads a
/// kind's hash, `rain` a preset's rain (`None` where it cannot be read);
/// `ours` are the patches in place. `Err` says why nothing is to be done
/// (everything given back).
fn plan(
    records: &[Record],
    blend: Blend,
    ours: &[Option<Patch>; 2],
    kind: &dyn Fn(usize) -> Option<u32>,
    rain: &dyn Fn(usize) -> Option<f32>,
) -> Result<Plan, &'static str> {
    let index = |i: i32| usize::try_from(i).ok().filter(|&i| i < records.len());
    let from = index(blend.from).ok_or("the blend's type is not in the table")?;
    let to = match blend.to {
        -1 => None,
        t => Some(index(t).ok_or("the blend's next type is not in the table")?)
            .filter(|&t| t != from),
    };
    let sides = [Some(from), to];
    let mut kinds = [0; 2];
    for (side, at) in sides.iter().enumerate() {
        let Some(at) = *at else { continue };
        let r = records[at];
        kinds[side] = if r.kind_at == 0 {
            r.hash
        } else {
            kind(r.kind_at).ok_or("a weather's kind is not readable")?
        };
        if RARE.iter().any(|w| joaat(w) == kinds[side]) {
            return Err("a hurricane or a tropical storm in the blend");
        }
    }
    let found = bases(records, rain);
    let mut patches = [None; 2];
    let mut rains = [0.0f32; 2];
    for (side, at) in sides.iter().enumerate() {
        let Some(at) = *at else { continue };
        let r = records[at];
        let k = kinds[side];
        let ours = ours
            .iter()
            .flatten()
            .find(|p| p.index == at && p.kind == k && p.replacement == r.preset);
        let original = ours.map_or(r.preset, |p| p.original);
        let own = if original == 0 {
            Some(0.0)
        } else {
            rain(original)
        };
        let own = own
            .filter(|r| r.is_finite())
            .ok_or("a weather's preset is not readable")?;
        rains[side] = own.max(0.0);
        // A base type, a kind not wet, a preset that rains or none: the game's.
        if r.kind_at == 0 || original == 0 || own > 0.0 {
            continue;
        }
        let Some(&(_, word)) = WET.iter().find(|(w, _)| joaat(w) == k) else {
            continue;
        };
        let Some(base) = BASES.iter().position(|b| *b == word).and_then(|b| found[b]) else {
            continue;
        };
        if base.preset == original || base.index == at {
            continue;
        }
        patches[side] = Some(Patch {
            index: at,
            kind: k,
            original,
            replacement: base.preset,
        });
        rains[side] = base.rain;
    }
    let fx = patches.iter().any(Option::is_some).then(|| {
        let weight = if blend.weight.is_finite() {
            blend.weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let amount = if to.is_some() {
            rains[0] * (1.0 - weight) + rains[1] * weight
        } else {
            rains[0]
        };
        amount.min(1.0)
    });
    Ok(Plan {
        patches,
        fx: fx.filter(|&a| a > 0.0),
    })
}

/// Copies `out.len()` bytes at `addr` of this process through the kernel:
/// false, without a fault, where they are not all readable.
fn copy(addr: usize, out: &mut [u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if addr < 0x1_0000 || out.is_empty() || addr.checked_add(out.len()).is_none() {
        return false;
    }
    let mut done = 0;
    // SAFETY: the destination is `out`; the kernel checks the source.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            addr as _,
            out.as_mut_ptr().cast(),
            out.len(),
            &mut done,
        )
    };
    ok != 0 && done == out.len()
}

fn read_u32(addr: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    copy(addr, &mut b).then(|| u32::from_le_bytes(b))
}

fn read_f32(addr: usize) -> Option<f32> {
    read_u32(addr).map(f32::from_bits)
}

/// Whether the `len` bytes at `addr` are committed memory this process may
/// write, as the kernel has them now.
fn writable(addr: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, VirtualQuery,
    };
    const WRITE: u32 = 0x04 | 0x08 | 0x40 | 0x80;
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    if addr < 0x1_0000 {
        return false;
    }
    // SAFETY: plain data, filled by the kernel.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the kernel only looks the address up.
    if unsafe { VirtualQuery(addr as _, &mut info, size_of_val(&info)) } == 0 {
        return false;
    }
    let region = info.BaseAddress as usize;
    info.State == MEM_COMMIT
        && info.Protect & PAGE_GUARD == 0
        && info.Protect & WRITE != 0
        && region <= addr
        && region
            .checked_add(info.RegionSize)
            .is_some_and(|limit| end <= limit)
}

/// Where this run's globals are (addresses) and the records' layout.
#[derive(Debug, Clone, Copy)]
struct Site {
    types: usize,
    type_count: usize,
    stride: usize,
    preset_at: usize,
    kind_at: usize,
    rain_at: usize,
    blend: usize,
    forced: usize,
    overridden: usize,
    frozen: usize,
    locked: usize,
    over: usize,
    release_pending: usize,
    hold: usize,
    transition: usize,
    on_mission: usize,
    atmosphere: usize,
    rain_fx: usize,
    clock: usize,
    season: usize,
}

impl Site {
    fn new(w: &Weather, base: usize) -> Self {
        Self {
            types: base + w.types,
            type_count: base + w.type_count,
            stride: w.type_stride,
            preset_at: w.type_preset_at,
            kind_at: w.type_kind_at,
            rain_at: w.preset_rain_at,
            blend: base + w.blend,
            forced: base + w.forced,
            overridden: base + w.overridden,
            frozen: base + w.frozen,
            locked: base + w.locked,
            over: base + w.over,
            release_pending: base + w.release_pending,
            hold: base + w.hold,
            transition: base + w.transition,
            on_mission: base + w.on_mission,
            atmosphere: base + w.atmosphere,
            rain_fx: base + w.rain_fx,
            clock: base + w.clock,
            season: base + w.season,
        }
    }

    /// A global.
    ///
    /// # Safety
    /// `at` is one of this site's globals, aligned for `T` (checked at the
    /// hook's placement).
    unsafe fn get<T: Copy>(at: usize) -> T {
        // SAFETY: the caller's promise; the game may be writing it, and any
        // value it had is taken.
        unsafe { (at as *const T).read_volatile() }
    }

    /// # Safety
    /// The site's globals are mapped (the hook placed, or a test's).
    unsafe fn held(&self) -> Held {
        // SAFETY (each read): the caller's promise.
        let mut held = unsafe {
            Held {
                on_mission: Self::get::<u8>(self.on_mission) != 0,
                atmosphere: false,
                forced: Self::get(self.forced),
                overridden: Self::get(self.overridden),
                frozen: Self::get::<u8>(self.frozen) != 0,
                locked: Self::get::<u8>(self.locked) != 0,
                over: Self::get(self.over),
                release_pending: Self::get::<u8>(self.release_pending) != 0,
                hold: Self::get(self.hold),
                transition: [Self::get(self.transition), Self::get(self.transition + 4)],
            }
        };
        // The manager's count is read through the kernel: only when nothing else holds it.
        if held.by().is_none() {
            // SAFETY: as above.
            let manager = unsafe { Self::get::<usize>(self.atmosphere) };
            held.atmosphere = manager != 0 && manager.checked_add(4).and_then(read_u32) != Some(0);
        }
        held
    }

    /// # Safety
    /// As [`Self::held`].
    unsafe fn blend(&self) -> Blend {
        // SAFETY: the caller's promise.
        unsafe {
            Blend {
                from: Self::get(self.blend),
                to: Self::get(self.blend + 4),
                weight: f32::from_bits(Self::get(self.blend + 8)),
            }
        }
    }

    /// The in-game date and time, `None` while the clock is not one (no
    /// game loaded yet).
    ///
    /// # Safety
    /// As [`Self::held`].
    unsafe fn date(&self) -> Option<String> {
        // SAFETY: the caller's promise.
        let [_, day, month, year, hour, minute, _, _] =
            unsafe { Self::get::<[i32; 8]>(self.clock) };
        ((1..=31).contains(&day)
            && (0..12).contains(&month)
            && (1900..2600).contains(&year)
            && (0..24).contains(&hour)
            && (0..60).contains(&minute))
        .then(|| format!("{year}-{:02}-{day:02} {hour:02}:{minute:02}", month + 1))
    }

    /// # Safety
    /// As [`Self::held`].
    unsafe fn rain_fx(&self) -> &AtomicU32 {
        // SAFETY: the caller's promise; an aligned `f32` of the image.
        unsafe { AtomicU32::from_ptr(self.rain_fx as *mut u32) }
    }
}

/// What has been done since the start, for the log.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    /// Types given a base type's preset.
    patched: u64,
    /// Types given their own preset back.
    given_back: u64,
    /// Times everything was given back because something held the weather.
    stood_aside: u64,
    /// Times the falling rain's intensity was taken.
    fx_taken: u64,
}

/// What the hook keeps between the update's entries.
struct State {
    /// The table the patches are in.
    table: usize,
    patches: [Option<Patch>; 2],
    /// The falling rain's intensity: what it was, and what was written.
    fx: Option<(u32, u32)>,
    last_look: Option<Instant>,
    last_pair: (i32, i32),
    records: Vec<Record>,
    copied: Vec<u8>,
    /// Who held the weather at the last look (`None` the schedule), and
    /// since when in the game's time; `None` before the first look.
    held: Option<Option<&'static str>>,
    held_since: String,
    season: Option<[u32; 2]>,
    counts: Counts,
}

impl State {
    const fn new() -> Self {
        Self {
            table: 0,
            patches: [None; 2],
            fx: None,
            last_look: None,
            last_pair: (-1, -1),
            records: Vec::new(),
            copied: Vec::new(),
            held: None,
            held_since: String::new(),
            season: None,
            counts: Counts {
                patched: 0,
                given_back: 0,
                stood_aside: 0,
                fx_taken: 0,
            },
        }
    }

    /// Whether anything of the game's is changed now.
    fn holding(&self) -> bool {
        self.fx.is_some() || self.patches.iter().any(Option::is_some)
    }

    /// One entry of the weather update.
    ///
    /// # Safety
    /// On the thread that runs the update, at its entry; the site's globals
    /// are mapped.
    unsafe fn tick(&mut self, site: &Site, now: Instant) {
        // SAFETY (the site's reads): the caller's promise.
        let held = unsafe { site.held() };
        unsafe { self.watch(site, &held) };
        if let Some(why) = held.by() {
            if self.holding() {
                self.counts.stood_aside += 1;
                unsafe { self.give_all_back(site, why) };
            }
            return;
        }
        let blend = unsafe { site.blend() };
        let pair = (blend.from, blend.to);
        if pair == self.last_pair
            && self
                .last_look
                .is_some_and(|t| now.saturating_duration_since(t) < LOOK_EVERY)
        {
            return;
        }
        self.last_look = Some(now);
        self.last_pair = pair;
        if let Err(why) = unsafe { self.look(site, blend) } {
            if self.holding() {
                unsafe { self.give_all_back(site, why) };
            }
        }
    }

    /// Says who holds the weather when that changes, and the season.
    ///
    /// # Safety
    /// As [`Self::tick`].
    unsafe fn watch(&mut self, site: &Site, held: &Held) {
        let by = held.by();
        // SAFETY (the site's reads): the caller's promise.
        if self.held.is_none_or(|was| was.is_some() != by.is_some()) {
            let date = unsafe { site.date() }.unwrap_or_else(|| "?".to_owned());
            match (by, self.held.flatten()) {
                (Some(why), _) => tracing::info!("weather: held by {why} (game time {date})"),
                (None, Some(_)) => tracing::info!(
                    "weather: the game's own schedule again (game time {date}; held since {})",
                    self.held_since
                ),
                (None, None) => {
                    tracing::info!("weather: the game's own schedule (game time {date})")
                }
            }
            self.held_since = date;
        } else if by != self.held.flatten() {
            tracing::info!("weather: now held by {}", by.unwrap_or("nothing"));
        }
        self.held = Some(by);
        // Said once the game's clock is one (a game loaded), then at each change: a season that
        // never moves from the first set's is what a run would show if it stays stuck.
        let season = unsafe {
            [
                Site::get::<u32>(site.season),
                Site::get::<u32>(site.season + 4),
            ]
        };
        if self.season != Some(season) {
            if let Some(date) = unsafe { site.date() } {
                tracing::info!(
                    "weather: season set {}, cycle {} in use (game time {date})",
                    season[0],
                    season[1]
                );
                self.season = Some(season);
            }
        }
    }

    /// Reads the table, decides and does it.
    ///
    /// # Safety
    /// As [`Self::tick`].
    unsafe fn look(&mut self, site: &Site, blend: Blend) -> Result<(), &'static str> {
        // SAFETY (the site's reads): the caller's promise.
        let table = unsafe { Site::get::<usize>(site.types) };
        let count = unsafe { Site::get::<u32>(site.type_count) };
        if table == 0 || count == 0 || count > MOST_TYPES {
            return Err("no table of weathers");
        }
        let new_table = table != self.table;
        if new_table {
            // A new table (a load): the old one's patches went with it.
            self.patches = [None; 2];
            self.table = table;
        }
        if !self.read_records(site, table, count) {
            return Err("the table of weathers is not readable");
        }
        let rain_at = site.rain_at;
        let rain = |preset: usize| read_f32(preset.checked_add(rain_at)?);
        if new_table {
            tracing::info!("weather fix: {}", survey(&self.records, &read_u32, &rain));
        }
        let plan = plan(&self.records, blend, &self.patches, &read_u32, &rain)?;
        // SAFETY: as above.
        unsafe { self.apply(site, plan) }
    }

    /// Copies the `count` records of the table at `table` into
    /// [`Self::records`]: false where they cannot all be read.
    fn read_records(&mut self, site: &Site, table: usize, count: u32) -> bool {
        self.copied.resize(count as usize * site.stride, 0);
        if !copy(table, &mut self.copied) {
            return false;
        }
        let at =
            |r: &[u8], o: usize| usize::from_le_bytes(r[o..o + 8].try_into().unwrap_or_default());
        self.records.clear();
        self.records
            .extend(self.copied.chunks_exact(site.stride).map(|r| Record {
                hash: u32::from_le_bytes([r[0], r[1], r[2], r[3]]),
                preset: at(r, site.preset_at),
                kind_at: at(r, site.kind_at),
            }));
        true
    }

    /// The slot of a record's preset in the table.
    fn slot(&self, site: &Site, index: usize) -> usize {
        self.table + index * site.stride + site.preset_at
    }

    /// Gives `p` back: only where the slot still holds what was put there
    /// and the record is still of its kind.
    fn give_back(&mut self, site: &Site, p: Patch) {
        let Some(r) = self.records.get(p.index) else {
            return;
        };
        let kind = if r.kind_at == 0 {
            None
        } else {
            read_u32(r.kind_at)
        };
        let slot = self.slot(site, p.index);
        if r.preset == p.replacement
            && kind == Some(p.kind)
            && slot.is_multiple_of(8)
            && writable(slot, 8)
        {
            // SAFETY: an aligned pointer slot of the game's table, writable
            // now, on the thread of the game's weather update.
            let cell = unsafe { AtomicUsize::from_ptr(slot as *mut usize) };
            if cell
                .compare_exchange(p.replacement, p.original, Relaxed, Relaxed)
                .is_ok()
            {
                self.counts.given_back += 1;
            }
        }
    }

    /// Puts `p` in place: only over the preset the look found.
    fn take(&mut self, site: &Site, p: Patch) -> bool {
        let slot = self.slot(site, p.index);
        if !slot.is_multiple_of(8) || !writable(slot, 8) {
            return false;
        }
        // SAFETY: as in `give_back`.
        let cell = unsafe { AtomicUsize::from_ptr(slot as *mut usize) };
        cell.compare_exchange(p.original, p.replacement, Relaxed, Relaxed)
            .is_ok()
    }

    /// Makes the table and the intensity what `plan` says.
    ///
    /// # Safety
    /// As [`Self::tick`].
    unsafe fn apply(&mut self, site: &Site, plan: Plan) -> Result<(), &'static str> {
        for p in self.patches.into_iter().flatten() {
            if !plan.patches.contains(&Some(p)) {
                self.give_back(site, p);
            }
        }
        // What stays in place, then what is new: a failed write leaves every patch still in
        // the table known, to be given back.
        let mut placed = [None; 2];
        for (side, p) in plan.patches.iter().enumerate() {
            if let Some(p) = p
                && self.patches.contains(&Some(*p))
                && self
                    .records
                    .get(p.index)
                    .is_some_and(|r| r.preset == p.replacement)
            {
                placed[side] = Some(*p);
            }
        }
        for (side, p) in plan.patches.into_iter().enumerate() {
            let Some(p) = p else { continue };
            if placed[side].is_some() {
                continue;
            }
            if !self.take(site, p) {
                // The game wrote the slot meanwhile: its value stays.
                self.patches = placed;
                return Err("the game changed a weather while it was looked at");
            }
            placed[side] = Some(p);
            self.counts.patched += 1;
            let (kind, base) = WET
                .iter()
                .find(|(w, _)| joaat(w) == p.kind)
                .copied()
                .unwrap_or(("?", "?"));
            tracing::info!(
                "weather fix: weather #{} ({kind}) rains with the game's own preset of {base} ({} so far)",
                p.index,
                self.counts.patched
            );
        }
        self.patches = placed;
        // SAFETY: the caller's promise.
        let fx = unsafe { site.rain_fx() };
        self.set_fx(fx, plan.fx);
        Ok(())
    }

    /// Sets the falling rain's intensity to `want`, or gives it back.
    fn set_fx(&mut self, fx: &AtomicU32, want: Option<f32>) {
        let Some(want) = want else {
            self.release_fx(fx);
            return;
        };
        let mine = want.to_bits();
        let now = fx.load(Relaxed);
        match self.fx {
            Some((original, held)) if held == now => {
                if mine != now && fx.compare_exchange(now, mine, Relaxed, Relaxed).is_ok() {
                    self.fx = Some((original, mine));
                }
            }
            // The game set its own since: it keeps it.
            Some(_) => self.fx = None,
            None => {
                if now == RAIN_FX_UNUSED && fx.compare_exchange(now, mine, Relaxed, Relaxed).is_ok()
                {
                    self.fx = Some((now, mine));
                    self.counts.fx_taken += 1;
                    tracing::debug!("weather fix: the falling rain at {want:.2}");
                }
            }
        }
    }

    fn release_fx(&mut self, fx: &AtomicU32) {
        if let Some((original, mine)) = self.fx.take() {
            let _ = fx.compare_exchange(mine, original, Relaxed, Relaxed);
        }
    }

    /// Gives every patch and the intensity back, saying why.
    ///
    /// # Safety
    /// As [`Self::tick`].
    unsafe fn give_all_back(&mut self, site: &Site, why: &'static str) {
        // SAFETY (the site's reads): the caller's promise.
        let table = unsafe { Site::get::<usize>(site.types) };
        let count = unsafe { Site::get::<u32>(site.type_count) };
        if self.patches.iter().any(Option::is_some) {
            // The records as they are now, to give back only what is still ours; a table
            // that moved took the patches with it.
            if table == self.table
                && count > 0
                && count <= MOST_TYPES
                && self.read_records(site, table, count)
            {
                for p in self.patches.into_iter().flatten() {
                    self.give_back(site, p);
                }
            }
            self.patches = [None; 2];
        }
        // SAFETY: the caller's promise.
        let fx = unsafe { site.rain_fx() };
        self.release_fx(fx);
        // Looked at again at once when the weather is the schedule's again.
        self.last_look = None;
        let c = self.counts;
        tracing::info!(
            "weather fix: the game's own presets back ({why}); so far {} given another, {} given back, {} times for a \
             script or a mission, the falling rain set {} times",
            c.patched,
            c.given_back,
            c.stood_aside,
            c.fx_taken
        );
    }
}

static SITE: OnceLock<Site> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State::new());

/// Compares the image of `size` bytes at `base` with the table `w`: the
/// update's entry, the uses of the globals and the other code, and that
/// every global lies in the image, aligned. The first difference, said.
///
/// # Safety
/// `size` bytes of the title's image are mapped at `base`.
pub unsafe fn check(w: &Weather, base: usize, size: usize) -> Result<(), String> {
    for (rva, len, align) in w.globals() {
        if rva.checked_add(len).is_none_or(|end| end > size) || !(base + rva).is_multiple_of(align)
        {
            return Err(format!(
                "the global at title+{rva:#x} is not in the image as expected"
            ));
        }
    }
    w.check(&|rva, len| {
        // SAFETY: inside the mapped image (checked against its size).
        (rva.checked_add(len)? <= size)
            .then(|| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) }.to_vec())
    })
}

/// The hook is about to be placed in the image at `base`, after [`check`]
/// passed: where its globals are.
pub fn hooked(w: &Weather, base: usize) {
    let _ = SITE.set(Site::new(w, base));
}

/// At the entry of the game's weather update.
///
/// # Safety
/// Called by the hook, on the thread that runs the update, after [`hooked`].
pub unsafe fn update() {
    let Some(site) = SITE.get() else { return };
    // The update's own thread only; a second one would find it taken.
    let Ok(mut state) = STATE.try_lock() else {
        return;
    };
    // SAFETY: the caller's promise; the site was checked.
    unsafe { state.tick(site, Instant::now()) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, AtomicU8};

    #[test]
    fn the_names_hash_as_the_game_hashes_them() {
        for (word, hash) in [
            ("rain", 0x54A6_9840),
            ("heavyrain", 0x7D71_0BF6),
            ("drizzle", 0x995C_7F44),
            ("shower", 0xE726_79D5),
            ("showers", 0x031E_5073),
            ("heavyshower", 0xE7CB_5783),
            ("thunderstorm", 0x7C1C_4A13),
            ("hurricane", 0x320D_0951),
            ("tropicalstorm", 0x6515_D1FA),
            ("thunder", 0xB677_829F),
            ("thunderlightning", 0x606D_FA69),
            ("sunny", 0x614A_1F91),
        ] {
            assert_eq!(joaat(word), hash, "{word}");
            assert_eq!(
                joaat(&word.to_ascii_uppercase()),
                hash,
                "{word} in capitals"
            );
        }
    }

    #[test]
    fn the_switch_turns_it_off_with_0_and_on_with_1() {
        assert!(!wanted(Some("0")));
        assert!(!wanted(Some(" 0 ")));
        assert!(wanted(Some("1")));
        assert_eq!(wanted(None), ON_BY_DEFAULT);
        assert_eq!(wanted(Some("")), ON_BY_DEFAULT);
        assert!(!wanted(Some("off")) && !wanted(Some("False")), "the words of the layer's other switches");
        assert!(wanted(Some("on")) && wanted(Some("true")));
    }

    #[test]
    fn the_wet_kinds_take_rainy_bases_and_leave_the_rare_and_the_dry_ones() {
        for (kind, base) in WET {
            assert!(BASES.contains(&base), "{kind}");
            assert!(
                !RARE.contains(&kind) && !["thunder", "thunderlightning"].contains(&kind),
                "{kind}"
            );
        }
        for base in BASES {
            assert!(!RARE.contains(&base));
        }
    }

    /// Each thing a script or a mission holds the weather by, alone, holds
    /// it; so does any mix of them; only none of them leaves it to the
    /// schedule.
    #[test]
    fn anything_a_script_or_a_mission_holds_keeps_the_fix_aside() {
        let fields: [fn(&mut Held); 11] = [
            |h| h.on_mission = true,
            |h| h.atmosphere = true,
            |h| h.forced = 11,
            |h| h.overridden = 0,
            |h| h.frozen = true,
            |h| h.locked = true,
            |h| h.over = 11,
            |h| h.release_pending = true,
            |h| h.hold = 1_700_000_000,
            |h| h.transition[0] = 3,
            |h| h.transition[1] = 3,
        ];
        assert_eq!(Held::NOTHING.by(), None);
        for set in &fields {
            let mut h = Held::NOTHING;
            set(&mut h);
            assert!(h.by().is_some(), "{h:?}");
        }
        // Any value but each field's "none" holds it, a negative one too.
        for odd in [-2, i32::MIN, 0, 1, i32::MAX] {
            assert!(
                Held {
                    forced: odd,
                    ..Held::NOTHING
                }
                .by()
                .is_some()
            );
            assert!(
                Held {
                    over: odd,
                    ..Held::NOTHING
                }
                .by()
                .is_some()
            );
            assert!(
                Held {
                    overridden: odd,
                    ..Held::NOTHING
                }
                .by()
                .is_some()
            );
        }
        assert!(
            Held {
                hold: -1,
                ..Held::NOTHING
            }
            .by()
            .is_some()
        );
        for mask in 0u32..1 << fields.len() {
            let mut h = Held::NOTHING;
            for (i, set) in fields.iter().enumerate() {
                if mask & 1 << i != 0 {
                    set(&mut h);
                }
            }
            assert_eq!(h.by().is_none(), mask == 0, "{mask:#b}");
        }
    }

    // The pure decision, on records with made-up addresses.

    const KIND_AT: usize = 0x10_0000;
    const DRY: usize = 0x20_0000;
    const WET_PRESET: usize = 0x30_0000;

    /// A kind's hash lives at `KIND_AT + hash` here; presets rain by name.
    fn kind(addr: usize) -> Option<u32> {
        addr.checked_sub(KIND_AT)
            .and_then(|h| u32::try_from(h).ok())
    }

    fn rain(preset: usize) -> Option<f32> {
        match preset {
            DRY => Some(0.0),
            p if (WET_PRESET..WET_PRESET + 0x100).contains(&p) => Some(0.75),
            _ => None,
        }
    }

    /// The base types (rain, drizzle, shower, thunderstorm with their own
    /// rainy presets, thunder and hurricane), then cycle types of `kinds`
    /// with the dry preset.
    fn table(kinds: &[&str]) -> Vec<Record> {
        let mut r: Vec<Record> = BASES
            .iter()
            .enumerate()
            .map(|(i, w)| Record {
                hash: joaat(w),
                preset: WET_PRESET + i * 8,
                kind_at: 0,
            })
            .collect();
        r.push(Record {
            hash: joaat("thunder"),
            preset: DRY,
            kind_at: 0,
        });
        r.push(Record {
            hash: joaat("hurricane"),
            preset: WET_PRESET + 0x80,
            kind_at: 0,
        });
        for (i, k) in kinds.iter().enumerate() {
            r.push(Record {
                hash: 0xC0DE_0000 + i as u32,
                preset: DRY,
                kind_at: KIND_AT + joaat(k) as usize,
            });
        }
        r
    }

    const CYCLE: i32 = 6;

    fn natural(from: i32, to: i32, weight: f32) -> Blend {
        Blend { from, to, weight }
    }

    #[test]
    fn a_dry_wet_type_of_the_schedule_takes_its_base_preset_and_rains() {
        let records = table(&["heavyrain", "sunny"]);
        let p = plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain).unwrap();
        assert_eq!(
            p.patches[0],
            Some(Patch {
                index: 6,
                kind: joaat("heavyrain"),
                original: DRY,
                replacement: WET_PRESET
            })
        );
        assert_eq!(p.patches[1], None);
        assert_eq!(p.fx, Some(0.75));
        // Half way to a sunny type: half the rain, the sunny type untouched.
        let p = plan(
            &records,
            natural(CYCLE, CYCLE + 1, 0.5),
            &[None; 2],
            &kind,
            &rain,
        )
        .unwrap();
        assert!(p.patches[0].is_some() && p.patches[1].is_none());
        assert_eq!(p.fx, Some(0.375));
        // A weight that is not a number is taken as 0.
        let p = plan(
            &records,
            natural(CYCLE, CYCLE + 1, f32::NAN),
            &[None; 2],
            &kind,
            &rain,
        )
        .unwrap();
        assert_eq!(p.fx, Some(0.75));
    }

    #[test]
    fn a_patch_in_place_is_seen_as_ours_and_kept() {
        let mut records = table(&["shower"]);
        let first = plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain).unwrap();
        let p = first.patches[0].unwrap();
        records[p.index].preset = p.replacement;
        let again = plan(
            &records,
            natural(CYCLE, -1, 0.0),
            &first.patches,
            &kind,
            &rain,
        )
        .unwrap();
        assert_eq!(again.patches, first.patches);
        // Not ours (another type's patch): its rainy preset is the game's, left.
        let other = [Some(Patch { index: 0, ..p }), None];
        assert_eq!(
            plan(&records, natural(CYCLE, -1, 0.0), &other, &kind, &rain)
                .unwrap()
                .patches,
            [None; 2]
        );
    }

    #[test]
    fn base_types_dry_kinds_and_types_that_rain_are_left_as_the_game_has_them() {
        let records = table(&["thunder", "thunderlightning", "sunny"]);
        // The base types themselves (thunder's dry preset included).
        for base in 0..6 {
            let p = plan(&records, natural(base, -1, 0.0), &[None; 2], &kind, &rain);
            assert!(
                p.map_or(true, |p| p.patches == [None; 2] && p.fx.is_none()),
                "base #{base}"
            );
        }
        for t in CYCLE..CYCLE + 3 {
            let p = plan(&records, natural(t, -1, 0.0), &[None; 2], &kind, &rain).unwrap();
            assert_eq!(
                p,
                Plan {
                    patches: [None; 2],
                    fx: None
                }
            );
        }
        // A wet type whose own preset rains.
        let mut records = table(&["rain"]);
        records[6].preset = WET_PRESET + 0x40;
        let p = plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain).unwrap();
        assert_eq!(
            p,
            Plan {
                patches: [None; 2],
                fx: None
            }
        );
    }

    #[test]
    fn a_hurricane_or_a_tropical_storm_in_the_blend_stops_everything() {
        let records = table(&["rain", "hurricane", "tropicalstorm"]);
        for (from, to) in [
            (CYCLE, CYCLE + 1),
            (CYCLE + 1, CYCLE),
            (CYCLE, CYCLE + 2),
            (CYCLE + 2, -1),
            (5, -1),
            (CYCLE, 5),
        ] {
            assert!(
                plan(&records, natural(from, to, 0.5), &[None; 2], &kind, &rain).is_err(),
                "{from} {to}"
            );
        }
    }

    #[test]
    fn a_base_that_is_missing_twice_or_dry_is_not_taken() {
        let mut records = table(&["rain"]);
        records.push(Record {
            hash: joaat("rain"),
            preset: WET_PRESET + 0x10,
            kind_at: 0,
        });
        assert_eq!(
            plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain)
                .unwrap()
                .patches,
            [None; 2]
        );
        let mut records = table(&["rain"]);
        records[0].preset = DRY;
        assert_eq!(
            plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain)
                .unwrap()
                .patches,
            [None; 2]
        );
        let mut records = table(&["rain"]);
        records[0].hash ^= 1;
        assert_eq!(
            plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain)
                .unwrap()
                .patches,
            [None; 2]
        );
    }

    #[test]
    fn the_table_is_said_with_its_bases_and_its_dry_wet_types() {
        let mut records = table(&["rain", "heavyrain", "sunny", "hurricane"]);
        records[1].hash ^= 1;
        let said = survey(&records, &kind, &rain);
        assert!(said.starts_with("a table of 10 weathers;"), "{said}");
        assert!(said.contains("rain #0 (0.75)"), "{said}");
        assert!(said.contains("drizzle not found once with rain"), "{said}");
        assert!(
            said.ends_with(
                "2 of the cycles' types of a wet kind, 2 of them with a preset that does not rain"
            ),
            "{said}"
        );
    }

    #[test]
    fn a_blend_or_a_record_that_cannot_be_read_stops_everything() {
        let records = table(&["rain"]);
        for (from, to) in [(-1, -1), (99, -1), (CYCLE, 99), (CYCLE, -2)] {
            assert!(
                plan(&records, natural(from, to, 0.0), &[None; 2], &kind, &rain).is_err(),
                "{from} {to}"
            );
        }
        let mut records = table(&["rain"]);
        records[6].kind_at = 1;
        assert!(plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain).is_err());
        let mut records = table(&["rain"]);
        records[6].preset = 0x99_0000;
        assert!(plan(&records, natural(CYCLE, -1, 0.0), &[None; 2], &kind, &rain).is_err());
    }

    // The whole hook on memory laid out as the game's.

    /// A preset: its rain at +0x18.
    #[repr(C, align(8))]
    struct Preset([f32; 8]);

    impl Preset {
        fn new(rain: f32) -> Box<Self> {
            let mut p = Box::new(Self([0.0; 8]));
            p.0[6] = rain;
            p
        }
        fn at(&self) -> usize {
            self as *const Self as usize
        }
    }

    /// The globals, each where a test site points.
    #[derive(Default)]
    struct Globals {
        types: AtomicUsize,
        count: AtomicU32,
        blend: [AtomicU32; 3],
        forced: AtomicI32,
        overridden: AtomicI32,
        frozen: AtomicU8,
        locked: AtomicU8,
        over: AtomicI32,
        release_pending: AtomicU8,
        hold: AtomicI32,
        transition: [AtomicI32; 2],
        on_mission: AtomicU8,
        atmosphere: AtomicUsize,
        rain_fx: AtomicU32,
        clock: [AtomicI32; 8],
        season: [AtomicU32; 2],
    }

    /// The game's weather as the tests have it: base types rain, drizzle,
    /// shower, thunderstorm (rainy), thunder (dry), hurricane (rainy), then
    /// cycle types heavyrain, sunny, hurricane, rain (dry presets).
    struct World {
        g: Box<Globals>,
        table: Vec<u64>,
        presets: Vec<Box<Preset>>,
        kinds: Vec<Box<u32>>,
        manager: Box<[u32; 2]>,
    }

    const STRIDE: usize = 0x38;
    const HEAVYRAIN: i32 = 6;
    const SUNNY: i32 = 7;
    const HURRICANE: i32 = 8;
    const RAIN: i32 = 9;
    const BASE_HURRICANE: i32 = 5;

    impl World {
        fn new() -> Self {
            let mut w = Self {
                g: Box::default(),
                table: vec![0; 10 * STRIDE / 8],
                presets: Vec::new(),
                kinds: Vec::new(),
                manager: Box::new([0, 0]),
            };
            let bases = [
                ("rain", 0.5),
                ("drizzle", 0.2),
                ("shower", 0.6),
                ("thunderstorm", 0.9),
                ("thunder", 0.0),
                ("hurricane", 1.0),
            ];
            for (i, (word, r)) in bases.into_iter().enumerate() {
                let p = Preset::new(r);
                w.set(i, joaat(word), p.at(), 0);
                w.presets.push(p);
            }
            for (i, word) in ["heavyrain", "sunny", "hurricane", "rain"]
                .into_iter()
                .enumerate()
            {
                let p = Preset::new(0.0);
                let k = Box::new(joaat(word));
                w.set(
                    6 + i,
                    0xC0DE_0000 + i as u32,
                    p.at(),
                    &*k as *const u32 as usize,
                );
                w.presets.push(p);
                w.kinds.push(k);
            }
            let g = &w.g;
            g.types.store(w.table.as_ptr() as usize, Relaxed);
            g.count.store(10, Relaxed);
            g.forced.store(-1, Relaxed);
            g.overridden.store(-1, Relaxed);
            g.over.store(-1, Relaxed);
            g.transition[0].store(-1, Relaxed);
            g.transition[1].store(-1, Relaxed);
            g.blend[0].store(HEAVYRAIN as u32, Relaxed);
            g.blend[1].store(-1i32 as u32, Relaxed);
            g.rain_fx.store(RAIN_FX_UNUSED, Relaxed);
            for (c, v) in g.clock.iter().zip([0, 10, 3, 2026, 12, 0, 0, 0]) {
                c.store(v, Relaxed);
            }
            w
        }

        fn set(&mut self, index: usize, hash: u32, preset: usize, kind_at: usize) {
            let r = index * STRIDE / 8;
            self.table[r] = u64::from(hash);
            self.table[r + 5] = preset as u64;
            self.table[r + 6] = kind_at as u64;
        }

        fn preset(&self, index: i32) -> usize {
            self.table[index as usize * STRIDE / 8 + 5] as usize
        }

        fn site(&self) -> Site {
            let g = &*self.g;
            Site {
                types: g.types.as_ptr() as usize,
                type_count: g.count.as_ptr() as usize,
                stride: STRIDE,
                preset_at: 0x28,
                kind_at: 0x30,
                rain_at: 0x18,
                blend: g.blend.as_ptr() as usize,
                forced: g.forced.as_ptr() as usize,
                overridden: g.overridden.as_ptr() as usize,
                frozen: g.frozen.as_ptr() as usize,
                locked: g.locked.as_ptr() as usize,
                over: g.over.as_ptr() as usize,
                release_pending: g.release_pending.as_ptr() as usize,
                hold: g.hold.as_ptr() as usize,
                transition: g.transition.as_ptr() as usize,
                on_mission: g.on_mission.as_ptr() as usize,
                atmosphere: g.atmosphere.as_ptr() as usize,
                rain_fx: g.rain_fx.as_ptr() as usize,
                clock: g.clock.as_ptr() as usize,
                season: g.season.as_ptr() as usize,
            }
        }

        fn fx(&self) -> u32 {
            self.g.rain_fx.load(Relaxed)
        }

        /// Everything the hook could write: the table and the intensity.
        fn snapshot(&self) -> (Vec<u64>, u32) {
            (self.table.clone(), self.fx())
        }

        fn blend(&self, from: i32, to: i32, weight: f32) {
            self.g.blend[0].store(from as u32, Relaxed);
            self.g.blend[1].store(to as u32, Relaxed);
            self.g.blend[2].store(weight.to_bits(), Relaxed);
        }
    }

    /// Runs the hook `n` times, a second of real time apart.
    fn run(state: &mut State, w: &World, n: usize, clock: &mut Instant) {
        let site = w.site();
        for _ in 0..n {
            *clock += Duration::from_secs(1);
            // SAFETY: the site's globals are the world's, alive and aligned.
            unsafe { state.tick(&site, *clock) };
        }
    }

    #[test]
    fn the_schedules_wet_weather_rains_and_everything_is_given_back_when_a_script_takes_it() {
        let w = World::new();
        let before = w.snapshot();
        let mut state = State::new();
        let mut t = Instant::now();
        run(&mut state, &w, 2, &mut t);
        assert_eq!(
            w.preset(HEAVYRAIN),
            w.presets[0].at(),
            "heavy rain takes the rain base's preset"
        );
        assert_eq!(f32::from_bits(w.fx()), 0.5);
        // A script forces a type: at the next entry everything is the game's again.
        w.g.forced.store(4, Relaxed);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(w.snapshot(), before);
        assert_eq!(state.counts.stood_aside, 1);
        // Let go of: the schedule's weather rains again.
        w.g.forced.store(-1, Relaxed);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(w.preset(HEAVYRAIN), w.presets[0].at());
        // The blend moves on to a sunny type: given back.
        w.blend(SUNNY, -1, 0.0);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(w.snapshot(), before);
    }

    /// A scripted hurricane held for days of game time, with every other
    /// way a script holds the weather coming and going around it: the hook
    /// writes nothing at all, before, during or after.
    #[test]
    fn a_scripted_hurricane_is_never_touched() {
        for start in [HEAVYRAIN, RAIN, SUNNY] {
            let w = World::new();
            let untouched = w.snapshot();
            let mut state = State::new();
            let mut t = Instant::now();
            // The schedule rains first (but in the sunny case), so the hook holds something when the
            // script comes.
            w.blend(start, -1, 0.0);
            run(&mut state, &w, 2, &mut t);
            assert_eq!(w.snapshot() != untouched, start != SUNNY);
            // The script: a timed transition to the hurricane, then the type forced and frozen.
            w.g.over.store(BASE_HURRICANE, Relaxed);
            run(&mut state, &w, 1, &mut t);
            let given_back = w.snapshot();
            assert_eq!(
                given_back, untouched,
                "every type its own preset again, the intensity unused"
            );
            w.g.over.store(-1, Relaxed);
            w.g.forced.store(BASE_HURRICANE, Relaxed);
            w.g.frozen.store(1, Relaxed);
            for day in 0..30 {
                w.g.clock[1].store(1 + day % 28, Relaxed);
                // The schedule's blend moves under it, wet types included.
                w.blend(
                    [HEAVYRAIN, RAIN, SUNNY, HURRICANE][day as usize % 4],
                    RAIN,
                    0.5,
                );
                w.g.hold
                    .store(if day % 3 == 0 { 1_700_000_000 + day } else { 0 }, Relaxed);
                w.g.release_pending.store((day % 5 == 0) as u8, Relaxed);
                run(&mut state, &w, 1440, &mut t);
                assert_eq!(w.snapshot(), given_back, "day {day}");
            }
            // The script lets go; the hold after the release still runs.
            w.g.forced.store(-1, Relaxed);
            w.g.frozen.store(0, Relaxed);
            w.g.release_pending.store(0, Relaxed);
            w.g.hold.store(1_700_100_000, Relaxed);
            run(&mut state, &w, 100, &mut t);
            assert_eq!(w.snapshot(), given_back);
        }
    }

    /// Each way a script or a mission holds the weather, from the start:
    /// nothing is ever written.
    #[test]
    fn nothing_is_written_while_a_script_or_a_mission_holds_the_weather() {
        let holds: [fn(&World); 11] = [
            |w| w.g.on_mission.store(1, Relaxed),
            |w| w.g.atmosphere.store(w.manager.as_ptr() as usize, Relaxed),
            |w| w.g.forced.store(RAIN, Relaxed),
            |w| w.g.overridden.store(HEAVYRAIN, Relaxed),
            |w| w.g.frozen.store(1, Relaxed),
            |w| w.g.locked.store(1, Relaxed),
            |w| w.g.over.store(RAIN, Relaxed),
            |w| w.g.release_pending.store(1, Relaxed),
            |w| w.g.hold.store(1_700_000_000, Relaxed),
            |w| w.g.transition[0].store(RAIN, Relaxed),
            |w| w.g.transition[1].store(RAIN, Relaxed),
        ];
        for (i, hold) in holds.iter().enumerate() {
            let mut w = World::new();
            // The atmosphere's manager with presets in use.
            w.manager[1] = 1;
            hold(&w);
            let before = w.snapshot();
            let mut state = State::new();
            let mut t = Instant::now();
            for blend in [HEAVYRAIN, RAIN] {
                w.blend(blend, -1, 0.0);
                run(&mut state, &w, 20, &mut t);
                assert_eq!(w.snapshot(), before, "hold {i}");
            }
        }
        // A manager whose count cannot be read holds it too.
        let w = World::new();
        w.g.atmosphere.store(0x10, Relaxed);
        let before = w.snapshot();
        let mut state = State::new();
        run(&mut state, &w, 5, &mut Instant::now());
        assert_eq!(w.snapshot(), before);
    }

    #[test]
    fn a_hurricane_of_the_schedule_is_left_as_the_game_has_it() {
        let w = World::new();
        let before = w.snapshot();
        let mut state = State::new();
        let mut t = Instant::now();
        run(&mut state, &w, 2, &mut t);
        assert_ne!(w.snapshot(), before);
        // On the way to a hurricane: everything given back, and nothing while it lasts.
        w.blend(HEAVYRAIN, HURRICANE, 0.1);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(w.snapshot(), before);
        for blend in [
            (HURRICANE, -1),
            (HURRICANE, RAIN),
            (RAIN, HURRICANE),
            (BASE_HURRICANE, -1),
        ] {
            w.blend(blend.0, blend.1, 0.5);
            run(&mut state, &w, 10, &mut t);
            assert_eq!(w.snapshot(), before, "{blend:?}");
        }
    }

    #[test]
    fn the_intensity_is_taken_only_from_unused_and_given_back_exactly() {
        let w = World::new();
        let mut state = State::new();
        let mut t = Instant::now();
        // The game set its own: kept, while the type still rains.
        w.g.rain_fx.store(0.3f32.to_bits(), Relaxed);
        run(&mut state, &w, 3, &mut t);
        assert_eq!(f32::from_bits(w.fx()), 0.3);
        assert_eq!(w.preset(HEAVYRAIN), w.presets[0].at());
        // Unused again: taken.
        w.g.rain_fx.store(RAIN_FX_UNUSED, Relaxed);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(f32::from_bits(w.fx()), 0.5);
        // The game writes its own while it is held: its value stays, and is not given back over.
        w.g.rain_fx.store(0.8f32.to_bits(), Relaxed);
        run(&mut state, &w, 1, &mut t);
        w.blend(SUNNY, -1, 0.0);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(f32::from_bits(w.fx()), 0.8);
    }

    #[test]
    fn a_slot_the_game_rewrote_is_not_given_back_over() {
        let mut w = World::new();
        let mut state = State::new();
        let mut t = Instant::now();
        run(&mut state, &w, 2, &mut t);
        // The game points the type at a preset of its own.
        let fresh = Preset::new(0.0);
        w.table[HEAVYRAIN as usize * STRIDE / 8 + 5] = fresh.at() as u64;
        w.g.forced.store(1, Relaxed);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(w.preset(HEAVYRAIN), fresh.at());
        assert_eq!(state.counts.given_back, 0);
    }

    #[test]
    fn a_new_table_is_never_written_with_the_old_ones_patches() {
        let w = World::new();
        let mut state = State::new();
        let mut t = Instant::now();
        run(&mut state, &w, 2, &mut t);
        let old = w.table.clone();
        // A load: a new table, the type dry again there.
        let other = World::new();
        let fresh = other.table.clone();
        w.g.types.store(other.table.as_ptr() as usize, Relaxed);
        w.blend(SUNNY, -1, 0.0);
        run(&mut state, &w, 2, &mut t);
        assert_eq!(w.table, old, "the old table is not written");
        assert_eq!(
            other.table, fresh,
            "nothing of the old patch in the new one"
        );
        // The wet type of the new table rains with the new table's own base preset.
        w.blend(HEAVYRAIN, -1, 0.0);
        run(&mut state, &w, 1, &mut t);
        assert_eq!(other.preset(HEAVYRAIN), other.presets[0].at());
        assert_eq!(w.table, old);
    }

    #[test]
    fn the_counts_say_what_was_done() {
        let w = World::new();
        let mut state = State::new();
        let mut t = Instant::now();
        run(&mut state, &w, 2, &mut t);
        w.blend(RAIN, -1, 0.0);
        run(&mut state, &w, 2, &mut t);
        w.g.on_mission.store(1, Relaxed);
        run(&mut state, &w, 2, &mut t);
        assert_eq!(
            state.counts,
            Counts {
                patched: 2,
                given_back: 2,
                stood_aside: 1,
                fx_taken: 1
            }
        );
    }
}
