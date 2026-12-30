<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0039: Scenes are `.bsn` files, read with `jackdaw_bsn`

Status: accepted, 2026-12-30, on tests with Bevy 0.20.1. It is decided again when Bevy reads
`.bsn` files itself. It fills in [ADR 0013](0013-own-engine.md).

## Context

The engine has to open a scene from a file. Bevy 0.20.1 can read two kinds of text for scenes, and
has a loader for one of them:

| Format | State in Bevy 0.20.1 | A scene with a component of the game |
| --- | --- | --- |
| `.scn.ron`, a `DynamicWorld` | Has a loader | The whole file fails on the first type that the engine does not know |
| `.bsn` | The macro `bsn!` in Rust code, and no loader for files | Up to who reads the file |
| glTF | Has a loader | It is a model, and holds no components of a game by itself |

Nearly every scene of a real game has components of that game, and our engine does not know
them. So `.scn.ron` would open almost nothing.

Bevy works on files for `.bsn`. The reader was merged on 15 October 2026
([#26043](https://github.com/bevyengine/bevy/pull/26043)) for version 0.21, and the loader is
still to come. `jackdaw_bsn` 0.20.2 follows the same reader for Bevy 0.20.

## Decision

1. **A scene is a `.bsn` file.** We add no format of our own.
2. **`jackdaw_bsn` reads it.** It stays behind the type `Document` in `wrensmith_engine`, so
   Bevy's own reader can take its place.
3. **The document stays whole.** What the engine does not know is left out of the view and kept
   in the document. The user hears which parts those are.
4. **Only the shown scene is in the world.** Other open scenes wait as documents. So two scenes
   never mix, and showing one again needs no file.
5. **Limits come before reading.** The reader calls itself for each bracket and has no limit, so
   more than 256 brackets inside each other are refused, with the line.
6. **Files of a scene come from `assets` in the project,** as in a game made with Bevy. A path or
   a link that leads out of the project is refused, and the user hears it.

## Consequences

- A scene opens without the code of the game. Things that only this code draws are missing in the
  view until the engine knows the types of the project. ADR 0025 and
  [ADR 0023](0023-extending.md) decide how that happens.
- `jackdaw_bsn` calls itself an internal crate of Jackdaw. A new version can change anything, so
  its version is exact, and our tests hold it to what we need.
- It does not use another scene as a base (`:"tree.bsn"`), and no templates (`@Tree`). Both stay in
  the document, and the user hears that the view lacks them.
- It gives no line for a mistake. We read the text once more with its own signs to find it.
- Saving a scene has to keep the unknown parts too. A test shows that they are still there when
  the document is written as text. Comments and spaces were not tested.
