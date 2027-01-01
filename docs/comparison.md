<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Comparison with other engines

What people expect from a game editor, and what Wrensmith plans for it. Unreal Engine,
Unity and Godot were read on 29 December 2026, mostly at the level of their manuals.
The [research](research.md#game-editors) has the sources. The last column
is the plan, and the [README](../README.md#where-it-stands) says what is built.

"First editor" means one of the releases 0.1.0 to 0.5.0, and "After it" means 0.6.0 to 1.0.0. The
[roadmap](roadmap.md) says what comes in which release.

| Area | In the other engines | Wrensmith |
| --- | --- | --- |
| Scene, 3D view, inspector, assets | All three | First editor |
| 2D games, also mixed with 3D | All three | Scenes with pictures in the first editor. Tiles and animation with pictures after it, see [ADR 0034](adr/0034-2d-and-3d.md) |
| Templates that copies follow | Blueprints, prefabs, scenes | After it, format decided now |
| Undo | Godot has a list for each scene and one for everything else. Unity and Unreal keep the steps of the editor in one place | First editor, with a list for each scene, see [ADR 0020](adr/0020-commands-and-undo.md) |
| Undo history as a list | All three | After it |
| Going back to an earlier state of the whole project | Unity records one before each message to its own AI assistant. Unreal has automatic copies, and recovery after a crash. For Godot we found only Git | First editor. Before each session of any AI tool, and when you ask, see [ADR 0007](adr/0007-git-checkpoints.md) |
| Code beside the game | Godot has its own editor, the others open another program | First editor |
| Physics and collisions | All three | After it, library chosen |
| Controls for keyboard and controller | All three | After it, library chosen, with a page where players change them |
| A character that walks, a camera that follows | A part to build with in each | After it, library to be chosen |
| Data of the game in files | All three | After it |
| Paths that things follow | All three | After it |
| Joints between bodies | All three | After it, with physics |
| A finished game to download | All three | After it, for Windows, macOS and Linux, with the licences of its code |
| Light, sky and fog | All three | After it. The values are in the inspector from the start |
| Terrain | Unreal and Unity | After it |
| Levels from simple blocks | Unreal and Unity have tools for it, Godot has simple shapes | After it, with terrain |
| Animation, effects, sound | All three | After it |
| Moving to a new engine version | All three convert projects | After it. The app changes known names and shows what is left |
| Tests and rules for the game | All three have a way to run tests | After it, with rules that play the game |
| Resources, states and systems | Unity has windows for its own entity system | After it. It follows how Bevy works |
| Path finding | All three | After it, library chosen |
| Behaviour of characters | Unreal and Unity | Watching it after the first editor. Editing it waits for a library |
| Cutscenes | Unreal and Unity | After it |
| Menus of the game | All three | After it |
| Languages | All three | After it, library chosen |
| Saved games | A part to build with in each | After it, library chosen |
| Profiler | All three | After it |
| Git or other version control | All three | Getting a project, commits, branches and merging of scenes in the first editor, with the history and pull requests. See [ADR 0035](adr/0035-git-in-the-app.md) |
| Editing together live | Unreal has it built in for a local network, the others through add-ons | Not before 1.0.0, see [ADR 0026](adr/0026-working-together.md) |
| Add-ons | A shop in each | After it, as the first thing. All Bevy crates of crates.io can be found, added and used in scenes, and there is no shop |
| Multiplayer | All three | No tools planned. Bevy libraries can be used in code |
| Debugger that stops at a line | All three | No tools planned. Another editor can connect to the game |
| Games in the browser and on phones | All three to some degree | After it: the browser, then Android, then iPhone and iPad, see [ADR 0052](adr/0052-games-for-web-and-phones.md) |
| Headsets (XR) | All three | After 1.0.0, with an add-on |
| Consoles, Apple TV and visionOS | Unreal and Unity. Godot plans consoles for 2027 | Left out. Bevy does not support them, and the makers of consoles ask for a confidential contract |
| Visual scripting | Unreal and Unity | Left out |
| Materials made from nodes | Not compared for the three. [Renzora](https://github.com/renzora/engine), another editor for Bevy games, has them (read on 1 January 2027) | Left out. Materials have fields and a live preview |
| Drawing on a picture for the AI tool | None | Left out. A selected thing says exactly what you mean, and a drawing has to be guessed |

## What Wrensmith does differently

- The agent uses the same commands as you do, and proves its work.
- You choose the AI tool and use your own subscription.
- Blender is part of the way of working.
- The project is ordinary Rust, and works without Wrensmith.
