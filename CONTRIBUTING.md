# Contributing to Whiskey

Thank you for helping. Whiskey is made for the PC people actually have (an 8 GB graphics card,
16 GB of RAM, a 6-core CPU), so tests and measurements from such PCs are worth as much as code.

Em português: issues, discussões e pull requests podem ser escritos em português ou inglês. O
código e os comentários ficam em inglês.

## Ways to help

| You want to | Go to |
| --- | --- |
| Report a crash, a graphics fault or a slow scene | [Issues](https://github.com/marquezinii/whiskey/issues/new/choose): pick the template that fits |
| Suggest an improvement | [Discussions, *Ideas*](https://github.com/marquezinii/whiskey/discussions/categories/ideas) |
| Say how a release runs on your PC | [Discussions, *Build feedback*](https://github.com/marquezinii/whiskey/discussions/categories/build-feedback) |
| Ask how to install or set something up | [Discussions, *Q&A*](https://github.com/marquezinii/whiskey/discussions/categories/q-a) |
| Change the code or the documentation | A pull request (below) |

## Never post

- **Anything from the game:** no files, code, shader dumps or disassembly.
- **Gameplay or cutscene videos.**
- **Where to get games:** don't ask for or share links or sources.
- **Private information:** the launcher's *Help*, *Support bundle* packs your log and options
  with your Windows user name and PC name taken out; attach that rather than raw files.

## Reporting a problem

1. Try the latest release (the launcher updates itself: *System*, *Versions*).
2. Search the open and closed issues. If yours is there, add your log and hardware to it.
3. Otherwise open one issue per problem with the template that fits, and attach the support
   bundle (*Help*, *Support bundle*), or `logs\play.log` from the Whiskey folder with your
   graphics card and its video memory, your RAM, your CPU and the release.

## Branches and releases

- **`dev`** is where work lands. Open pull requests against `dev`.
- **`main`** is what players get. A maintainer merges `dev` into `main` when it is ready; if
  that merge raises the version in `Cargo.toml`, GitHub builds and publishes the release by
  itself (the installer and the package, with that version's section of `CHANGELOG.md` as its
  notes). Nothing is released by hand.
- Versions are `MAJOR.MINOR.PATCH`. A test version carries a suffix (`0.3.0-beta.1`) and is
  published as a pre-release, which the launcher offers only under *Other versions*.

## Sending a pull request

1. Make one change per pull request, on a branch from the latest `dev`.
2. Say what you tested and what you didn't. For speed claims, give before and after numbers
   from the same scene, settings and hardware.
3. **Keep average PCs in mind.** A change that helps a 16 GB card must not make an 8 GB card
   or a 16 GB-RAM PC worse; if it costs video memory, RAM or CPU time, say how much.
4. **Defaults change only for the better, for everyone.** A fix, or a gain that costs no player
   anything, ships on (with a switch to go back where it could surprise someone); a change that
   trades one group of players against another, or detail for speed, is a switch that is off
   until asked for.
5. Add a line under *Unreleased* in `CHANGELOG.md` if a player would notice the change.
6. Run the checks before you push:

   ```powershell
   cargo build --release -p whiskey -p whiskey-launcher
   cargo test -p whiskey-launcher -p whiskey-core
   ```

   A change to the launcher's pages: look at them without clicking through, in both languages
   (`language = pt-br` or `en` in `options.ini` beside the built program):

   ```powershell
   target\release\whiskey-launcher.exe --screenshot graphics shot.bmp
   ```

The `check` job of the `CI` workflow builds every pull request on Windows.

## Contributions made with AI

Welcome, on one condition: **say so.** The pull request template asks whether AI tools wrote
any part of the change, which ones, and for what. Tick the box that is true.

- You are the author of what you send. Read every line, understand it, test it, and be ready
  to answer questions about it. "The model wrote it" is not an answer in review.
- The same bar applies to everything: one change per pull request, tested as it says, no
  invented measurements. A claim of speed needs numbers from a real run on real hardware.
- Do not paste a model's output into issues or reviews as if it were your own observation; if
  an analysis came from a tool, say which.
- Never give a model anything from the game (files, dumps, disassembly) to produce code for
  Whiskey, and do not send code a model reproduced from a source whose licence does not allow
  it here.
- Commits made with a tool's help may say so with a `Co-Authored-By:` trailer naming the
  tool; the pull request's statement is what is required.
- A contribution that hides that it was made with AI, when it is found out, is closed, and
  repeated cases are handled under the [code of conduct](CODE_OF_CONDUCT.md).

AI agents working in this repository follow [AGENTS.md](AGENTS.md).

## Code from other projects

Whiskey is GPL-3.0-or-later and takes code only from projects whose licence allows it
(GPL-3.0, GPL-2.0-or-later, or laxer ones such as MIT, BSD, zlib, Apache-2.0). A file ported
from another project says so at its top (the project, the commit, the licence), keeps the
notes that file already carried, and the project is named in [CREDITS.md](CREDITS.md).
GPL-2.0-only code cannot be copied here: read it for how something behaves and write it anew.

## Licence

By sending a contribution you agree that it is published under the project's licence, the
GNU General Public License, version 3 or later ([LICENSE](LICENSE)), and that you have the
right to send it.
