# Security

Whiskey runs a game's own program and reads files you give it, so a fault in it can matter
beyond a crash.

## Reporting a problem

**Do not open a public issue for a security problem.** Use GitHub's private reporting
instead: the *Security* tab of the repository, then *Report a vulnerability*
(https://github.com/marquezinii/whiskey/security/advisories/new). Say what the problem is, how to
reproduce it, and which release or commit you used. You will get an answer as soon as a
maintainer can look at it; please give us time to fix it before telling others.

## What counts

- Code that a crafted file (a settings file, a cache file, a downloaded file) could make
  Whiskey run.
- Downloads that are not checked. The launcher fetches NVIDIA's and AMD's libraries from their
  own GitHub repositories and checks each against a SHA-256 it carries; its own new versions
  come from this repository's releases and are checked against the SHA-256 published beside
  them; a way around either check is a security problem.
- Mods are other people's programs. The launcher downloads one only when you ask for it, from
  its author's own releases, and cannot vouch for what it does. A way to make the launcher
  install something you did not ask for, or put a mod's files outside Whiskey's folder, is a
  security problem; what a mod itself does is its author's to answer for.
- Anything that sends data from your PC without saying so. The launcher asks GitHub which
  releases exist (of Whiskey, and of the mods you installed), sending nothing of yours;
  `check_updates = off` in `options.ini` (*System*, *Look for updates at the start*) turns that
  off. The layer blocks the game's own network access.

Crashes and wrong pictures are ordinary bugs: report them in the issues.

## Supported versions

Only the newest release gets fixes.
