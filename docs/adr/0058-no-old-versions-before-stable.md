<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0058: Before 1.0.0 nothing reads what an older version wrote

Status: accepted, 2027-01-01. The owner decided it. It replaces point 4 of [ADR 0045](0045-many-small-releases.md), and
until 1.0.0 the last sentence of point 1 of [ADR 0032](0032-fixed-from-the-first-release.md), the promise about
older formats in [ADR 0007](0007-git-checkpoints.md), and how versions meet in
[ADR 0012](0012-process-protocol.md) and point 10 of [ADR 0046](0046-engine-with-the-game.md).

## Context

Every release before 1.0.0 is a preview, and much still changes. Code that reads an older form has to be written,
tested and kept for each change. It slows down the work on what people can use, for forms that few people have.

## Decision

1. **Until 1.0.0 there are no migrations and no code that reads what an older version wrote.** A change of a form
   replaces the old one, with its tests.
2. **An old file never does harm.** The app does not crash on it, and never touches the scenes and the code of a
   person for it. It starts with its defaults. Before it writes a settings file or a list of its own, it copies the
   old one aside. A file that belongs to a project stays as it is.
3. **A number tells an old form from the new one.** The TOML files of the app have one, and a lower number reads as a
   broken file. The messages between the app and the engine have one too. When it differs, both say that they do not fit
   together. Recovery data and checkpoints have a number as well, and only refuse a higher one. Before their number goes
   up, their code needs a case for a lower one. `restoring.json` and `waiting.json` have none.

   0.1.0 is the one exception for the messages, because it greets in another form. It meets a newer engine only when
   somebody installs a new `.deb` while it runs. It then says that the engine stopped several times, and a restart of
   the app helps.
4. **From 1.0.0 on people get a way to take their projects along.** How it looks is open.

These stay, because they are about more than old files of ours:

- Updates, because people with 0.1.0 have to get the next version ([ADR 0047](0047-downloads-and-updates.md)).
- A game with an older library of ours is offered the newer one ([ADR 0049](0049-scenes-in-games.md)).
- A file of a newer version is refused and never written, so going back to an older version loses nothing.
- What we know about versions of Bevy, Git, Blender and the systems.

## Consequences

- After an update before 1.0.0, a person can find the usual settings or the usual layout in place of their own. The
  changes of that release say so.
- The same can happen to checkpoints and to work that was not saved before a crash. So a release that changes one of
  those two forms says it clearly, and the old files stay on the disk.
- Scenes are `.bsn` files of Bevy and the code is the person's, so this changes neither.
