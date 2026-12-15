<!-- Thank you for the pull request. Open it against `dev`. Use "Fixes #N" for a complete fix or "Refs #N" for a partial change. -->

## What it changes

<!-- What was wrong or missing, and what this does about it. -->

## How it was tested

- Tested revision:
- Commands and results:
- In the game, when relevant: graphics card and its video memory, RAM, CPU, preset (Light,
  Balanced, Quality or your own), upscaler, frame generation, pad.
- Before and after, when relevant: the same scene, settings and hardware.
- Not tested:

## Average PCs

<!-- Whiskey is made for 8 GB graphics cards and 16 GB of RAM. Does this change the video
memory, RAM or CPU time used? By how much? Write "no change" if it does not. -->

## AI assistance

<!-- Contributions made with AI tools are welcome, as long as you say so. Pick one and fill it in. -->

- [ ] No AI tool wrote any part of this.
- [ ] AI tools were used: <!-- which tool and model, and for what (all of it, some files, tests, the text of this description) -->

Either way: I read every line of the diff, I understand it, and I can answer questions about it.

## Checklist

- [ ] One change, on a branch from the latest `dev`.
- [ ] Nothing from any game in the diff (no files, code, shader dumps or disassembly).
- [ ] `cargo build --release -p whiskey -p whiskey-launcher` and `cargo test -p whiskey-launcher` pass.
- [ ] New or changed switches are described where they are read, and in `options.ini`'s template if the launcher sets them.
- [ ] Code brought from another project names it, its commit and its licence at the top of the file, and CREDITS.md names it.
- [ ] A line in CHANGELOG.md under *Unreleased*, if a player would notice the change.
- [ ] I searched the open pull requests for the same problem and files. Related: <!-- #N or "none found" -->
