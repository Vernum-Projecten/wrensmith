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
6. **It is small.** It uses Bevy with `bevy_asset`, `bevy_scene` and `bevy_world_serialization` alone, our reader, and
   crates that Bevy brings anyway. Every game in 2D or 3D has these three. Nothing comes along that opens a window or
   draws, and nothing of the editor. The types for it come with the models: a server that has a smaller Bevy builds 166
   crates and not 132. It builds with the oldest Rust that Bevy 0.20 takes.
7. **Before it is on crates.io, a project gets it from our repository**, at the tag of the release that made
   the project. Cargo writes the commit into `Cargo.lock`, so a game builds the same later. Cargo downloads the
   whole repository for that once, which is about 50 MB. After it is published, the line has a version. Only
   `LoaderSource` in `wrensmith_project` knows which one it is.
8. **The app adds and removes the two lines, and shows them first.** `wrensmith_project::loader` finds the
   places and changes nothing before a yes. The Rust code is only divided into words and brackets, so
   nothing of the project runs. When there is not one clear place, the person gets the line to add by hand.
   While other code names the library, the line in `Cargo.toml` stays, because the game would not build.
   A plugin goes only into `main.rs` or `lib.rs` of the game and never into a test. When it goes, a statement
   goes as a whole, and one with an attribute or a comment in the way is left to the person.
9. **A game from an older Wrensmith is offered the version of this one** (added on 2027-01-01, #443). Only the value of
   `tag` changes, so features and comments stay. A line with a folder, a branch, a commit or another name is the choice
   of the person, and a newer version stays. Taking the change back is a step of the project and of no scene
   ([ADR 0020](0020-commands-and-undo.md)), and it is offered until the project closes.

### What a scene does in a game

| Case | What happens |
| --- | --- |
| A part that the game does not know | It is left out, and the log names the file and the line. Bevy plans to refuse the whole file |
| A value that does not fit | The same, and the rest of the component is there |
| Another scene that is missing | The log says so, and the thing is there without it |
| A path that leads out of the assets, to another source of files, or to a part of a file with `#` | The other scene is left out, and the log says so. Bevy has no such check for a loader, so it is ours |
| A scene inside itself, or 64 scenes in a row | The file is refused |
| Too much with the scenes in it: 1,000,000 things and parts, 64 MiB of text, or more than 256 things inside each other | The file is refused. Names and texts count for each use of a file, because each use has its own |
| The same mistake many times | The log says it once, with how often it is there. It names up to 1,000 different ones, and how many more there are |
| A resource, such as the background | On a thing with `SceneSettings` it is a setting of the whole scene ([ADR 0060](0060-settings-of-a-scene.md)). Anywhere else it is left out, and the log says so |
| Several things at the top | They stand in one thing that the game spawns, with a place |
| A part of Bevy that the program runs without | It is left out. That is a note in the log and no error, because the server of a game uses the same scenes |
| A file that nothing in the program loads | The value is left out, and a warning in the log names the file |
| `ChildOf(#Door)` as a component | It is left out, as in the view. It could make a circle, and Bevy follows a circle for ever |
| A changed file, while somebody works on the game | What changed in the file comes from the file. Everything else stays as the game has it, and so does what Rust code put over the file |
| A changed file of zero bytes | What is there stays. Many programs empty a file before they write it. A scene that somebody emptied in Wrensmith has an empty line, and it is empty in the game too |
| A scene inside another one that has zero bytes or a mistake now | The outer one stays as it is, also with its own changes, until the inner one is right. The log names it. A new start shows it without the inner one |
| A missing scene in a scene that comes later | It shows, while somebody works on the game |

### How a game hears of a changed file

Wrensmith sets the variable `WRENSMITH_FOLLOW` for a game that it starts, and a person or an AI tool can set it in a terminal.
The loader then looks at the time and size of the files four times a second, in a thread of its own, and asks Bevy to load the
changed ones again. A look at 200 files takes 1 ms, and one at 5,000 about 24 ms. It waits 20 times as long as the last look took,
and 5 seconds at most. So with 50,000 files a change shows after 10 to 20 seconds, and the looks take a good part of one core.
Without the variable there is no thread and no note on any entity.

The feature `file_watcher` of Bevy is the usual way, and a game can have it all the same. Two things speak against asking for it:

- It changes `bevy_asset`. Whoever also types `cargo run` then builds 33 crates twice, which is nearly all of Bevy.
- It depends on news of the system, which each of the three can lose ([research](../research.md#scenes-in-a-game)).

When only parts of a model are in use, the whole model is loaded and kept. Bevy refuses to load a file again for a part that the
last export left out.

What this does not see: a change that leaves time and size the same, a folder behind a link, files in a pack, and a `.bin` of a
model that changes without its `.gltf`. A name with an umlaut that is written in two parts on the disk and as one letter in
the scene is not the same here. Parts of a model show when Bevy lists their kind, such as meshes, pictures and materials.

### What hot reload keeps

**One rule says who wins. What changed in the file comes from the file, also when the game changed or added it
in the meantime. What is the same in the file stays as the game has it.** What Rust code put over a file when it
was spawned stays for good, because it would also win at a new start.

A thing stays the same thing while its name and what it is in stay the same. Of several with one name, their
order decides. With another name it is a new thing, and what the game changed on it goes. The same happens to
the things at the top when a file with one of them gets a second one.

On a thing that stays, this means:

- A component is written again when its text in the file is different, and then what the game changed in it goes.
  One that points to another thing is also written again when that is a new thing. The name follows the same rule.
- A component that no file writes and that another one needs, such as a `Transform`, stays as the game has it while
  something in the file still brings it with the same value. So a lamp that the game moved does not jump back when two
  lines swap. With another value the file wins, and with the last one that needs it the component goes. A value
  that Bevy cannot copy or compare stays as the game has it, and a component with such a value brings nothing again. One that never equals itself, such as a NaN or
  `#[require(Id = next())]`, counts as another value, so the change of the game goes. A field with
  `#[reflect(ignore, clone)]` goes back to its default.
- A component that comes in the file goes over one that the game has put there.
- Bevy gives a thing what a component needs, such as a `GlobalTransform` for a `Transform`. That belongs to the
  first component of the file that brings it. When this one goes, it goes too, or the next one that needs it brings
  it. So a thing has the same components as after a new start.
- What Rust code puts over a file, as in `bsn! { :"tree.bsn" Size { x: 2.0 } }`, is noted in the moment in which Bevy
  puts it on the thing, by a hook of a component of ours. A hook comes before every observer, and Bevy gives observers no
  order. So nothing that a game does is taken for code. A component that only came because one in the code
  needs it is no word of the code, so the file can still set it.
- When a `Transform` goes, what is in the thing stands where a new start has it.

The things in a list stand in the order of the file, before those that the game added. That also counts for a
relationship of the game, when its list can be read and the side that points can be copied. Otherwise a new
thing comes last.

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
  ground and a cube. The window "Add" brings another one, `assets/models/shapes.gltf`, with the first shape that a
  person adds. It is a model like any other, an existing one is never replaced, and undo leaves it there.
- 0.20.1 has no text for a material inside a scene either. The colour of a simple shape is a glTF file with only a
  material, named after the colour, such as `assets/materials/ff8800.gltf`. Bevy's own loader reads it, and the scene
  points to it. Such a file is never changed or replaced. A colour that nobody uses any more stays until a person
  removes its file. We did not write the material into the scene in a text of our own, because Bevy could never
  read that.
- A project has one version of `windows` and `wgpu`, because the library brings neither. A test at night
  reads the `Cargo.lock` of a new project on all three systems.
- `wrensmith_loader` promises only its plugin, its loader and their errors. What the editor uses besides that is
  hidden in its documentation and can change with every version.
- A program that has a part of Bevy compiled in, and does not add its plugin, cannot load files for it. Bevy
  0.20.1 panics when it is asked for such a file and does not say so before. So the library asks Bevy for the loader
  first, and leaves out a value when there is none. It follows the rule of Bevy: a path such as `rock.gltf#Scene0`
  has the loader of its file, whatever kind of thing the part is, and a path without `#` has the loader of its kind.
  A kind that Bevy knows without its plugin, such as the mesh in a program with the plugin for glTF and without the
  one for meshes, is left out too. Three limits stay:
  - Bevy knows only a kind with `Reflect`. A scene of a model in a program with the plugin for glTF and without
    `WorldSerializationPlugin` has none, and then Bevy refuses the whole scene.
  - A game that names parts of a file of its own kind, with `#`, has to call `register_asset_reflect` for the kind when
    that has `Reflect`. Otherwise it is left out.
  - A loader that only the `.meta` file beside a file names is not found, because Bevy reads that file later.
- **Parts that Bevy does not list** stand in `src/parts/` of the library, for games and the view alike. Each is behind a
  feature with the name of the one of Bevy, such as `bevy_post_process` for `LensDistortion`. Cargo tells a library nothing
  about the features that Bevy has in the same game, so Wrensmith writes the feature into the line of the library when
  a person adds such a part in the window "Add component". For a part that comes into a scene in another way, and for a
  game that gets the line of the library first, it is planned
  ([#295](https://github.com/Vernum-Projecten/wrensmith/issues/295)). When the feature is missing, the log of the game
  names it. None is on by itself, and a game without them builds nothing more. `parts.toml` names the feature with
  `loader`, and `tools/bevy-values` fails when Bevy lists such a part itself.
- **The view leaves out a few parts of a camera**, such as `OrderIndependentTransparencySettings`, with which Bevy ends
  the whole program when the camera has smooth edges, and the ready cameras, which would move like the one of the view.
  The inspector shows their values from the scene, and the game has them.
- **A model goes with its component.** Bevy replaces the things of a model when another one comes, and forgets them when
  the component goes, so they would stay. So the library removes them when the changed file has no model there any more,
  and what the game put inside a part of the model goes with it.
  One that is still loading then can come after that, until the game starts again.
- Until 0.1.0 the library asked only for the kind. Nothing loads the scene or the mesh of a glTF file as its own kind,
  so a game showed no `WorldAssetRoot("rock.gltf#Scene0")`, and Wrensmith did. A project takes the repair with a newer tag
  in its `Cargo.toml`.

## Alternatives

- **Code in the project**, written by a template. The owner decided against it: a project holds only its own
  code, and a repair would never reach the games that have a copy.
- **A build step that turns a scene into Rust code.** A change in a scene would then need a build, and hot reload would
  not work.
- **`.scn.ron`**, which Bevy loads today. The whole file fails on the first type that is not there
  ([ADR 0039](0039-scene-files.md)).
- **The branch for the loader of Bevy** ([`cart/bevy`](https://github.com/cart/bevy), `bsn-loader`). It changes
  Bevy itself, so each game would need a Bevy of its own.
