# Changelog

What changed in each version, for players. A merge into `main` that raises the version
publishes that version's section as the release's notes. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-15

Steadier and lighter where the game is heaviest: less of the processor for each draw, a guard
that keeps the layer within the card's memory, crashes others found fixed here, audio that does
not wait for the decoder, and a launcher with more of the game's own settings.

> **About this release.** Most of what this version changes is fixes and ideas from the projects
> Whiskey builds on, written or ported for it. Each change builds and passes its tests, but most
> were **not played in Whiskey before this release, and no frame rate was measured**; each one
> that could surprise someone has a switch to go back, named below. If something looks or runs
> worse than in 0.1.0, an [issue](https://github.com/marquezinii/whiskey/issues/new/choose) with
> the support bundle from *Help* is the fastest way to a fix.

### Highlights

- **Less waiting on the processor**: each of the game's 10,000 and more draws a frame costs the
  layer less, the game's threads and the decompression's are ranked so they crowd each other
  less, and the layer's work no longer waits on locks it can do without.
- **Within the card's memory**: past 90% of the card's budget, the layer lets go of what is not on
  screen until it is back under 85%, and the log says what holds the card's memory, kind by kind.
- **Fewer crashes**: a dozen crashes found by other projects fixed (a page fault in streamed
  geometry, out of memory at the first frame, unfilled draw records, and others); a failure
  inside one recorded call no longer ends the game; when the card fails, a record of what was
  sent to it last is kept for the support bundle.
- **Audio**: voices decoded ahead of the game, and a mixer that never waits for the decoder.
- **The launcher**: a preset like the Series S for PCs with room to spare, ray tracing at the
  game's minimum, the rest of the menu in the game's picture settings before playing, *Native
  (DLAA)*, a look of its own, and the menu in the game (F10) in Portuguese too.
- **Logs worth sending**: every run's log is kept, and the log says, every ten seconds, how the
  processor's threads are used.
- **The first start after updating translates the shaders again, once, and takes long.**

### Audio

- The XMA voices decode up to 60 ms ahead of their rings, wait 50 ms for the game's next buffer
  before they end (and start again if it comes after), and the game's mixer writes the next
  block of a ring itself when it moves the read position on, trying its locks and never waiting
  for the decoder (`WHISKEY_AUDIO_BUFFER_MS`, `WHISKEY_XMA_HOLD_MS`, `WHISKEY_XMA_REFILL`, each
  `0` to go back).
- New and off by default: the game's Opus voices and its reverb computed on threads of their own
  instead of the mixer's (`WHISKEY_AUDIO_ASYNC=1`).
- The XMA transform reads tables instead of computing sines and cosines for each frame (the same
  samples), the decoder's lock is not held while the audio memory is zeroed, the controller's
  haptics never make the mixer wait for their ring, a context's fields are written with a
  compare-exchange, and a sample that is not a number is taken as zero in the reverb.
- The reverb's sums are made with the processor's AVX instructions (`WHISKEY_DSP_SIMD=0` goes
  back).

### Video memory

- The buffers of constants of the lists on the card go back to a pool when a list is cleared
  (`WHISKEY_CARD_CONST_POOL`; `0` keeps one for each list as before), and DLSS lets go of its old
  feature before it makes the new one.
- On a card whose budget is under 10 GiB: ray tracing's and geometry's chunks are taken from
  heaps of 4 MiB of their own, and the streamed textures are cut from the free range nearest
  their size (`WHISKEY_FIXED_TILE_HEAP`, `WHISKEY_TEXHEAP_FIT`; `1` or `0` for any card).
- A heap of placed buffers that ran out of memory is tried again a second later instead of
  leaving every later buffer committed. A thread waiting for upload memory is woken when bytes come
  back, and copies made at the same time no longer all see the same room on the card.
- A guard against running past the card's memory, on every card: past 90% of the budget the kept
  textures (those not on screen) hold at most 256 MB and the layer's empty heaps go back, until
  the use is under 85% (`WHISKEY_VRAM_GUARD=0` goes back). A run on a 12 GB card at 4K went from
  11.4 to 12.05 GB of an 11.3 GB budget and the frame rate fell with it; the guard frees only
  cache and empty heaps, and how far that brings the use down is not measured.
- `WHISKEY_KEPT_MIPS_MB=<n>`, off unless asked: a ceiling on the kept textures, at the cost of a
  texture asked for again coming later from the disk.
- The log's line every five seconds says what the layer holds on the card, by pool, the kept
  textures, the room free in its heaps and what is outside them all (the driver, DLSS, frame
  generation, the swap chain), so a run that runs out says who took it.

> Written from fixes in the projects Whiskey builds on. Built and unit-tested; **not yet played in
> Whiskey, and no frame rate, video memory or audio underrun was measured**. The switches above
> reach the game from the launcher's own start as well.

### Picture

- Closer to the console, each a fix that ships on with a switch to go back: on a card under
  10 GiB, the alias pool keeps apart the textures that must not share memory (dots on the
  waterline, a blue fringe at the shore, bands in the Focus view; `WHISKEY_ALIAS_GUARDS`,
  `WHISKEY_ALIAS_OWN`, `WHISKEY_ALIAS_OWN_SCREEN`, only within the budget) and starts a pooled
  texture as D3D12 asks (`WHISKEY_ALIAS_INIT`); textures under an upscaler take the bias the game
  sets on its own samplers (`WHISKEY_SECONDARY_BIAS`); the sampler heap's spare slots filter
  again instead of reading as nearest texels; ray tracing waits for the geometry the game is still
  writing and leaves out instances of no usable transform; a rectangle's fourth vertex is rounded
  as the console rounds it.
- In the shader translator, all in the one translation again below: half-precision interpolation
  takes its upper half, clamp and output modifier; a ray query's negative start is taken as zero
  and its hit read only after the test; a descriptor joined after a per-lane branch is read per
  lane (`WHISKEY_DESCRIPTOR_JOINS=0` goes back); a cube map sampled with gradients keeps its
  lowest level; dual-source blending leaves the other targets' blend off; a branch on a negated
  condition goes the right way.
- New and off by default, as each costs memory or speed: `WHISKEY_POOL_ZEROS=1` (coloured blocks
  over the Focus view and water, about 3% slower under 10 GiB), `WHISKEY_ALIAS_BYTES=1` (coloured
  outlines at edges, more video memory), `WHISKEY_DLSS_REACTIVE=1` (trails under DLSS on
  particles) and `WHISKEY_CLAMP_HDR=1` (bright or dark dots).
- The border colour of a sampler is kept within [0, 1], as D3D12 takes it; where the game asks
  more of a float texture, that is less than the console.
- BCPack textures go to fast-bcpack first and to Whiskey's own decoder where it refuses a stream
  (`WHISKEY_FAST_BCPACK=0` goes back); it reads some streams the old decoder refused, so a texture
  that was missing may now show.

### Frame times

- The card's memory is looked at once a second by a thread of its own, not by the one that
  presents, where the look took milliseconds at times (`WHISKEY_MEMORY_LOOK_ASIDE=0` goes back).
- Off unless asked, to compare: `WHISKEY_STAGING_TRIM=1` gives back the upload memory left idle,
  and `WHISKEY_SKIP_EMPTY_WORK=1` lets go of draws that would run no work.
- Less of the processor for each of the 10,000 and more draws a frame: the draw counts every
  recording thread kept in one shared place are spread one place a thread, a find in the fed heap
  lends its copy instead of counting it, and a root view in a list's block is found without a
  count on its buffer. The same calls go to the card. Measured on synthetic benchmarks only, with
  six threads recording (some tens of nanoseconds a draw); not in the game.
- The log's line every five seconds says how the game's draws fall into runs an indirect
  execution could record (same pipeline, targets and root signature, nothing between), and what
  changes inside them: whether recording runs of draws on the card would pay is read from a
  player's run (`WHISKEY_DRAW_RUNS=0` leaves it out; some nanoseconds a draw).
- A window of the game's memory is made, and a reserved buffer's pieces taken and given back,
  outside the tables other threads look in, so those threads no longer wait behind the driver
  (`WHISKEY_MAKE_OUTSIDE_LOCKS=0` goes back). The card's memory figures are asked by a thread of
  their own instead of the one placing textures (`WHISKEY_CARD_LOOK_ASIDE=0` goes back).
- For A/B runs, all off unless asked: `WHISKEY_TITLE_PRIORITY_MAX` (`1` or `ab`) keeps the
  game's threads at above normal at most on CPUs of 12 threads or fewer, where they crowd out the
  layer's own; `WHISKEY_DSTORAGE_PRIORITY=above` and `WHISKEY_DSTORAGE_YIELD_MS=N` for late
  textures and roads. Not run in the game.
- The log's line every five seconds gives the slowest 1% and 0.1% of frames, the longest one and
  how many went past twice the median, with the run's lows so far; the F9 panel's detailed view
  too. Pauses of two seconds or more are left out.
- Less waiting on the frame's path: the log's line and the F9 panel read memory as the look on its
  own thread saw it, a fence already reached answers without its lock, retired objects are dropped
  by a thread of their own (`WHISKEY_DROP_ASIDE=0` goes back), a DirectStorage submit wakes one
  worker per command, the title's reservations are found through an index, and the frame's
  descriptors, picks and ray tracing lists allocate less.
- New and off by default: `WHISKEY_SWEEP_BEHIND=1` runs the five-second sweep behind the work on
  the card instead of waiting for all of it, which should take a spike out of the 0.1% low.

### Stability

- A view heap the game lets go is kept until the card is done with it, on every card
  (`WHISKEY_HEAP_RETIRE=0` goes back); heaps left wholly free are given back when the card is short
  of room (`WHISKEY_HEAP_RETIRE_IDLE=0`); barriers name only their texture's subresources and keep
  it until the list is reset; a held fence wait keeps its fence; ray tracing keeps the old bottom
  levels until a rebuild has run; DLSS resets its history after a missed evaluation; a panic in the
  translator or in a pipeline's making is caught instead of ending the game; the audio heap stays
  allocated while the decoder reads it.
- The decoded-data cache of DirectStorage is marked as Whiskey's and made again once.
- Crashes the forks found and fixed, ported or written anew: a streamed geometry chunk is
  unmapped only after the copies in flight (a page fault); the newer resource descriptions are
  read 64 bytes apart, as the game lays them out; the low 4 GiB cushion is taken before mods and
  libraries load (out of memory at the first frame); a ray-tracing geometry with no index buffer
  no longer reads address 8; indirect records the game has not filled run empty and a mesh
  dispatch keeps to the card's 65,535 groups (`WHISKEY_INDIRECT_UNFILLED=0` goes back); a
  DirectStorage read Windows refuses for want of a resource is tried again for 1.5 s; ray
  tracing's idle chunks stay mapped while their buffer lives, a device removed measured in
  Palmline, at up to some hundreds of MB of video memory (`WHISKEY_RT_DEFER_UNMAP=0` goes back);
  a panic while recording one of the game's lists leaves that call out instead of ending the
  game (`WHISKEY_CATCH_PANICS=0` goes back); two waits on the card notice a lost device; a loaded
  texture the layer cannot rebuild is read as placed instead of stopping the game.
- After Porto's notes, written anew: a range of ray tracing's memory the game frees is given
  back only once the card has run what may still use it (`WHISKEY_RT_HOLD_FREES=0` goes back); a
  record of the last work sent to the card, numbers only, is written as `failure-record.txt`
  beside the crash log when the card is lost, hangs or the game crashes, and the launcher's
  support bundle carries both (`WHISKEY_FAILURE_RECORD=0` leaves it out); when the card stops,
  the log says how far each queue got; a game file Windows refuses to open (an antivirus, a
  backup holding it) is tried again for 3 s, then named in the log with Windows' error
  (`WHISKEY_FILE_RETRY_MS=0` goes back). `WHISKEY_SAVE_ASIDE=1`, off unless asked: on a hard
  disk, a save is checked at once and written by a thread of its own, so the game does not stand
  still for the disk at each autosave; the game is then told it saved before the file is on the
  disk, which is why it is not on.
- Every switch reads alike: `0`, `off`, `false`, `no` and a blank turn it off, `1`, `on`, `true`
  turn it on, whatever the case. Some took any value as on before, `0` too (`WHISKEY_D3D12_DRED`
  among them), and some took `off` as on; a fix that is on stays on with a blank.
- Every run's log is kept, in `logs\sessions`, named by when it ended; the oldest go once all of
  them pass 512 MB. Before, the next start wrote over it.
- The log says, every ten seconds, how many of the PC's threads the run keeps busy and its five
  busiest threads in parts of a core, so a run held back by the processor shows it
  (`WHISKEY_CPU_LINE=0` leaves it out; a millisecond every ten seconds, on a thread of its own).

> Built and unit-tested; **not yet played in Whiskey, and no frame rate, frame time or video
> memory was measured**. The switches above reach the game from the launcher's start as well.

### Output size

- A Series S with a 4K output starts: the block the game carves its back buffers from is sized
  for 4K too, where the game stopped at the opening. That was also the case of *Game's own* on a
  Series S after a Series X session had saved 4K. Built and unit-tested, not played in the game.

### Weather

- Off for now, `WHISKEY_WEATHER_FIX=1` to try it, with no option to show: rain in the wet weathers
  of the game's own schedule. It becomes the layer's own once a run in the game shows the rain
  falling and a scripted hurricane still coming. In this version of the game most of
  them (rain, showers, drizzle, storms) show a preset in which it does not rain, so rain clouds
  came and nothing fell; on the console today it rains. Such a weather now takes the preset of the
  game's own rain of its kind, sky and light included, while the schedule has it, and the falling
  rain follows. Which weather comes and when, the season, hurricanes and tropical storms, and
  anything a mission or a script sets stay exactly as the game has them: the moment one holds the
  weather, every weather has its own preset back. **Built and unit-tested, not yet played in the
  game.**
- Not changed: the weather that stays on one type, and the season that stays the first winter.
  What other projects do for those either lets go of what a script may still hold (one such fix
  kept a scripted hurricane from coming) or needs facts from a source without a licence. The log
  now says who holds the weather, from when to when in the game's time, and the season in use, so
  a run can show where it is stuck.

### The launcher

- A preset more, **Like the Series S**, for a card of more than 9 GB with 16 GB of RAM: a Series
  S at 1920x1080 and 30 fps, drawn as that console draws it (its own textures, shadows and
  mirrors, rendered at two thirds of the output each way). Such a PC got Balanced before, which
  lowers all three for an 8 GB card. It is the first start's choice for that PC alone; a
  preset already set stays. Expected to fit from the console's own memory, not run in the game.
- The preset row is greyed out while the game runs, as the rows that write the game's settings
  are: F10 owns them then.
- The install's check (a file missing from `bin`, a folder that cannot be written, the drive's
  free room, a small card or RAM) and the errors a start can give are in Portuguese too.
- Ray tracing has a third choice, **The game's minimum**, between On and Off: the card's ray
  tracing stays on and the game's five ray-tracing settings go to their lowest, where Off drops
  the passes without the game knowing. Less than the console's, so a choice and never the
  default; the player's own values come back when leaving it. Untested in the game, as the row says.
- A look of its own. The pages are tabs along the top; the home page holds the whiskey, with
  PLAY and the four quick options (now named) in it and this PC's state above; every other page
  has an index of its sections that the rows glide to. Titles and values are set in Bahnschrift,
  Windows' own. Every option and every text is where it was.
- Things move only when you click (a page coming in, a switch going over, the rows gliding to a
  section), for a fifth of a second, and not at all when Windows' animations are off.
- A background picture is shaded further, so the quieter text reads on a bright one.
- *Shaders at the start* says what it does. Its default, now named *Automatic*, is what *All*
  did all along: every shader at the first start, then only those needed. *All, every start*
  (`shader_wait = every`) is new and really waits for all of them at each start; *Needed only*
  is as before. An `options.ini` that says `all` reads as *Automatic*, so no one's starts change.
- *Game › Audio › Audio decoding on threads (experimental)*, off by default (`audio_threads`):
  the game's Opus voices and its reverb on threads of their own (`WHISKEY_AUDIO_ASYNC=1`). It
  may help where the radio or the sound stutters in heavy scenes; it has not been checked in the
  game.
- On a first start, the preset the launcher picks for your PC no longer turns on fast shader
  math (Light did), since it can leave black pixels where the console has none. Choosing Light
  yourself turns it on as before; either way the preset shows as Light.
- `WHISKEY_ALIAS_SHARE` and `WHISKEY_BCPACK_OLD_BC7`, set where the launcher is started, now
  reach the game too, so each can be compared on and off from the launcher.
- *Output size* says which size *Game's own* is for the console chosen (1920×1080 as a Series
  S, 3840×2160 as a Series X; one the game saved can take its place), and that any console takes
  any size: a Series S can output 4K, a Series X 1440p. *Upscaler mode* says the size DLSS or FSR
  renders at for that output (as 1440p → 960p).
- A sharpening the menu in the game (F10) set between the launcher's steps (as 0.3) goes on to
  the next step when clicked, where it went back to *Automatic*.
- *Frame generation* is the game's own setting, as the menu in the game (F10) has it: *Off*, *2x*,
  and on NVIDIA cards *3x* and *4x* (RTX 50; the game gives any card the most it makes). It is no
  longer written at 2x at every start over what you chose in F10. An `options.ini` with
  `frame_generation = on` puts 2x in the game's settings once, where they had it off, then reads
  off.
- The frame-rate cap can be changed in the menu in the game (F10) again: the launcher writes it
  in the game's settings instead of fixing it at every start, and shows whichever was chosen
  last, there or here. Your cap stays what it was: the next start writes it there once. 50 is
  the game at 60 held at 50 until the game is closed.
- *Graphics › In the game (F10)*: the rest of the Picture page of the menu in the game, to set
  before playing: frame generator, texture detail, the game's own render scale, temporal
  anti-aliasing, motion blur with its limit and strength, gamma and sync interval, in English or
  Portuguese. They are the same settings as the menu's, made from the same list: a change here
  or there, the last one is kept. One that a variable fixes for the game says so and is not
  changed; while the game runs they wait. The menu's untested options stay in the menu.
- *Upscaler mode* has *Native (DLAA)*, in the launcher and in F10: DLSS or FSR at the output's
  own size, for the sharpest picture at the highest cost to the card (and memory for targets of
  the output's size). Off unless chosen; not yet played, and not tried on a Series S at 4K.

### Comfort and pads

- With *Symbols in the game* on *Automatic*, a key held down for good (one stuck, or a virtual
  key an RGB or macro program keeps pressed) no longer turns the button prompts back to the
  keyboard's every time the pad is let go: only a key pressed anew does.
- When no frame begins for a while (the game waiting on its own streaming), its watchdog is fed
  for up to two minutes instead of ending the game after 30 seconds. A game that has really
  stopped still ends with its crash screen, half a minute after those two minutes
  (`WHISKEY_STALL_FEED_S`, in seconds; `0` goes back).
- The menu in the game (F10) has *Quit game* at the end of its Picture page: it closes the game
  as closing its window does (suspended as on the console, the shaders made kept). It asks first:
  A or Enter once more quits, any other key keeps playing. What the game has not saved is lost,
  as with the window.
- The mouse pointer hides over the game when a pad button or stick is pressed, as a console
  shows none, and comes back as soon as the mouse moves or a key is pressed
  (`WHISKEY_HIDE_PAD_CURSOR=0` keeps it shown).
- A pad left aside no longer rumbles, and a DualSense's triggers no longer push back, while you
  play on the keyboard and the mouse: the feedback follows the device in use and comes back
  with the pad's next press. *Controller › Vibration › Only on the pad in use* turns it off.
- Under Linux (Proton, Wine), the shader cache no longer keeps every old driver's or Proton's
  set of compiled pipelines: once a run has written its own, the sets of hosts no longer run
  are deleted, all but the most recent other, and the log says how much was freed
  (`WHISKEY_CACHE_PRUNE=0` keeps them). On Windows nothing changes: a new driver already
  replaces its entries in place, and translated shaders cannot be told apart by version.
- *Help › Slow first start* says why the first start after restarting the PC is slower, and
  which two folders of the cache can be excluded from Microsoft Defender's scan if you wish
  (`cache\shaders` and `cache\pipelines`, not the whole cache), with buttons that open the cache
  folder and Windows Security. The launcher adds no exclusion itself.
- *Controller › Accessibility*, both off unless chosen: *Swap A/B and X/Y* (as on a Nintendo
  pad; a PlayStation pad keeps its own buttons), and *Stick response*: *Smooth* eases small moves
  of both sticks in play, *Smooth aim only* of the right stick, for fine aim or hands that shake;
  a full push stays full, and the game's menus, pause and weapon wheel get the sticks as read
  (its map too, but only with mouse and keyboard on; with them off the map's stick may be eased
  as in play).

> Ideas from VODKA's open pull requests, written again for Whiskey. Built and unit-tested; **not
> yet played in the game**.

### The menu in the game (F10)

- In Portuguese as well as English: its pages, every option's name and what it does (the
  untested ones too), the values, when a change takes effect and its messages, in the launcher's
  own words for the options both have. It follows the launcher's language, and its new first
  option, *Language / Idioma*, changes it at once and keeps it in the game's settings, and the
  status lines of DLSS, frame generation, Reflex, sharpening and texture detail are in both too
  (a driver's or Windows' own message after them stays as it came). Not yet seen in the game.

### Pads

- SDL 3.4.22 in the package (was 3.4.20), a bug-fix release that also knows the 8BitDo Ultimate
  2C Wired, and the 8BitDo 2.4G Wireless and the Flydigi Vader 5S Pro over Bluetooth. Not yet
  tried with those pads.

### Shaders and loading

- The layer is built with a newer Rust compiler, and the shader translator has the fixes under
  *Picture*: both are part of what keeps a translation, so the first start after this update
  translates the shaders again, once, and takes long.
- Three more of the translator's in the same translation: a descriptor loaded from an address
  that lanes chose apart after a branch of their own is each lane's, not one for the wave (the
  console reads each lane's; D3D12 leaves one handle for differing lanes undefined); a join that
  every lane reaches by one edge keeps its descriptor one for the wave; and
  `WHISKEY_CLAMP_HDR=1`, off unless asked, now clamps only targets of a narrow float (16-bit and
  R11G11B10), never a 32-bit depth or position. Not run in the game.

## [0.1.0] - 2026-12-15

The first public version of Whiskey: a compatibility layer that runs an Xbox Series title on a
Windows PC from your own copy of the game, and a launcher that sets it up for you.

> **About this release.** The layer brings together fixes from the projects it builds on (VODKA
> and others) with Whiskey's own work. Each change builds and passes its tests; not
> every one has been played through in Whiskey yet. If something looks or runs worse than it
> should, an [issue](https://github.com/marquezinii/whiskey/issues/new/choose) with the support
> bundle from *Help* is the fastest way to a fix.

### Highlights

- **A launcher of its own**: a light native app in English and Brazilian Portuguese, an
  installer that needs no administrator rights, presets picked for your PC, and updates (or a
  step back to any earlier version) with one click.
- **The console's picture first**: on a PC with room to spare, the Quality preset renders at the
  size the game itself uses on the console before upscaling.
- **Shorter starts**: after the first start, the game waits only for the shaders you play with,
  and an update that leaves the shader translator alone keeps every translation.
- **A live performance panel** (F9), made to be left on while you play.
- **PlayStation pads read directly**, with the game's own adaptive trigger effects.
- **Mods installed with one click** and kept up to date from their authors' own releases.

### The launcher

- Pages for Home, Graphics, Game, Controller, Mods, Saves, System and Help, in a warm, clear
  look: grouped settings, readable hints and Windows 11's own font where it is there. Every
  option is changed with a click and saved at once.
- Presets (Light, Balanced, Quality) picked from your graphics card and memory, and chosen at
  any time. A first start on a Quality PC renders at the console's two thirds of the output each
  way, where the layer's own default is half; an existing settings file is left as it is.
- The game's own picture settings without opening it: upscaler, its mode, sharpening, Reflex.
- DLSS, Streamline and FSR downloaded from NVIDIA's and AMD's own repositories, at fixed
  versions; on NVIDIA cards, the one driver setting the game needs, written for you.
- Launch options: game priority, what the launcher does once the game starts, more arguments
  for the game, and a desktop shortcut that plays without the window.
- Saves: bring them from another launcher, or everything from an earlier Whiskey or Yotikz
  install; back them up with one click.
- The time you played, a check of the install, the driver's version with where to get the
  newest, and a support bundle without your name.

### Mods

- Mods load with the game from the `mods` folder (`.dll`, and `.asi` through ViceHook), with one
  switch to play without them.
- Kerosene, Menyoo DX12, Leonida Undead, Spotify Radio and SumoNoir Achievements install with one
  click from their authors' own releases, are checked against GitHub's SHA-256 before they are
  used, and keep themselves up to date. A setting you changed stays at an update.
- AmericasM, Leonida Patrol and BBC Mods bring installers of their own: the launcher opens their
  pages.

### Pads

- DualSense, DualSense Edge and DualShock 4 read directly, by cable or Bluetooth: the game's own
  PS5 trigger effects on the adaptive triggers (strong, medium or weak), the light bar, the PS5's
  rumble, haptics and the touchpad.
- PlayStation symbols on the game's button prompts, following the pad last used.

### In the game

- **F9, the performance panel:** compact (frame rate and frame time, a graph against the game's
  pace with hitches in amber, 1% and 0.1% lows, gauges for the GPU, CPU, video memory and RAM,
  and the shaders still compiling), then detailed (the whole run's figures, the longest frame,
  the pipelines, the video memory by what holds it), then hidden.
- **F10, the settings menu,** and the shaders' progress, in Whiskey's own look and in Windows'
  own font.

### Shaders and loading

- Later starts wait only for the pipelines you have played with; the rest compile beside the
  game on a quarter of the processor, below normal priority. The first start still prepares
  everything. `WHISKEY_SHADER_WAIT=all` waits for everything every time, as before.
- An update that does not change the shader translator keeps every translation; comments and
  layout in its sources no longer count.
- A full drive or a damaged cache entry no longer costs a shader's draws: a translation that
  cannot be saved is used all the same, and every entry is checked by its hash.
- A start lists the compiled pipelines once instead of asking for each, and two versions run in
  turn keep their pipeline names apart.
- A pipeline list cut short by a closed game no longer loses the pipeline after it.

### Picture

- VSync for screens of a fixed rate, and a frame-rate cap just under the screen's own for G-Sync
  and FreeSync.
- Texture sharpness under DLSS and FSR, forced anisotropic filtering (2x to 16x), and a choice of
  DLSS model.
- No more black or flashing objects on NVIDIA cards.
- Reflections no longer resolve in 4x4 squares at some render widths.
- Shadow acne gone where the game draws 16-bit depth.
- The distant towers' lit windows stop flickering.
- Textures placed where another of the same shape was show themselves, not black squares.
- At a native 4K picture, the bottom of the screen gets the current frame's indirect light.
- BC7 textures from the game's compressed packs decode as the console's do.
- Buffer views the game reads early in its data no longer come out empty.
- FSR starts its history again after a frame it missed, instead of blending old pictures.

### Stability

- A graphics driver that stops answering is noticed and reported instead of freezing the game,
  and no pipeline is compiled again for a lost device.
- Ray tracing: builds never write past the memory the game gave them (NVIDIA's Xid 13 and 109),
  bad index data no longer points them outside it, updates run only on structures built the same
  way, and work on one queue waits for structures built on the other.
- Fixes to the game's memory, its range allocator, its async calls and its texture streaming,
  which hung or crashed in long sessions; the game keeps running without an audio output.
- Saves survive torn writes, held files, full drives and resized blocks.
- The picture comes back when the game makes its window again, Alt+Enter is handled by Whiskey
  alone, and the 1 ms timers survive a system that refuses part of the power settings.
- A crash in the pipeline driver on NVIDIA when two threads bound a new pipeline at once.
- Leaks fixed: copies of textures the game reads, the list of shader-visible heaps, staging slots
  of finished threads, views without a resource in long play.

### Speed

- Less waiting in busy scenes: fewer locks and copies on the threads that record and submit the
  game's work, descriptor slots found 64 at a time, barriers made without allocating, and the
  game's memory changes checked only against the views they touch.
- On processors without AMD's instructions (Intel), the console's wait and bit instructions run
  natively.
- Audio decoding takes less of the processor.

### When something goes wrong

- A crash report now says what the layer was doing: the frame, the pipelines being made and the
  video memory at that moment.
- Every run leaves one line in `runs.log` (beside the saves): its frames, mean rate, 1% and 0.1%
  lows, longest frame and hitches, with the version, so two versions can be compared on the
  same PC.
- Every stop of 250 ms or more is logged with its cause (`hitch:` lines in `logs\play.log`).
