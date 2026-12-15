# Governance

How Whiskey is run: who decides, how a change gets in, and what the project will not do.

## Aim

Whiskey lets people play a game they own on the PC they have, and tries to be the most
comfortable way to do it: light, honest about what it does, in the player's language, kind to
ordinary hardware. Decisions are weighed against that.

## People

- **Maintainers** have write access. They review and merge pull requests, cut releases by
  merging `dev` into `main`, moderate the project's spaces and answer security reports.
  Current maintainer: [@marquezinii](https://github.com/marquezinii).
- **Contributors** are everyone who sends a change, a report, a measurement or an answer.
  Regular, careful contributors are invited to become maintainers by the existing ones.

## How a change gets in

1. Small fixes: a pull request against `dev`, reviewed by one maintainer.
2. New features and changes of behaviour: an *Ideas* discussion or an issue first, so the
   approach is agreed before the work is done. Then a pull request against `dev`.
3. A change is merged when CI passes, it follows [CONTRIBUTING.md](CONTRIBUTING.md), and a
   maintainer approves it. A maintainer's own change is reviewed by another where there is
   one; where there is not, it waits a day in the open before it is merged.
4. Maintainers decide by agreement. Where they cannot agree, the longest-standing maintainer
   decides, and writes down why in the discussion.

## Releases

`dev` holds the work; `main` holds what players get. Merging `dev` into `main` with a raised
version publishes the release (installer and package) without anyone building it by hand, and
the launcher offers it to everyone. So a merge into `main` is a release decision: a maintainer
makes it when `dev` has been tried on an average PC and on an AMD and an NVIDIA card, or says
in the changelog what was not tried.

## What the project will not do

- Hold, ship or link to game files, or help anyone get a game they do not own.
- Take a player's data: the launcher asks GitHub which releases exist and nothing else, and
  that can be turned off.
- Ship a mod's files or vouch for what a mod does: the launcher fetches each from its
  author's own releases when the player asks.
- Hide where its code came from: [CREDITS.md](CREDITS.md) names every project Whiskey is
  built on, and every ported file names its source.
- Accept undeclared AI-made contributions, or reject declared ones for being AI-made: the
  work is judged as work, and its author answers for it.

## Conduct and moderation

The [code of conduct](CODE_OF_CONDUCT.md) applies everywhere the project is present.
Maintainers enforce it; a decision can be questioned by writing to another maintainer.

## Changing this document

By pull request, like anything else, with a week in the open before it is merged.
