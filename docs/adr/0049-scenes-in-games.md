<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0049: A game reads its scenes with a small library of ours, until Bevy can

Status: accepted, 2026-12-30. The owner decided that the library is part of Wrensmith and that a project holds
no code of ours. It is decided again when Bevy 0.21 is out.

## Context

Wrensmith edits scenes as `.bsn` files ([ADR 0039](0039-scene-files.md)). Bevy 0.20.1 can include such a file
(`bsn! { :"tree.bsn" }`) and has no loader for one, so a game cannot show what a person made. Bevy merged its
reader for 0.21 ([#26043](https://github.com/bevyengine/bevy/pull/26043)), and its loader is still to come. 0.21
has no date.

## Decision

1. **`wrensmith_loader` is a library that a game uses.** A game gets one line in its `Cargo.toml` and one that
   adds the plugin, `.add_plugins(wrensmith_loader::BsnPlugin)`. No code is copied into a project.
2. **It fills the place that Bevy has for a loader.** It is an `AssetLoader` for `.bsn` that makes a
   `ScenePatch`. A game spawns a file with the ways of Bevy: `queue_spawn_scene(bsn! { :"scenes/first.bsn" })`
   or a `ScenePatchInstance`. When Bevy loads these files itself, both lines go and the game stays as it is.
3. **It has our own reader and the values of the engine.** `wrensmith_bsn` reads the text. The code that makes
   values of Bevy from it moved from the engine into the library, and the engine uses it from there. So the
   view and the game cannot make different things from one text.
4. **The view shows a scene in a scene with the same library.** The other scene is read by its loader, and
   what it brings is in the view as the parts of a model are: you see it, and you edit it in its own file.
5. **Everything comes through the asset server of Bevy.** The library opens no file, so a game can keep its
   files in a pack or get them from a network.
6. **It is small.** It uses Bevy with `bevy_asset` and `bevy_scene` alone, our reader, and crates that Bevy
   brings anyway. No crate for drawing, for windows or of the editor comes along. It builds with the oldest
   Rust that Bevy 0.20 takes.
7. **Before it is on crates.io, a project gets it from our repository**, at the tag of the release that made
   the project. Cargo writes the commit into `Cargo.lock`, so a game builds the same later. Cargo downloads the
   whole repository for that once, which is about 50 MB. After it is published, the line has a version. Only
   `LoaderSource` in `wrensmith_project` knows which one it is.
8. **The app adds and removes the two lines, and shows them first.** `wrensmith_project::loader` finds the
   places and changes nothing before a yes. The Rust code is only divided into words and brackets, so
   nothing of the project runs. When there is not one clear place, the person gets the line to add by hand.
   While other code names the library, the line in `Cargo.toml` stays, because the game would not build.

### What a scene does in a game

| Case | What happens |
| --- | --- |
| A part that the game does not know | It is left out, and the log names the file and the line. Bevy plans to refuse the whole file |
| A value that does not fit | The same, and the rest of the component is there |
| Another scene that is missing | The log says so, and the thing is there without it |
| A scene inside itself, or more than 1,000,000 things and parts with the scenes in it | The file is refused. The limits of the reader hold too |
| Several things at the top | They stand in one thing that the game spawns, with a place |
| A part of Bevy that the program runs without | It is left out. That is a note in the log and no error, because the server of a game uses the same scenes |
| `ChildOf(#Door)` as a component | It is left out, as in the view. It could make a circle, and Bevy follows a circle for ever |
| A changed file, when Bevy watches the files | Only what is different in the file is made again. What the game added or changed itself stays |

### A thing without a name and without parts

The view gave such a thing a place, and it gave `Visibility` to things that had none. Neither happens in a game,
now or with the loader of Bevy. So the view does it no longer. What is in a thing without a `Transform` stands
in the wrong place in both, and what a file shows is what the game shows. The engine also put things of another
relationship, such as `village::Riders [...]`, into their owner as children. In a game they stand on their
own, and now in the view too. The user hears it (`OwnRelationships`).

### Two libraries of ours, for two times

A game will know a second library, `wrensmith_game`, which shows the game in the editor. They stay two, because
one is in the finished game and the other never is:

| | `wrensmith_loader` | `wrensmith_game` |
| --- | --- | --- |
| What it does | Reads the scenes of the game | Shows the game in the editor, with our engine |
| In the game that others get | Yes. Without it the game has no scenes | Never |
| How the game names it | An ordinary dependency | An optional one, behind the feature `wrensmith` |
| What it brings along | Our reader for text, and nothing that draws | The engine and the link to the app |
| Until when | Until Bevy reads `.bsn` files itself | As long as the person uses the editor |

A check that no part of the editor is in a finished game therefore has to allow `wrensmith_loader` and
`wrensmith_bsn`, and refuse every other crate of ours.

## Consequences

- A component in Rust code behind a file, as in `bsn! { :"tree.bsn" Size { x: 2.0 } }`, replaces the whole
  component of the file. In 0.20.1 a patch starts from a template of its own type, and a file has none.
  Between two files, the values go over each other one by one.
- Templates behind `@` and `~` are left out of games and of the view. A file cannot name a function.
- 0.20.1 has no text for a simple shape such as a cube, so the 3D template brings a small glTF file with a
  ground and a cube.
- A project has one version of `windows` and `wgpu`, because the library brings neither. A test at night
  reads the `Cargo.lock` of a new project on all three systems.
- A program that has a part of Bevy compiled in, and does not add its plugin, cannot load files for it. Bevy
  0.20.1 panics when it is asked for such a file and does not say so before. The library asks which kinds of
  files have a loader, and leaves out the others. One case stays: a program with the plugin for glTF and without
  the one for its materials.

## Alternatives

- **Code in the project**, written by a template. The owner decided against it: a project holds only its own
  code, and a repair would never reach the games that have a copy.
- **A build step that turns a scene into Rust code.** A change in a scene would then need a build, and hot reload would
  not work.
- **`.scn.ron`**, which Bevy loads today. The whole file fails on the first type that is not there
  ([ADR 0039](0039-scene-files.md)).
- **The branch for the loader of Bevy** ([`cart/bevy`](https://github.com/cart/bevy), `bsn-loader`). It changes
  Bevy itself, so each game would need a Bevy of its own.
