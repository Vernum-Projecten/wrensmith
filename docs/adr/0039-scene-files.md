<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0039: Scenes are `.bsn` files

Status: accepted, 2026-12-30, on tests with Bevy 0.20.1. It is decided again when Bevy loads
`.bsn` files itself. It fills in [ADR 0013](0013-own-engine.md). Point 2 changed on the same day: the
engine read with `jackdaw_bsn` first, and reads with our own crates now
([ADR 0041](0041-no-jackdaw.md), [ADR 0042](0042-scene-document.md)).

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
still to come.

## Decision

1. **A scene is a `.bsn` file.** We add no format of our own.
2. **`wrensmith_scene` holds it, and the engine makes the values.** The document, its list of undo and its
   file are there ([ADR 0042](0042-scene-document.md)). The engine looks up each type in the registry of
   Bevy, starts from its default, and puts the values of the file over it. A value that does not fit is left out
   alone, and the user hears where it stands. `bevy_scene` 0.20.1 makes a scene from `TemplatePatch<_, T>`,
   where `T` is known when the engine is built, so it cannot take a file.
3. **The document stays whole.** What the engine does not know is left out of the view and kept
   in the document. The user hears which parts those are.
4. **Only the shown scene is in the world.** Other open scenes wait as documents, with their list of undo.
   So two scenes never mix, and showing one again needs no file. The view keeps which `Entity` stands
   for which thing, and follows the list of changes of each edit. Only what changed is made again. A
   component goes with everything that it needs, so when a part is removed, the components of that one
   thing are made again.
5. **Limits come before reading.** These are refused, with the line where it is known:

   | What | Limit | Why |
   | --- | --- | --- |
   | Brackets inside each other, also a type inside a type (`A<B<C>>`) | 256 | Bevy calls itself for each thing inside another one. A file could use up the stack, and that ends the engine |
   | Things, names and components | 1,000,000 | Each one takes memory, whatever its size in the file |
   | A scene file, also inside another one | 16 MiB | A hundred thousand ordinary things take 490 MB in the engine |
   | What other scenes bring into a scene | 1,000,000 things and components | Ten scenes that each stand ten times in the next one make thousands of millions |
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
- The view shows another scene that a thing starts from (`:"tree.bsn"`), as the game does
  ([ADR 0049](0049-scenes-in-games.md)). It uses no templates (`@Tree`). They stay in the document, and the user
  hears that the view lacks them.
- Bevy gives a thing its place only when everything around it has one. What is in a thing that has no `Transform`
  stands in the wrong place, in the game and in the view, and Bevy writes a warning.
- A component that says to whom a thing belongs (`ChildOf(#Door)`) is left out of the view, and the user hears
  it. It could make a circle, and Bevy follows a circle for ever. Lists such as `Children [...]`
  cannot.
- When several things have one name, a value that points to it (`#Door`) means the first of them in the file, as
  in Bevy.
- The things in a list of another relationship, such as `village::Riders [ ... ]`, stand at their own place in the
  view, because only the game knows what the list means. The user hears it.

### Files while a scene is open

Added on 2026-12-30 with saving.

- **One thread writes,** one job after the other: saves, and the unsaved edits for a crash. So an older save
  never comes after a newer one, and the loop that draws never waits for a disk.
- **The new text is read before it replaces the file,** as when a scene is opened. If a mistake of ours ever makes
  a text that is no scene, the file stays, and the answer names the line (`TextNotReadable`). People lost whole
  scenes in another editor that could not read its own file. It takes 0.16 seconds for 100,000 things in
  15 MB, on the thread that writes.
- **Another thread looks at the files** of the open scenes twice a second, by their time and size. It reads one
  after it is the same for two looks, because another program may still be writing. We use no messages of the
  system (`notify`): they do not come from a disk in a network, and for five files two looks cost nothing that can
  be measured.
- **What changed outside** goes into the scene as a step, or the app hears that the person has to choose
  (`SceneFile::Changed`). ADR 0042 has the rules.
- **Unsaved edits are kept for a crash** in the data folder of the user, one second after the last
  edit, and after five seconds while edits go on. So a crash loses at most five seconds. `wrensmith_desk` does this in the
  app ([ADR 0048](0048-scenes-in-the-app.md)), so the end of the engine loses none. A save or closing
  the scene removes them.
- **Before a save** they are kept too, when the last ones are older than the save. So after a crash they are
  never older than the file.
- **Damaged ones** are put aside under a name that ends in `.damaged`, and the user hears where. Newer edits
  never go over them.
- **Each file is open once.** Another name for an open one, such as a link or other capitals, is refused with
  the name by which it is open (`OpenAs`). Two would go over the edits of each other.
- **Closing never loses an edit by itself.** Closing a scene, closing the project and opening another one wait for
  the saves on their way. When a scene has unsaved edits then, nothing closes, and the answer names the
  scenes (`HasUnsavedEdits`). The app asks the person, and sends the question again with
  `UnsavedEdits::ThrowAway`. The engine cannot know whether the app heard already of a save that failed or of
  an edit of an agent, so no order of messages may decide this.
- **A newer Wrensmith wrote them:** they stay untouched, the scene comes from its file, and the user hears it.
