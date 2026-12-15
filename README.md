<p align="center">
  <img src=".github/assets/banner.png" alt="Whiskey" width="720">
</p>

<p align="center">
  <a href="https://github.com/marquezinii/whiskey/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/marquezinii/whiskey?label=release&color=e8a03c"></a>
  <a href="https://github.com/marquezinii/whiskey/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/marquezinii/whiskey/total?color=e8a03c"></a>
  <a href="https://github.com/marquezinii/whiskey/actions/workflows/ci.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/marquezinii/whiskey/ci.yml?branch=dev&label=build"></a>
  <a href="LICENSE"><img alt="Licence: GPL-3.0-or-later" src="https://img.shields.io/badge/licence-GPL--3.0--or--later-informational"></a>
  <img alt="Windows 10 and 11, 64-bit" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-informational">
</p>

<p align="center">
  <a href="https://github.com/marquezinii/whiskey/releases/latest"><b>Download</b></a>
  ·
  <a href="README.pt-BR.md">Português</a>
  ·
  <a href="#quick-start">Quick start</a>
  ·
  <a href="#troubleshooting">Troubleshooting</a>
  ·
  <a href="CONTRIBUTING.md">Contribute</a>
  ·
  <a href="CREDITS.md">Credits</a>
</p>

**Whiskey runs an Xbox Series title on a Windows PC, from a copy of the game you own.** It is a
compatibility layer that brings the console's graphics, audio, input and storage to Windows,
and a launcher of its own that sets everything up for you: one installer, a light native app in
English and Portuguese, settings picked for your PC, your pad as it is, and updates that arrive
by themselves.

> [!IMPORTANT]
> **This repository contains no game files, code or assets, and never will.** You need your
> own copy of the game. Whiskey is an independent project, not affiliated with or endorsed by
> the game's developer or publisher, nor by Microsoft, Sony, NVIDIA, AMD or Intel.

<p align="center">
  <img src=".github/assets/launcher-home.png" alt="Whiskey's launcher" width="820">
</p>

## Contents

- [Highlights](#highlights)
- [Quick start](#quick-start)
- [Requirements](#requirements)
- [The launcher](#the-launcher)
- [In the game](#in-the-game)
- [Pads](#pads)
- [Shaders and loading](#shaders-and-loading)
- [Presets and weaker PCs](#presets-and-weaker-pcs)
- [Files and folders](#files-and-folders)
- [Troubleshooting](#troubleshooting)
- [Privacy and network](#privacy-and-network)
- [Building from source](#building-from-source)
- [Project](#project)
- [Credits and licence](#credits-and-licence)

## Highlights

- **The console's picture first.** Fidelity comes before frame rate: the Quality preset renders
  at the size the game itself uses on the console, and anything that costs detail is a choice
  you make, not a silent default.
- **DLSS, FSR and frame generation**, Reflex, VSync and a cap made for G-Sync and FreeSync
  screens. DLSS, Streamline and FSR come from NVIDIA's and AMD's own repositories.
- **Short starts after the first.** Translated shaders and compiled pipelines are kept, and a
  later start waits only for the ones you play with. An update that leaves the shader
  translator alone keeps every translation.
- **A live performance panel (F9):** frame rate and frame time, a graph against the game's
  pace, 1% and 0.1% lows, and gauges for the GPU, CPU, video memory and RAM.
- **DualSense, DualSense Edge and DualShock 4** read directly, with the game's own adaptive
  trigger effects, light bar, rumble, haptics and PlayStation button prompts.
- **Mods installed with one click** from their authors' own releases, checked against GitHub's
  checksums and kept up to date.
- **Crash reports that help.** A crash records what the layer was doing, and every run leaves a
  one-line summary of its frame times, so two versions can be compared on the same PC.
- **Light by design.** The launcher is a native Windows app with no web view and no background
  service; nothing of it runs while you play.

## Quick start

1. Download **`Whiskey-Setup-<version>.exe`** from the
   [latest release](https://github.com/marquezinii/whiskey/releases/latest) and run it. It needs
   no administrator rights. Pick a folder on an SSD with about 10 GB free for the caches.
2. Start **Whiskey**. It finds your game, reads your PC and picks a preset, offers to download
   DLSS, Streamline and FSR, and, on an NVIDIA card, to write the one driver setting the game
   needs.
3. Press **PLAY**.

The **first start** prepares the game's shaders before the menu takes input, which takes 15 to
30 minutes; the progress shows at the top of the screen. **Later starts** take under a minute.

<details>
<summary>Other ways to install</summary>

- **No installer:** `whiskey-v<version>-windows-x64.zip` from the same release unpacks
  anywhere; start `Whiskey.exe`.
- **Coming from another launcher or an earlier install:** *Saves* brings your saves from
  another launcher, or everything from an earlier Whiskey or Yotikz install (options, saves,
  bindings, libraries and caches).
- **Checking a download:** each release lists the SHA-256 of its files, with a `.sha256` file
  beside each.

</details>

## Requirements

| | Minimum | Recommended |
| --- | --- | --- |
| System | Windows 10, 64-bit | Windows 11 |
| Processor | x86-64 with AVX2 (most from 2013 on) | more cores help in busy scenes |
| Graphics | DirectX 12, 8 GB of video memory | 12 GB or more; an NVIDIA RTX card for DLSS (RTX 40 or 50 for its frame generation) |
| Memory | 16 GB | 32 GB |
| Storage | SSD, about 10 GB free for the caches | NVMe SSD |
| Game | your own copy | |

The launcher checks the processor and the graphics driver; *System* shows the driver's version
and where to get the newest. Close other programs while you play: the game alone uses 6 to 8 GB
of memory.

## The launcher

A native Windows app: no web view, no background service, nothing running while you play but
the game.

| Page | What it holds |
| --- | --- |
| **Home** | PLAY, the quick options under it (size, frame rate, display, preset), how long you have played, and what this PC still needs |
| **Graphics** | Presets for your PC; output size (ultrawide too); full screen or window; frame-rate cap; VSync; a cap for G-Sync and FreeSync; upscaler, its mode and sharpening; frame generation; Reflex; DLSS's model; ray tracing; texture budget, sharpness and anisotropic filtering; shader math; game priority; the performance panel |
| **Game** | Intro video, what the launcher does once the game starts, a desktop shortcut that plays without the window (`Whiskey.exe --play`), the game's folder, add-ons you own, mouse and keyboard with their bindings |
| **Controller** | The pads connected now, the button symbols the game shows (Xbox or PlayStation), a DualSense's adaptive triggers, their strength, haptics and touchpad |
| **Mods** | Kerosene, Menyoo DX12, Leonida Undead, Spotify Radio and SumoNoir Achievements installed with one click and kept up to date; the pages of mods that bring installers of their own; one switch to play without any |
| **Saves** | Bring saves from another launcher, or everything from an earlier install; back them up with one click |
| **System** | Your graphics card and driver, a check of the install, the libraries, Whiskey's own versions (update, or go back to any earlier one), language, background picture, logs and caches |
| **Help** | Report a problem, the community, and a support bundle (your last log, options and PC's parts in one zip, without your name) |

## In the game

| Key | What it does |
| --- | --- |
| **F9** | The performance panel: compact, then detailed, then hidden |
| **F10** | Whiskey's settings menu over the game |
| **Alt+Enter** | Full screen or window |

The **compact** performance panel is made to be left on while you play: the frame rate and
frame time, a graph of the last frames against a dashed line at the game's pace (hitches in
amber), the slowest 1% and 0.1% of the last minute, and gauges for the GPU, the processor, the
video memory and the PC's memory. The **detailed** one adds the whole run's figures, the longest
frame, the pipelines made and the video memory by what holds it.

## Pads

- **Xbox pads** work as they are, trigger rumble included.
- **DualSense, DualSense Edge and DualShock 4** are read directly, by cable or Bluetooth, with no
  other program: the game's own PS5 trigger effects on the adaptive triggers, the light bar, the
  PS5's rumble, haptics on the pad's actuators (by USB), the touchpad, and PlayStation symbols on
  the game's button prompts.
- **Mouse and keyboard** play as a pad with a 1:1 aim; the bindings are in `bindings.ini`.

## Shaders and loading

The game creates some 100,000 pipelines while it loads. Each needs its shaders translated from
the console's code and then compiled by your graphics driver; done during play, that would be a
pause at every new scene. Whiskey does the work ahead and keeps it:

- **First start:** everything is prepared while the menu shows, with its progress at the top.
- **Later starts:** only the pipelines you have played with are waited for; the rest compile
  beside the game, on a quarter of the processor, below normal priority.
- **Updates:** a new Whiskey that leaves the shader translator alone keeps every translation,
  and only pipelines whose code really changed are compiled again. A new graphics driver
  compiles again what it no longer accepts.
- **A full drive** no longer costs draws: a translation that cannot be saved is still used.

How it works, and every case a player meets: [docs/shader-pipeline-cache.md](docs/shader-pipeline-cache.md).
Deleting the `cache` folder is always safe: the next start is a first start again.

## Presets and weaker PCs

The launcher picks a preset from your graphics card and memory, and you can change it at any
time:

| Preset | For | What the game sees |
| --- | --- | --- |
| **Quality** | more than 9 GB of video memory and 20 GB of RAM | a Series X, at its own size and settings, rendered at the console's size before upscaling |
| **Like the Series S** | more than 9 GB of video memory with 16 GB of RAM | a Series S at 1920x1080 and 30 fps, drawn as that console draws it: its textures, shadows and mirrors, rendered at its size before upscaling |
| **Balanced** | 8 GB cards with 16 GB of RAM or more | a Series S at 1920x1080 and 30 fps, with lower textures, shadows and mirrors |
| **Light** | under 7 GB of video memory or 15 GB of RAM | a Series S at 1664x936 and 30 fps, with faster shader math |

What frees the most with the least change to the picture, tried on an RTX 4060 8 GB:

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

If the game is slow while the graphics card is far from busy (the F9 panel's GPU gauge), the
processor is the limit: close other programs, keep the 30 cap and frame generation off, and try
*Game priority: High*.

## Files and folders

Beside `Whiskey.exe`:

| | |
| --- | --- |
| `options.ini` | what the launcher starts the game with, every option explained in it |
| `bindings.ini` | the mouse and keyboard bindings |
| `logs\play.log` | the last run's log; every stop of 250 ms or more is a `hitch:` line with its cause |
| `data\` | your saves and the game's settings; beside them, `crashes.log` (what happened at a crash, with the layer's state at that moment) and `runs.log` (one line per run: frames, mean rate, 1% and 0.1% lows, longest frame, hitches) |
| `cache\` | translated shaders, compiled pipelines and decompressed game data |
| `mods\` | the mods |

## Troubleshooting

<details>
<summary><b>The first start takes a long time</b></summary>

That is the shaders being prepared, once; the progress shows at the top of the screen. Keep the
game and Whiskey on an SSD. Later starts take under a minute.
</details>

<details>
<summary><b>My DualSense or DualShock is not seen</b></summary>

Close Steam Input and DS4Windows: they take the pad and hide it from the game. The *Controller*
page lists the pads Whiskey sees.
</details>

<details>
<summary><b>Textures look soft, or the game is slow</b></summary>

Open the F9 panel. If **VRAM** is near its budget, lower the texture budget or pick a lighter
preset; if **GPU** is high, lower the output size or the upscaler mode; if **GPU** is low while
the frame rate is low, the processor is the limit (see
[Presets and weaker PCs](#presets-and-weaker-pcs)).
</details>

<details>
<summary><b>The game crashed</b></summary>

*Help*, *Support bundle* puts your last log, options and PC's parts in one zip, without your
name. Attach it to an [issue](https://github.com/marquezinii/whiskey/issues/new/choose) with
what you were doing, and `crashes.log` from the `data` folder if there is one.
</details>

<details>
<summary><b>Windows warns about the installer</b></summary>

The files are not signed with a paid certificate, so Windows has not seen them before. Check the
SHA-256 the release lists, then choose *More info*, *Run anyway*.
</details>

## Privacy and network

Whiskey sends nothing about you anywhere: there is no telemetry and no account. The launcher
connects only to:

- **GitHub**, for Whiskey's own releases (updates and earlier versions) and for the releases of
  the mods you install, each checked against its SHA-256 before it is used;
- **NVIDIA's and AMD's repositories on GitHub**, for DLSS, Streamline and FSR at fixed versions,
  when you ask for them.

*System*, *Look for updates at the start* turns the checks for updates off.

## Building from source

Windows 10/11 x64, Rust (the version `rust-toolchain.toml` pins), the MSVC C++ build tools, and
`dxc` (the one `DXC` names, else the newest of the Windows Kits), which compiles the replacement
shaders in `shaders/replace`.

```powershell
cargo build --release -p whiskey -p whiskey-launcher
cargo test -p whiskey-launcher -p whiskey-core
scripts\release.ps1    # dist\: the package and, with NSIS installed, the installer
```

```
apps/whiskey      the layer's program
apps/launcher     Whiskey.exe, the launcher: a native Win32 app drawn by its own canvas
crates/whiskey-*  the layer: core, pe, loader, hle (the console's APIs), gpu (D3D12),
                  shader (the translator), formats, pipeline, game, tracy
shaders/replace   replacement shaders
pipeline-lists    pipeline keys carried in the package (no game data)
installer         the NSIS installer
docs              how parts of the layer work
```

## Project

- **Work happens on `dev`.** A merge into `main` that raises the version publishes the release
  by itself, with its section of [CHANGELOG.md](CHANGELOG.md) as notes.
- [CONTRIBUTING.md](CONTRIBUTING.md) says how to help, [GOVERNANCE.md](GOVERNANCE.md) who
  decides what, and [AGENTS.md](AGENTS.md) what AI agents must follow. Contributions made with
  AI are welcome when they say so.
- [Issues](https://github.com/marquezinii/whiskey/issues/new/choose) for crashes, graphics faults
  and slow scenes; [Discussions](https://github.com/marquezinii/whiskey/discussions) for ideas,
  questions and how a release runs on your PC; [SECURITY.md](SECURITY.md) for anything that
  should not be public yet.

## Credits and licence

Whiskey stands on other people's work: its layer comes from Yotikz by yotikz_0, built on larp, a
modified [VIctory](https://github.com/Marvisak/VIctory), with fixes from VODKA, larp's forks and
others. [CREDITS.md](CREDITS.md) names everyone, and
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) the files the package carries that are not
Whiskey's.

Whiskey is free software under the **GNU General Public License, version 3 or later**. See
[LICENSE](LICENSE).
