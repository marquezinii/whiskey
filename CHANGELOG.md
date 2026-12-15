# Changelog

What changed in each version, for players. A merge into `main` that raises the version
publishes that version's section as the release's notes.

## [Unreleased]

## [0.1.0] - 2026-12-15

The first version of Whiskey.

### The launcher

- A launcher of its own: a light native app, in English and Brazilian Portuguese, with pages
  for Graphics, Game, Controller, Mods, Saves, System and Help. Every option is changed with a
  click and saved at once.
- An installer (`Whiskey-Setup-0.1.0.exe`) that needs no administrator rights, in English and
  Portuguese.
- Presets (Light, Balanced, Quality) picked for your PC and chosen at any time.
- The game's own picture settings without opening the game: upscaler, its mode, sharpening
  and Reflex.
- Launch options: game priority, what the launcher does once the game starts, more arguments
  for the game, and a desktop shortcut that plays without the window.
- Whiskey updates itself, and any earlier version can be put back: System, Versions.
- Saves: a backup with one click; installs of Yotikz are found as earlier installs, with their
  options, saves and caches.
- The time you played, a support bundle without your name, and the driver's version with
  where to get the newest.

### Mods

- Mods loaded with the game from the `mods` folder beside the launcher (`.dll`, and `.asi`
  through ViceHook), with one switch to play without them.
- Installed with one click from their authors' own releases, and kept up to date by
  themselves: Kerosene, Menyoo DX12 (its trainer), Leonida Undead, Spotify Radio (Kerosene is
  installed with it) and SumoNoir Achievements. A setting you changed stays at an update.
- AmericasM, Leonida Patrol and BBC Mods bring installers of their own: the launcher opens
  their pages.

### Pads

- DualSense, DualSense Edge and DualShock 4 read directly, by cable or Bluetooth: the game's
  own PS5 trigger effects on the adaptive triggers (strong, medium or weak), the light bar,
  the PS5's rumble, haptics, the touchpad.
- PlayStation symbols on the game's button prompts, following the pad last used.
- The Controller page lists the pads connected now.

### In the game

- Whiskey's own look for the panels over the game, the settings menu (F10), the shaders'
  progress and the performance panel: its warm dark ground, its white, its mark and name, and
  text in Windows' own font (Segoe UI) in place of a hand-drawn one.

### Picture and speed

- VSync, for screens of a fixed rate.
- A frame-rate cap just under the screen's own rate, for G-Sync and FreeSync screens.
- Texture sharpness under DLSS and FSR, and forced anisotropic filtering (2x to 16x).
- DLSS's model can be chosen (K or M).
- For busy scenes on 6- and 8-core processors: the game's recording threads can be given a
  higher priority and a count that follows the processor (`options.ini`).

Everything new is off until you turn it on: a start with the defaults draws as before.
