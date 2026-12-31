<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0024: Use what Bevy already has first

Status: accepted, 2026-12-29. Adds a step before the order in
[ADR 0014](0014-reuse.md).

## Context

Bevy 0.20 ships many parts that an editor needs, and our plan counted some of them as
work to do. [ADR 0013](0013-own-engine.md), for example, lists transform handles as
something to build. The list below comes from the source of Bevy 0.20.1, see the
[research](../research.md#what-bevy-020-already-has). We have not run these parts yet.

## Decision

Look in Bevy itself first, then for a crate, then for code to copy. Write our own part
only after that.

| Need | Use from Bevy |
| --- | --- |
| Handles to move, rotate and scale | `TransformGizmoPlugin`, with world and local space |
| Camera of the 3D view | The orbit and free cameras of `bevy_camera_controller` |
| Grid, lights and shapes drawn over the scene | Gizmos, wireframe, and the shader of the infinite grid |
| Selecting in the 3D view | Mesh picking |
| Values in the inspector | Reflection, with the documentation comments and custom attributes of a type |
| Reading and changing a running game | The Bevy Remote Protocol |
| Following a changed file | The asset file watcher |
| Pausing and slowing the game | `Time<Virtual>` |
| Sky, fog, glow, reflections and depth of field | Bevy's own components |
| Blending animations | The animation graph, masks and events |
| Menus of the game | Bevy UI and its widgets |
| Sound at a place | `bevy_audio`. A mixer needs a library ([ADR 0022](0022-game-libraries.md)) |
| Frame times and the order of systems | Diagnostics, tracing and schedule data |
| Pictures of the game | Bevy's screenshots |

Bevy has no `.bsn` file loader, physics, path finding, particles, undo or terrain tools in 0.20.
Those come from libraries or from us.

The Remote Protocol has a web server without a sign-in as one of its ways to connect.
We leave that out and connect it to our own private socket
([ADR 0012](0012-process-protocol.md)). A released game contains none of it.

## What S1 found on macOS

Mesh picking, the handles and the Remote Protocol work without a real window. Three things
needed help:

- The handles read the mouse from a main window. The game gets a pretend window without a
  screen, and we write our mouse into it.
- Bevy's own loop for a program without a window made 41 pictures a second when asked for
  60. A loop of our own that waits more precisely made 60.
- The handles draw with a second camera, so "every 3D camera" also finds that one. Only
  the camera of the game may be marked for the handles.

## What the tools of the view found

Built and looked at on macOS on 30 December 2026, with Bevy 0.20.1 (#93).

- The orbit and free cameras, the handles and the wireframe work. The cameras write their place in
  each round, so they run only while they move something. Otherwise the view would never rest.
- The handles move one thing in the world of Bevy. They hold a helper in the middle of the selection
  here, and what it does becomes a command with undo.
- Bevy draws the grey ring and the grey circle of the handles flat, and looks for the pointer where
  they would face the camera. We turn the two to the camera. A test fails when Bevy does it itself,
  and then ours goes. See [Research](../research.md#the-tools-of-a-3d-view).
- The colours of the handles cannot be chosen. The axes of our grid have the same three, and a test
  says that people who see red and green alike can tell them apart.
- `InfiniteGridPlugin` is in `bevy_dev_tools`, which brings sound and Bevy UI into the engine. On Linux
  the engine would need the sound library of the system. We adapted its shader instead.
- Bevy has no line around a selected thing. A second camera sees only the selection, and Bevy's
  `FullscreenMaterial` turns that into lines. Each selected mesh has a twin there, with a number in
  Bevy's `MeshTag`, so every thing has a line of its own.
- Cameras with one target share a texture, and only the first one clears it. A camera that draws over
  another one needs `CameraMainTextureUsages` of its own.

## Consequences

- The engine process becomes smaller, and improves when Bevy does.
- Where Bevy's part behaves differently from what this design shows, we first try to
  live with it or to improve it in Bevy.
- Bevy changes these parts often. They stay inside `wrensmith_engine`.
