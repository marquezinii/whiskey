# Shaders and pipelines: what is kept, and when the game waits

The game creates some 100,000 pipelines while it loads and draws with a few thousand of them in a
session. Each host pipeline needs its shaders translated (the console's code to DXIL) and then
compiled by the graphics driver. Translating takes milliseconds to seconds a shader; the driver's
compile takes from milliseconds to many seconds a pipeline. Done at a pipeline's first draw, that
work is a pause in play. So Whiskey does it ahead, keeps what it made on disk, and holds the game
at its menu while it works ("Preparing shaders"). This note says what is kept where, what each
part is keyed by, what makes the game wait, and what happens in each case a player meets.

The code: `crates/whiskey-gpu/src/pipeline/make.rs` (the workers, the hold, the panel),
`pipeline/blobs.rs` (compiled pipelines on disk), `pipeline/created.rs` (the lists of earlier
runs), `shader_cache.rs` (translations on disk), `crates/whiskey-pipeline` (the cache store and
the reading of sources for keys), `pipeline-lists/` (lists carried in the package).

## What is kept where

All of it is under the cache folder, `%LOCALAPPDATA%\whiskey\cache` (or `WHISKEY_CACHE_DIR`).
Deleting the folder is always safe: the next start is a first start again.

| What | Where | Key |
|---|---|---|
| Translations | `shaders\xx\…` | the container's bytes, the translator, the host, the rules |
| Compiled pipelines (the driver's blob) | `pipelines\blobs\xx\…` | a hash of all the pipeline's host description holds |
| Every pipeline the game created | `pipelines\created-pipelines.bin`, `created-shaders.bin` | the pipeline's key |
| Pipelines drawn with, per run | `pipelines\drawn-pipelines.txt` | the pipeline's key |
| Quad mask variants drawn with | `pipelines\quad-pipelines.txt` | the pipeline's key |
| Which blob each pipeline was made with | `pipelines\blob-names-<build>.txt` | the build that names blobs |
| Pipelines the driver crashed on | `pipelines\crashed.txt` | the translator |
| Static samplers' order | `pipelines\static-sampler-order.txt` | — |
| The package's lists | `bin\pipeline-lists\` (read only) | keys only, nothing of the game |

A pipeline's **key** is a hash of its shaders' container hashes and the state the game created it
with: the same in every run, whatever Whiskey version. A blob's **name** is a hash of the host
description: kind, root signature, the translated code and the state. It changes only when what
the driver is given changes.

Under Wine (vkd3d-proton) the blobs have a folder for each vkd3d-proton build, interface key and
driver cache UUID (`blobs-<host>`), and one of their own with the GPU capture library loaded
(`blobs-pix`). On Windows the driver refuses a blob of another driver or adapter and the pipeline
is compiled again and its entry replaced.

## The keys, and what invalidates each

**Translations** are keyed by the container, by the translator and by the host:

- the translator's sources, their code only: comments and layout do not count
  (`whiskey_pipeline::code`), so a comment edited or a line wrapped does not translate anything
  again; a change of code does, everywhere;
- the version of the compiler that built it;
- the settings a translation reads: the loop limit, the clean-up passes, every `WHISKEY_` switch
  in `whiskey_shader::SWITCHES`, the view heap's limits, whether the host runs waves of 32, and
  whether it is NVIDIA's;
- for each program, the rules by hash that apply to it (`emit::rules_for`): a rule edited
  translates again only the programs it applies to.

Not the package's version: a release that leaves the translator alone keeps every translation.
`whiskey_shader`'s tests check that `sources()` names every file of the crate and `SWITCHES` every
switch its code reads; with no version in the key, that is what stops a changed translator from
serving old work.

**Blobs** are named by what the driver is given, so they need no key of the layer at all: a
translator change that leaves a program's code the same leaves its pipelines' blobs good. Only
the pipelines whose code really changed are compiled again. A replacement shader
(`shaders/replace`) changed in a release does the same for its own program's pipelines.

**The names file** maps a pipeline's key to its blob's name, so that a start can pass over a
pipeline whose blob is there without translating its shaders. It is keyed by the translator and
by the code that builds a host description (`host.rs`, `blobs.rs`, `root.rs`, `signature.rs`).
When that changes, a start names every pipeline again: each pipeline's shaders are read from the
translations' cache, translated if they are not there, and the name worked out. Each build has
its own file; the newest four are kept.

**The lists** (`created-*`, `drawn-*`, `quad-*`) are of the game's own calls and keys: no change of
Whiskey invalidates them.

## The hold

From the game's first pipeline, workers make every pipeline the lists of earlier runs name and
every one the game creates. The game gets no input until the queue is empty (`holding_input`),
and stands at its loading screen while it builds its render phases until the second batch is
made (`wait_until_all_made`). The panel at the top shows the count.

What the hold waits for is chosen at each start (`quick_start`):

- **A first start**, where this cache's own runs drew with fewer than 1,000 pipelines, waits for
  all: the package's lists name some 3,200 of the game's pipelines, too few to play on. The panel
  says "Only the first start takes this long."
- **A later start** waits for what the player needs first: the pipelines the cache's runs and the
  package's drew with (the 20,000 drawn in the most runs), and every compute pipeline. The rest
  are made beside the game. The panel says "The rest are made while you play."
- `WHISKEY_SHADER_WAIT=all` waits for all at every start; `needed` waits for the needed even at
  the first.

A later start only waits at all when something has to be made: with everything on disk, a
pipeline nothing drew with is passed over after one look at the blob folders' listing, and only
the drawn and compute ones are created from their blobs.

The choice is made only where a draw waits for a pipeline being made (the game's watchdog is fed
meanwhile): a draw whose pipeline is not made has it made on its own thread, never dropped. A
pipeline late is a pause in play, never a wrong picture.

## Threads

- **Workers**: three quarters of the logical processors (2 to 24), below normal priority. While
  the game is held, one more for each processor past them (24 in all at most), as long as the
  PC has 1.5 GB of memory free and 2 GB to commit: a compile takes a processor and some hundreds
  of MB for its whole time.
- **The queue**: what a draw or dispatch asks for first, then the wanted (drawn before, and
  compute: the slowest compiles start first), then the rest.
- **After a quick start**, a quarter of the logical processors' worth of workers make the rest
  (3 on a 12-thread PC, 8 on a 32-thread one), below normal priority; every worker still takes
  what a draw asks for and what is wanted.
- **A draw** whose graphics pipeline no worker has taken makes it on its own thread. A compute
  pipeline a dispatch waits for is made on the dispatching thread too.
- **One writer thread**, below normal priority, writes the blobs and the lists.

## Every case a player meets

Before means before the changes this note came with (`perf/shader-pipeline-load`), after means
with them. Nothing here was timed in the game; the times quoted are the code's own notes of
earlier runs.

1. **The first start ever.** Nothing on disk. Before and after: the game is held until every
   pipeline it creates is made (39 minutes of compiles on a 12-thread PC in one run's notes),
   with "Only the first start takes this long."; compute pipelines are now made ahead of the
   graphics ones, so the longest compiles do not finish the hold last.
2. **The second start.** Everything on disk. The listed pipelines that nothing drew with are
   passed over after a look at their blob; the drawn and compute ones are created from their
   blobs, in milliseconds each. Before: one file system call for each look, some 100,000, on
   the workers. After: one listing of the blob folders, read once.
3. **After a Whiskey update.**
   - *The translator's code did not change* (most releases): before, the package's version was
     in the translations' key, so every shader was translated again, and every pipeline named
     again with them, at the first start of each release. After: the translations are kept; if
     the code that names blobs did not change either, the names are kept and the start is a
     second start.
   - *Only comments or layout changed in it*: as above, after.
   - *Its code changed*: every shader is translated again (its key is new). Programs whose
     code comes out the same keep their pipelines' blobs; the others are compiled again.
     Before, the game was held until all of those were made: if a change touched every
     program, as long as a first start. After, a later start waits only for the pipelines the
     player drew with and the compute ones; the rest are made beside the game.
4. **After a GPU driver update.** The translations are kept (they do not depend on the driver).
   The driver refuses every blob. The drawn and compute pipelines are compiled again during the
   hold and their entries replaced. A pipeline nothing drew with was passed over, its old blob
   being there: its first draw in play compiles it (a pause) and replaces its entry. Before
   and after the same, but for the hold of a later start (above).
5. **A new graphics card, or another vendor's.** As a driver update for the blobs. A vendor
   change or a card with other wave sizes or heap limits also translates again the shaders
   whose key holds those (NVIDIA or not, waves of 32, the heap's null slots).
6. **A game update.** Changed shaders have new container hashes, so their pipelines have new
   keys: they are made as on a first start for those pipelines, and listed for the next. The
   old build's records stay in the lists: their pipelines are passed over (their blobs are
   there) or, if drawn with, created from their blobs and kept for the run.
7. **Changing graphics options in the game.** The game created every permutation at its load;
   an option picks among them. A pipeline nothing drew with before was made at the start for
   its blob only and released: its first draw creates it again from the blob (milliseconds,
   on the drawing thread), and the next start keeps it. A pipeline whose blob is missing is
   compiled there, a longer pause, once.
8. **Few cores and many.** The workers scale with the logical processors (above). On 6 cores
   and 12 threads: 9 workers, up to 12 while the game is held if memory allows, 3 beside the
   game after a quick start. On 16 cores and 32 threads: 24, 24, and 8.
9. **A full drive, a damaged cache, a write cut short.**
   - Translations: an entry the drive does not take is used all the same and translated again
     next time (before, it made the shader count as one that does not translate, and its draws
     were dropped, for the run). Each entry carries the hash of what it holds; one that does
     not match (a PC that lost power after the write) is translated again.
   - Blobs: written to a temporary name and renamed when whole; each carries its hash; a short
     or damaged one, or one the driver refuses, is compiled again and replaced. A write that
     fails is counted and the pipeline compiled again by the next run.
   - Lists: appended; a record cut short ends the reading, and the next append writes over it.
   - Under Wine, where each host has a folder of blobs (`blobs-` and 16 hex digits), the
     folders of hosts no longer run are deleted (`pipeline/prune.rs`): once a run has written
     in exactly one host folder, every other host folder but the most recently written is let
     go of, with a log line of what it freed (`WHISKEY_CACHE_PRUNE=0` keeps them). Nothing
     else is ever deleted to make room: on Windows a new driver replaces blobs in place, and
     the cache grows with each translator change (translations are named by their content, so
     an old translator's cannot be told from the current one's; blobs of the old code stay).
     Deleting the cache folder is the way back to an empty one.
10. **Several versions or installs.** All share one cache folder unless `WHISKEY_CACHE_DIR` sets
    another. Translations of different translators sit side by side; blobs are shared by name;
    each build keeps its own names file, so two versions run in turn (a version put back from
    the launcher's list, or two installs) no longer name every pipeline again at each switch.

## Switches

- `WHISKEY_SHADER_WAIT=all|needed`: what a start's hold waits for (above). Unset, the choice is
  made at each start.
- `WHISKEY_CACHE_DIR`: the cache folder.
- `WHISKEY_CACHE_PRUNE=0`: the blob folders of hosts no longer run are kept (Wine).
- `WHISKEY_SKIP_PIPELINES`: pipelines not made (for finding a faulty one).

## Looked at and left out

- **A version for each pass of the translator** in place of its code in the key, so that an
  update translates again only the shaders a pass touches (a sibling fork keeps a hand-raised
  epoch and versions by path, checked by a tool that translates a frozen corpus for several host
  profiles). Without such a corpus nothing would catch a pass changed and its version not
  raised: a wrong translation served from the cache, a wrong picture. The driver's compile,
  the long part, is already done again only for programs whose code changed.
- **A folder of blobs for each driver on Windows** (a sibling layer's). It would make a driver update compile
  every pipeline again before the blobs could be told good, where now the drawn ones are
  compiled at the hold and the rest at their first draw; and it needs the old folders deleted.
- **Making every pipeline again in the background after a driver update.** Some 100,000
  compiles beside the game for pipelines the player may never draw.
- **D3D12 pipeline libraries** (`ID3D12PipelineLibrary`): the blobs replaced one, which was
  written whole at every save (5.35 GB, 79 s under Proton) and lost all of a run that ended
  before a save.
- **Deleting entries not used for a while** (VODKA's open #2607, DarlingLucia's pruning): an
  age counted in days deletes everything of a player who comes back after a month, who then
  waits as at a first start. Worth doing counted in runs, or by what the current build can
  still name. What is done instead is by name: under Wine, the folders of other hosts (above).
- **Lists stamped with the game's build**, so that a game update's old records are not made and
  kept: not done; their cost is a blob read each.
