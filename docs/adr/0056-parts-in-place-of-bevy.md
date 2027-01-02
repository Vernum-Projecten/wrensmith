<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0056: Parts of our own for the ones that Bevy cannot read

Status: accepted, 2027-01-01.

## Context

A scene file names a component by its type, and Bevy finds the type with its reflection. Some components of Bevy
0.20.1 have none, among them `Atmosphere`, `SunDisk` and `FreeCamera`. A file cannot name them, so nobody can
add them without code. On 30 December 2026 the newest Bevy
([dcba4287](https://github.com/bevyengine/bevy/commit/dcba42879860faf8513a4b53c1cc2b8b04567c04)) had it for
`Selectable`, `Selected` and `AccessibilityNode`, and for none of the others.

## Decision

1. **`wrensmith_loader` has a component of its own for each of them**, in `src/parts/`, for games and the view
   alike. It has the name and the values of the one of Bevy, so a file stays as it is when Bevy reads it itself.
2. **Ours brings the one of Bevy along.** A hook of Bevy does that when ours comes, a system does it when something
   changes ours, and the one of Bevy goes when ours goes. What a game changes in the one of Bevy stays until ours
   changes again, and then ours wins.
3. **A part that can be read already stays alone.** When Bevy or the game has registered a type with the same name,
   ours is not added.
4. **Each part is behind a feature with the name of the one of Bevy**, as the other parts in ADR 0049 are.
5. **A feature stays in `Cargo.toml` when the part goes again**, also with undo. One too many breaks nothing. Taking one
   out can: the code of the game, a scene on the disk or another open scene can need it.
6. **Ours goes when Bevy can do it.** `tools/bevy-values` fails when Bevy gets type information for one of them.
7. **The view goes without some of them**, also inside another scene. Bevy flies with one `FreeCamera` only, so one in
   the scene would stop ours. It also ends the program for `OrderIndependentTransparencySettings` on a camera with
   smooth edges, and for `AtmosphereEnvironmentMapLight` while no camera draws a sky. A camera of the scene never draws
   in the view, so `AtmosphereSettings` stays out too. The inspector shows the values from the scene. The camera of the
   view takes the values of the sky and its light from the camera of the scene that has them and draws first, so the
   view shows the sky of the game (added on 2027-01-02, #456).
8. **Ours puts a number right that would end the game.** The picture of the sky is a square and gets no larger than
   4096, and the farthest zoom of a `PanCamera` is never nearer than the nearest one. The file keeps what the person
   wrote. In the view the picture gets no larger than 512, because one of 4096 takes 805 MB.
9. **The sky and its light come when a camera draws them.** Bevy 0.20.1 ends the game for an
   `AtmosphereEnvironmentMapLight` while every camera is switched off, and for an `Atmosphere` that comes while the
   only camera for it was on and is off. Ours wait until one is on. The light never comes to a
   thing with a light from pictures, because Bevy would draw the sky into those pictures, and the graphics card refuses
   that (added on 2027-01-02, #456).

## What we looked at

- **`#[reflect_remote]`**, which Bevy has for the types of others. It writes `unsafe` code into our crate to treat
  one type as the other, and [ADR 0044](0044-one-crate-with-unsafe.md) keeps that in one crate. It also gives a type
  that stands around the one of Bevy, and a file would name that one.
- **Waiting for Bevy.** Its newest code has the information for three of them, and the sky is not among those.
- **Code in the project.** A project holds only its own code (ADR 0049).

## Consequences

- A start value comes from Bevy, so a new version changes it for ours too. A new or renamed value does not build, or
  shows in the comparison of `tools/bevy-values`.
- A query for the one of Bevy finds it a moment after ours: it comes when Bevy works off its commands.
- The sky and its light can come as late as a camera is switched on, so code that looks for them at the start finds
  nothing yet. A light from pictures that the code gives the same camera after that still ends the game.
- What the code of a game says over a file wins, as in ADR 0049, also when it changes the one of Bevy after the scene
  is ready. Only when the file changes while the game runs does the file win over a value that `bsn!` gave the one of
  Bevy, because Bevy has no type information to compare them with.
- A clone of a thing gets the values of the file, because a clone copies ours and ours brings the one of Bevy along.
- `Atmosphere` has the air of the earth when its file names none. Bevy loads no file with another air, so a game has
  to bring a loader for that.
- The view does not know `AudioPlayer` and `CameraMovement`, because the engine has no sound and no interface of games.
  A game loads them. `CameraMovement` can be added all the same, with a word that it shows in the game alone.
  `data/bevy/not-in-view.txt` has everything that the view is built without, and a test of the engine holds it right. `ListBox`, `ListBoxMultiSelect`, `Selectable` and `AccessibilityNode` come with that interface
  ([#208](https://github.com/Vernum-Projecten/wrensmith/issues/208)).
- `DiagnosticsOverlay` is not offered. It shows nothing without its list of numbers, and a scene file of Bevy has no way
  to write a list.
