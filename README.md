<p align="center">
  <img src=".github/assets/banner.png" alt="Whiskey" width="720">
</p>

<p align="center">
  <a href="https://github.com/marquezinii/whiskey/releases/latest"><b>Download</b></a>
  ·
  <a href="README.pt-BR.md">Português</a>
  ·
  <a href="#for-weaker-pcs">Weaker PCs</a>
  ·
  <a href="CONTRIBUTING.md">Contribute</a>
  ·
  <a href="CREDITS.md">Credits</a>
</p>

Whiskey runs an Xbox Series title on a Windows PC, from a copy of the game you own. It is a
compatibility layer and a launcher of its own, made to be comfortable: one installer, a light
native app in English and Portuguese, settings picked for your PC, your pad as it is, and
everything kept up to date for you.

**This repository contains no game files, code or assets.** You need your own copy of the
game. Whiskey is not affiliated with or endorsed by the game's developer or publisher, nor by
Microsoft, Sony, NVIDIA, AMD or Intel.

<p align="center">
  <img src=".github/assets/launcher-home.png" alt="Whiskey's launcher" width="820">
</p>

## Install

1. Download `Whiskey-Setup-<version>.exe` from the
   [latest release](https://github.com/marquezinii/whiskey/releases/latest) and run it. It
   needs no administrator rights. Pick a folder on an SSD with about 10 GB free for the caches.
2. Start Whiskey. It finds your game, reads your PC and picks a preset, offers to download
   DLSS, Streamline and FSR from NVIDIA's and AMD's own repositories, and, on an NVIDIA card,
   to write the one driver setting the game needs.
3. Press **PLAY**.

The first start prepares the game's shaders before the menu takes input, which can take 15 to
30 minutes; the progress shows at the top of the screen. Later starts take under a minute.

Prefer no installer? `whiskey-v<version>-windows-x64.zip` from the same release unpacks
anywhere; start `Whiskey.exe`. Coming from another launcher? Whiskey brings your saves, and
everything from an earlier Whiskey or Yotikz install (options, saves, caches).

Windows may warn about an app it has not seen before: the files are not signed with a paid
certificate. Each release lists the SHA-256 of its files so you can check what you downloaded.

## The launcher

A native Windows app: no web view, no background service, nothing running while you play but
the game.

- **Home:** PLAY, the quick options under it (size, frame rate, display, preset), how long you
  have played, and a card that says what this PC still needs.
- **Graphics:** presets for your PC (Light, Balanced, Quality) at any time; output size
  including ultrawide; full screen or window; frame-rate cap; VSync; a cap for G-Sync and
  FreeSync screens; upscaler, mode and sharpening; frame generation; Reflex; DLSS's model; ray
  tracing; texture budget; texture sharpness and anisotropic filtering; shader math; game
  priority; the performance panel.
- **Game:** intro video, what the launcher does once the game starts, a desktop shortcut that
  plays without the window (`Whiskey.exe --play`), the game's folder, add-ons you own, mouse
  and keyboard with their bindings.
- **Controller:** the pads connected now, the button symbols the game shows (Xbox or
  PlayStation), and a DualSense's adaptive triggers, their strength, haptics and touchpad.
- **Mods:** Kerosene, Menyoo DX12, Leonida Undead, Spotify Radio and SumoNoir Achievements
  installed with one click and kept up to date by the launcher, each from its author's own
  releases; your settings stay at an update. One switch plays without them.
- **Saves:** bring saves from another launcher or everything from an earlier install; back
  them up with one click.
- **System:** your graphics card and its driver, a check of the install, the libraries,
  Whiskey's own versions (update, or go back to any earlier one), language, background
  picture, logs, caches.
- **Help:** report a problem, the community, and a support bundle (your log and options in one
  zip, without your name).

In the game: **F10** opens its settings and **F9** the performance panel.

## Pads

- **Xbox pads** work as they are, trigger rumble included.
- **DualSense, DualSense Edge and DualShock 4** are read directly, by cable or Bluetooth, with
  no other program: the game's own PS5 trigger effects on the adaptive triggers, the light
  bar, the PS5's rumble, haptics on the pad's actuators (by USB), the touchpad, and
  PlayStation symbols on the game's button prompts. Close Steam Input and DS4Windows for the
  game, or they hide the pad from it.
- **Mouse and keyboard** play as a pad with a 1:1 aim; the bindings are in `bindings.ini`.

## Smooth, and light on your PC

- **No freeze when a new scene appears:** the pipelines each run draws with are remembered
  and prepared while the menu shows; the package carries the lists of its test runs, so the
  first start benefits too.
- **Memory kept in check:** on a card with less than 10 GB the game's texture budget is set
  to stay under the card's own, and frame generation lets its memory go when turned off.
- **AMD cards:** shaders made the way AMD's driver takes them; a pipeline the driver's
  compiler crashes on is left out at the next start, which the launcher does by itself.
- **Every stop of 250 ms or more is logged with its cause** (`hitch:` lines in
  `logs\play.log`), so what is left can be found and fixed.
- **G-Sync and FreeSync:** the layer presents the way a variable-rate screen needs, and can
  hold the frame rate just under the screen's own.

## For weaker PCs

The **Light** preset sets most of this for you. What frees the most with the least change to
the picture, tried on an RTX 4060 8 GB:

| Where | Setting | What it does |
| --- | --- | --- |
| Graphics | Console: Series S | less memory for everything |
| Graphics | Frame-rate cap: 30 | the game's own rate; steadier than chasing 60 |
| Graphics | Output size: 1664x936 or 1280x720 | less work for the card, a softer picture |
| Graphics | Texture budget: 2500 MB | keeps a 6 to 8 GB card under its budget |
| Graphics | Frame generation: off under 30 fps | under that, generated pictures smear edges and cost the processor |
| Graphics | Upscaler mode: performance | ultra performance is softer still |
| Graphics | Fast shader math: on | less work for the card in the heaviest draws |
| F10, Untested | Small object cull size: 2 (4 on a slow processor) | small far objects are not drawn |
| F10, Untested | Particle shadows: off | hardly visible |

If the game is slow while the graphics card is far from busy (the F9 panel, or `card about N%
busy` in `logs\play.log`), the processor is the limit: close other programs, keep the 30 cap
and frame generation off, and try *Game priority: High*.

## Requirements

- Windows 10 or 11, 64-bit.
- A processor with AVX2 (most from 2013 on); the launcher checks it.
- A DirectX 12 graphics card with 8 GB of memory or more; DLSS and its frame generation need
  an NVIDIA RTX card (frame generation an RTX 40 or 50), FSR works on any. Keep the driver up
  to date: *System* shows its version and where to get the newest.
- 16 GB of RAM. Close other programs while you play: the game uses 6 to 8 GB.
- Your own copy of the game.

## Beside `Whiskey.exe`

| | |
| --- | --- |
| `options.ini` | what the launcher starts the game with, every option explained in it |
| `bindings.ini` | the mouse and keyboard bindings |
| `logs\play.log` | the last run's log |
| `data\` | your saves and the game's settings |
| `cache\` | translated shaders, compiled pipelines and decompressed game data |
| `mods\` | the mods |

## Building

Windows 10/11 x64, Rust (the version `rust-toolchain.toml` pins), the MSVC C++ build tools,
and `dxc` (the one `DXC` names, else the newest of the Windows Kits), which compiles the
replacement shaders in `shaders/replace`.

```powershell
cargo build --release -p whiskey -p whiskey-launcher
cargo test -p whiskey-launcher -p whiskey-core
scripts\release.ps1    # dist\: the package and, with NSIS installed, the installer
```

Work happens on the `dev` branch; a merge into `main` that raises the version publishes the
release by itself. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest, [AGENTS.md](AGENTS.md)
what AI agents must follow, and [GOVERNANCE.md](GOVERNANCE.md) how the project is run.
Contributions made with AI are welcome when they say so.

## Community

- [Issues](https://github.com/marquezinii/whiskey/issues/new/choose) for crashes, graphics
  faults and slow scenes.
- [Discussions](https://github.com/marquezinii/whiskey/discussions) for ideas, questions and
  how a release runs on your PC.
- [SECURITY.md](SECURITY.md) for anything that should not be public yet.

## Credits and licence

Whiskey stands on other people's work: its layer comes from Yotikz by yotikz_0, built on larp,
a modified [VIctory](https://github.com/Marvisak/VIctory), with parts from Darner, VODKA and
larp. [CREDITS.md](CREDITS.md) names everyone, and
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) the files the package carries that are not
Whiskey's.

GPL-3.0-or-later. See [LICENSE](LICENSE).
