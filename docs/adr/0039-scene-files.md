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
2. **`jackdaw_bsn` reads it for now.** The owner decided that Wrensmith keeps no crate of Jackdaw,
   because that is an editor of its own. This one only reads, and only the type `Document` in
   `wrensmith_engine` knows it. Bevy's own reader takes its place in
   [#148](https://github.com/Vernum-Projecten/wrensmith/issues/148), before scenes are saved. We
   take no other crate of Jackdaw.
3. **The document stays whole.** What the engine does not know is left out of the view and kept
   in the document. The user hears which parts those are.
4. **Only the shown scene is in the world.** Other open scenes wait as documents. So two scenes
   never mix, and showing one again needs no file.
5. **Limits come before reading.** The reader calls itself for each bracket, also for a type
   inside a type (`A<B<C>>`), and has no limit. So these are refused, with the line where it is
   known:

   | What | Limit | Why |
   | --- | --- | --- |
   | Brackets inside each other | 254 | A file could use up the stack, and that ends the engine. The writer of `jackdaw_bsn` loses what stands deeper |
   | Things, names and components | 1,000,000 | The reader needs about 400 bytes for each |
   | A scene file | 16 MiB | A hundred thousand ordinary things take 490 MB in the engine |
   | Any other file | 2 GiB | The largest picture of a graphics card is as large |
   | What a picture unpacks to | 2 GiB | The same picture, 16384 by 16384 with 8 bytes for a point |
   | A side of a picture | What the graphics card says, mostly 16384 | It refuses a longer one, and that ends the engine |
   | Parts of a model inside each other | 256 | The reader of Bevy calls itself for each one |
   | Parts that a model makes | 1,000,000 | As many as a scene may have. A part counts once for each place that it has, and once for each piece of its shape, in all scenes of the file. Two places double the work at each level, so 34 parts could make thousands of millions |
   | A part inside itself | 0 | It never ends, and Bevy refuses it too |
   | Values that a model counts | What its data holds | Bevy makes them all, whatever the file holds |
   | Values without data in a model | 256 MiB | glTF has them for small changes of a shape |
   | What a model unpacks to | 8 GiB | A hundred pictures of 4096 by 4096 with room for shapes. Each use of a value, a picture or a part counts, as Bevy makes it again. A part takes 4 KiB, and for each of its places also its names, its notes (`extras`) and the joints that move it |

   In glTF each part has one place. Bevy also draws a part with more of them, and Kenney's models
   have such parts, so the view shows what the game shows. At night a test shows every model of
   the examples of Bevy. None may be refused, and the view has to come to rest with each one.

   In glTF each part has one place. Bevy also draws a part with more of them, and Kenney's models
   have such parts, so the view shows what the game shows. At night a test shows every model of
   the examples of Bevy. None may be refused, and the view has to come to rest with each one.

   The size of a picture stands in its first bytes. Bevy 0.20.1 turns the limits of the crate
   `image` off, so the engine reads these bytes itself, for PNG, JPEG, HDR and KTX2, and inside a
   model too. For a model it uses the parser that Bevy brings along (`bevy::gltf::gltf`).

   After reading, a picture stays out of the view when the graphics card cannot draw it, or when its
   place needs another shape, such as the six sides of a cube for light from all around. The card
   refuses to draw anything then. Letters have at most a size of 1024, and 2048 points of the
   screen: the widest signs are eight times as wide as high, and 16384 is the longest side of a
   picture.
6. **A net stands below the limits,** because files find new ways to ask for too much. A thread of
   its own looks at two things, also while the main loop is busy:

   | What it sees | What happens | Why this number |
   | --- | --- | --- |
   | The engine has more than half of the memory of the computer, or of its container | It says so and ends, with the scene and the files that it was reading | The other half is for the system, the app, the tools of the user and the compiler |
   | It has more than a quarter, and less than a sixteenth is left for all programs | The same | Systems begin to move memory to the disk, and everything becomes slow |
   | A file of the scene is read for 10 seconds | The user hears which one, and the rest of the scene goes on | Large files take a few seconds |
   | A new scene waits for a file, and files of an earlier scene that never end keep all four threads for files | It says that it has to start again, and ends | See below |

   A file never ends when its reader has it for 5 seconds, or 10 while other files keep some of the
   threads, and a second more for each 16 MiB that it counts for (below). While the disk still gives parts of
   it, it goes on, and a disk may give nothing for a minute. So a slow disk and a large model are no
   reason to start again. Neither is a scene that needs no file: an old file then goes on, and costs
   a core of the computer at most. Bevy cannot stop a loader, so only a new process gets rid of one.
   The app opens everything again but the scene that the engine named (`LastState::suspects`).

   The thread looks every 50 ms while files are read. At other times it looks once a second, and up
   to every 50 ms when the engine could reach a limit before that. It counts with 8 GB a second.
   What the system has packed or moved to the disk counts too, because a full computer does that with
   the engine first. `sysinfo` gives the numbers, and `libproc` the one that it lacks on macOS, so we
   have no `unsafe` for it. On Linux the limit of the group of the process counts, such as one that
   systemd sets, and the one of a container. `WRENSMITH_ENGINE_MEMORY` lowers the limit, in MiB, and
   cannot raise it.

   A file also waits before it is unpacked, until there is room for it. The engine knows what
   pictures and models unpack to, and counts it four times, because it is there so often for a
   moment: for Bevy, for the part that draws, on its way to the graphics card, and on a card that
   shares the memory of the computer. The data of a model counts on top of that, three times for a
   `.glb` file: the reader of Bevy holds it so often, and macOS keeps that memory until the pictures
   are on the card. We measured 3.7 GB for a file of 598 MiB with 704 MiB of pictures, and count
   4.6. Files above 64 MiB are read one after the other. An eighth of the limit stays free for
   everything else. When no other file can give memory back, the view leaves the file out and the
   user hears how much it needs.

   The net holds for memory, and not for time while the main loop is busy. A round of Bevy that takes
   minutes, or never ends, is not found here: the engine is silent then, and the app has to notice.
   A single step that takes gigabytes between two looks is not caught either.
7. **The engine shows no worlds of Bevy** (`.scn`, `.scn.ron`, `DynamicWorldRoot`). That part is
   left out of the view, stays in the document, and the user hears which file it is. We ran three
   faults: a world that names itself grows for ever, a resource in it stays after the scene and
   the project are closed, and a type in it that is no component makes Bevy panic. A `.bsn` file
   and a glTF model cannot do these three. A scene can also not take over the main window.
8. **Files of a scene come from `assets` in the project,** as in a game made with Bevy. A path or
   a link that leads out of the project is refused, and the user hears it.

## Consequences

- A game that uses `.scn.ron` files runs as before, and the view lacks what they hold. That
  changes when Bevy checks such a file before it makes the things in it: no file inside itself, no
  resources unless asked for, and an error for a type that is no component. Then point 7 can go.
- A scene opens without the code of the game. Things that only this code draws are missing in the
  view until the engine knows the types of the project. ADR 0025 and
  [ADR 0023](0023-extending.md) decide how that happens.
- `jackdaw_bsn` calls itself an internal crate of Jackdaw. A new version can change anything, so
  its version is exact, and our tests hold it to what we need.
- It does not use another scene as a base (`:"tree.bsn"`), and no templates (`@Tree`). Both stay in
  the document, and the user hears that the view lacks them.
- It gives no line for a mistake. We read the text once more with its own signs to find it.
- Saving a scene has to keep the unknown parts too. A test shows that they are still there when
  the document is written as text. `jackdaw_bsn` 0.20.2 does not keep everything. Its replacement
  is held against this list before scenes are saved
  ([#95](https://github.com/Vernum-Projecten/wrensmith/issues/95)):

  | What | What a write makes of it | What the engine does |
  | --- | --- | --- |
  | A relationship other than `Children`, such as `village::Riders [ ... ]` | `Children` | Refuses to write, and the user hears it when the scene opens |
  | A template with listed values, `@village::House(1, 2)` | The component `village::House(1, 2)` | Refuses to write, with the line |
  | A template inside a value, `{ home: @village::House }` | The value `village::House` | The same |
  | A template from a file, `@"base.bsn"` | A base, `:"base.bsn"` | The same |
  | A comment | Nothing | The same |
  | Spaces, line breaks and the way a number is written, such as `0x10` | Its own style | Writes it. The scene means the same |
