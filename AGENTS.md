# AGENTS.md

For AI coding agents (and the people driving them) working in this repository. Humans:
[CONTRIBUTING.md](CONTRIBUTING.md) is your page; this one adds what an agent needs spelled out.

## What this is

Whiskey runs one Xbox Series title on a Windows PC from the user's own copy of the game: a
compatibility layer (a Rust workspace) and its launcher. GPL-3.0-or-later. No game file, code
or asset is in the repository, and none may ever be.

```
apps/whiskey      the layer's program (run, inspect, translate, nvprofile)
apps/launcher     Whiskey.exe: a native Win32 app, no web view, drawn by its own canvas
crates/whiskey-*  core, pe, loader (title image, hooks), hle (the console's APIs: input,
                  audio, storage, saves), gpu (D3D12), shader (translator), formats,
                  pipeline, game (what is specific to the title), tracy
shaders/replace   replacement shaders, compiled by the layer's build (needs dxc)
pipeline-lists    pipeline keys carried in the package (no game data)
installer         the NSIS installer
scripts           package.ps1, redist.ps1, release.ps1
```

## Hard rules

1. **Nothing from the game.** Do not add, generate, paste, decompile or summarise game files,
   game code, shader dumps or disassembly. Do not read the user's game folder beyond what a
   task needs (the launcher only looks for the game's program and its manifest). `.gitignore`
   lists the file types that must never be committed; `.whiskey-root` marks the tree so tools
   refuse to write game-derived output inside it.
2. **Say that you are an AI.** Every pull request states which tool and model produced which
   part (the template has the section). Commits carry a `Co-Authored-By:` trailer naming the
   tool. Never present generated analysis or measurements as a person's own.
3. **Never invent results.** No made-up frame rates, no "tested in game" unless a person ran
   it and told you so. Write what was run and what was not, plainly, in the pull request.
4. **Defaults change only for the better, for everyone.** A fix, or a gain that costs no
   player anything ([When goals pull apart](#when-goals-pull-apart)), ships on, with a switch
   (`WHISKEY_*`) to go back where it could surprise someone. A change that trades one group of
   players against another, or detail for speed, ships as a switch (and a key of
   `options.ini` when the launcher sets it) that is off until asked for.
5. **Licences.** Take code only from GPL-3.0-compatible sources; put the origin (project,
   commit, licence) at the top of a ported file, keep the notes it carried, and name the
   project in `CREDITS.md`. GPL-2.0-only code is read, never copied.
6. **Hooks into the title are guarded.** Anything that patches the title checks the build
   (its hash) or the bytes it replaces first, and leaves another build alone.
7. **Work on `dev`.** Branch from `dev`, open pull requests against `dev`. Do not push to
   `main`, tag, or publish a release: a merge into `main` that raises the version publishes
   by itself. Do not bump the version unless asked.
8. **Do not weaken checks.** Downloads stay verified (SHA-256, the project's own release
   addresses, allow-listed repositories). Do not skip hooks, tests or CI to make something pass.

## Building and checking

Windows 10/11 x64, the Rust version `rust-toolchain.toml` pins, the MSVC C++ build tools, and
`dxc` (the one `DXC` names, else the newest in the Windows Kits).

```powershell
cargo build --release -p whiskey -p whiskey-launcher
cargo test -p whiskey-launcher -p whiskey-core       # need no graphics card
cargo test --release -p whiskey-gpu <test names>     # that crate's pure tests, by name
target\release\whiskey-launcher.exe --screenshot <page> shot.bmp [width height]
scripts\release.ps1                                  # dist\: the package and the installer
```

Pages for `--screenshot`: `home`, `graphics`, `game`, `controller`, `mods`, `saves`, `system`,
`help`, `welcome`. Look at the picture after any change to `apps/launcher/src/ui.rs`, in both
languages.

You cannot run the game. Say so: "builds, unit tests pass, not run in the game" is the honest
state of most layer changes, and the reviewer needs to know it.

## Style

- Edition 2024. The workspace denies `unsafe_op_in_unsafe_fn` and `unused_must_use`. Every
  `unsafe` block has a `// SAFETY:` line saying why it holds.
- Comments are plain prose that says **why**, in the voice the code already has; no banners,
  no restating the code. Doc comments on every module (`//!`) say what it is for.
- The launcher has no GUI library and no web view by choice: it must start at once and idle
  at nothing. New dependencies need a reason in the pull request; prefer Windows' own APIs
  (`windows-sys`) and the small helpers already there (`json.rs`, `canvas.rs`).
- Every text the launcher shows is written in both languages where it is used:
  `tr("English", "Português")`.
- An option the launcher sets: a field of `Options`, its key in the template with what it
  does, its parsing and writing, its row in `ui.rs`, its step in `main.rs`, the switch in
  `play.rs`, and tests (the "every row cycles" test lists it).
- Tests are named as sentences (`a_package_takes_the_place_of_this_version`), and pure logic
  gets them.

## When goals pull apart

In this order: the picture and the world as the console has them, then running correctly, then
even frame times, then using less of the PC, then the frame rate. A gain in frame rate that costs
detail the console shows is no gain unless the player chooses it (a preset, an option). What the
layer does that is less than the console's, it says, in a comment and where the player can see it.

## Where things are decided

`GOVERNANCE.md` says who decides what. When a task is unclear, a choice trades one group of
players against another, or a rule here seems to stand in the way, stop and ask the person
you are working for rather than guessing.
