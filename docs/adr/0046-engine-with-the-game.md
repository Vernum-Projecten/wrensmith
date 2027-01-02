<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0046: A game shows itself in the editor, with our engine behind a feature

Status: accepted, 2026-12-30. A small game with physics, an outline and particles was built and shown this way on Windows, macOS
and Linux ([#215](https://github.com/Vernum-Projecten/wrensmith/issues/215)). One part of it is missing on Windows, see "What is missing on
Windows". Changes points 2 and 3 of [ADR 0023](0023-extending.md). The promise about the wait, Q-5, waits for the owner.

## Context

A game has parts of its own, and its add-ons bring more. The engine beside the app knows the parts of
Bevy only. The inspector then cannot show the others, and the view cannot show what they draw.

Bevy has no editor yet. Its [design book](https://github.com/bevyengine/bevy_editor_prototypes/blob/main/design-book/src/architecture.md)
leaves this question open: "how does the Bevy editor communicate with the Bevy game to enable effective scene editing with
user-defined types?" It does say how development tools come into a game. People compile them "into their own project under a
per-project `dev_tools` feature flag". The community's [template](https://github.com/TheBevyFlock/bevy_new_2d) does that,
and so does [Jackdaw](https://github.com/jbuehler23/jackdaw/blob/main/book/src/getting-started/migrating-an-existing-project.md),
the editor that Bevy points to for experiments. Bevy 0.21 will bring its own inspector the same way.

## Decision

1. **The engine is an optional library of the game.** The game turns it on with a feature. The app builds the game with that feature
   and starts the program twice: once as the view, and once to play. There is one build for both.
2. **Our own engine opens every project at once.** It comes with the app, knows only Bevy, and never runs code of a
   project. It shows the scene on the first day, for a project without trust, after a crash, and for a project that does not
   want our library. When the program of the game shows the open scene, it takes over at the same place.

### What a project holds

3. **One dependency, one feature and one call.** No code of ours is copied.

   ```toml
   [dependencies]
   wrensmith_game = { version = "0.2", optional = true }

   [features]
   wrensmith = ["dep:wrensmith_game"]
   ```

   ```rust
   // src/lib.rs, and src/main.rs only calls this function
   #[bevy_main]
   pub fn main() {
       #[cfg(feature = "wrensmith")]
       wrensmith_game::view(LooksPlugin);

       App::new()
           .add_plugins((DefaultPlugins, LooksPlugin, PlayPlugin))
           .run();
   }
   ```

   `view` returns at once when the app did not start the program as a view, and the game goes on. The app says it with the variable
   `WRENSMITH_VIEW`, because a game can read its arguments itself. As a view it runs our engine with
   the plugins that you name, and ends the program.

   **The game stands in `src/lib.rs`.** Android and iOS start a library, and Bevy's own example for phones has it this way. A project
   with only `src/main.rs` stays as it is, and the call goes there.
4. **You name the plugins that draw.** Only these run in the view. A game keeps its rules in others, which the view
   never adds. `view(())` names none, and all values still show. A wrong name is an error of the compiler in your own file.
   An add-on whose components stand in a scene belongs there too: Bevy runs the hooks of a component also without its plugin, and one
   can ask for what only the plugin brings. `JointCollisionDisabled` of `avian3d` 0.8.0 does, and panics.
5. **Linking is enough for the values.** Every part with `#[derive(Reflect)]` and `#[reflect(Component)]` in
   the game and its add-ons is in the inspector, without a plugin. Two kinds are missed: a part with an
   open type, such as `Speed<T>`, which a plugin has to register, and an add-on that stands in `Cargo.toml` and
   that no code uses, because the compiler leaves it out.
6. **A new project has all of this from the first moment.** Each template brings the dependency, the feature and the call.
7. **For another project the app offers it.**
   - It asks for trust first. Then it looks for the program that `cargo run` starts, and for the plugins in the code.
   - It shows the change in both files, and you choose the plugins that draw.
   - After your yes it is one step to undo, with `Cargo.lock`. `Cargo.toml` keeps its comments and its order.
   - Where it cannot find the start of `main`, it shows the lines and changes nothing.
   - Whoever says no keeps our own engine, and is not asked again for this project.

### What others get

8. **Nothing of the editor is in the finished game.** The feature is never a default one, and Cargo does not compile an
   optional dependency that nobody turns on. The names stay in `Cargo.toml` and `Cargo.lock`. Of ours, a finished game has at most
   `wrensmith_loader` and its reader `wrensmith_bsn`, and only when the game reads scenes. They go when Bevy reads `.bsn` files itself
   (ADR 0049). Two checks hold this. Both allow exactly these two names and refuse every other crate of ours, also one that is new:
   - Before the app makes a download of a game, it reads `cargo tree --edges normal,build --target <system>` with the features of that
     build. Without a target Cargo looks at this computer only, and a crate for a phone would go unseen. It stops when another name is
     there, and says which.
   - In CI, each template is built without the feature, and the program is searched for the names. The same search has to find the engine in the
     program with the feature, or the check fails.

   A test proves both sides: a game with the two passes, and each other crate of ours is refused. `ours.sh` in issue 238 does it.

### Versions

9. **The library belongs to one version of Bevy,** as every add-on does. It takes each patch version from ours up, so
   a project on an older patch goes up with it. The app shows that in the change of point 7.
10. **App and library may differ.** They tell each other their protocols when they meet, and use the newest that both know
    ([ADR 0012](0012-process-protocol.md)). This counts from 1.0.0 on. Until then both need the same protocol, and the app
    shows the scene with our own engine and offers the newer library ([ADR 0058](0058-no-old-versions-before-stable.md)).
    - An app speaks with every library that was released for the same version of Bevy. Recorded messages of each release prove that.
    - The app is newer: it works, and the app offers the newer library as a change of point 7. It never changes it by itself.
    - The library is newer, because somebody in the team was faster, and has a protocol that the app does not know: our own engine
      shows the scene, and the app offers its own update.
    - The library is for another Bevy: as in [ADR 0036](0036-follow-bevy.md).
11. **A project has one version of our libraries.** `wrensmith_game` brings the same loader and reader as the game, so the view and the
    game make the same from one text. The app writes both lines with the same version, and changes them together. See "Two libraries in one project".
12. **The library comes from crates.io,** as `wrensmith_game` with the engine, the link and a small crate for paths. Until we publish the
    first one, the line has the address of our repository and a tag. See "Where the library comes from".

### Building and running

13. **The app calls the Cargo of the project, in the folder of the project,** with `--features wrensmith` and the
    feature `dev` for fast links. Profiles, `[patch]` and workspaces work without any help from us. The folder counts: from
    another one a computer can take another Rust, and then everything is built again.
14. **It starts a copy of the program.** Windows does not let Cargo replace a program that runs: the build ended with "Access is denied". With a copy
    it works, and the view stays open while the next one is built. With `dev`, the program also needs the shared libraries of Bevy and Rust. The app gives it their
    folders, the last from `rustc --print target-libdir` in the project.
15. **The view rests while a build runs.** It then draws only after an input or an edit, and not because a plugin of the game asks for a picture
    again and again. The build needs the processor, and it took up to twice as long beside a view that draws all the time.
16. **Our library turns on nothing in Bevy that the engine does not need to draw.** Otherwise something works in the editor and fails in the finished
    game. The engine names the plugins of Bevy that it uses, and does not take `DefaultPlugins` with exceptions. So a loop for windows,
    sound, gamepads, or the inspector of 0.21 never comes into the view by accident.
17. **What a plugin of the game counts on is there.** `DefaultPlugins` holds more when the game has more of Bevy, and a plugin can fail without it. See
    "What `DefaultPlugins` has beyond our list".

### Safety

18. **The scene is safe from the game.** The document and its undo list live in the app, outside of any
    process with code of a game ([ADR 0042](0042-scene-document.md)). What a system changes in the world never reaches
    the file. The engine names a part of a scene that changes while nobody edits.
19. **Time stands still in the view.** The engine pauses `Time<Virtual>`. No step of the physics runs then,
    and an animation gets no time.
20. **Descriptions are kept.** After each good start the view writes down its parts, their
    values and their defaults. While it cannot run, the inspector shows the fields from there, and says from
    when they are.
21. **Values go over the connection when somebody looks at them, and then only what changed.**

## What you see

| When | The view | The inspector and the state |
| --- | --- | --- |
| Before the first build | The scene with the parts of Bevy | "Building the game", with progress. Parts of the game have a name and the text of the file |
| The game is ready | The same place, now with everything | All fields |
| The code does not compile | The last view that worked stays | The errors lead to their lines. "The view shows the game of 14:03" |
| A system crashes | The app starts the view once more. After a second crash our engine takes over | The place of the crash, such as `src/looks.rs:119`, and a button to try again |
| A system never ends | The app hears silence after about six seconds, and offers to end it. Then as after a crash | "The game does not answer" |
| The program never joins, because the call is not reached | Our engine | "The game did not open the view", with the lines from point 3 |
| The project is not trusted | Our engine, and no build | Kept descriptions are not used. A button for the trust prompt |
| A plugin changes the scene | What the plugin does | "Something in the game moves *Guard* while you edit". The file stays as it is |
| The feature is not there | Our engine | The offer from point 7 |
| Our two libraries have different versions | Our engine | The change that gives both the same version |

## What `DefaultPlugins` has beyond our list

Read in Bevy 0.20.1 on 2 January 2027, from `default_plugins.rs`. These stand there only when the game has the feature. The library cannot ask which features of
Bevy the game has, so it brings a small crate itself, and the app writes the name of a large one behind our feature.

| Plugin | Without it | In the view |
| --- | --- | --- |
| `StatesPlugin` | `init_state` panics, and so do the others like it: "The `StateTransition` schedule is missing". Nearly every game has states | Always there, from the small crate `bevy_state` |
| `AudioPlugin` | Loading a sound panics, because nobody knows its type | The type and its reader, and nothing plays. Behind the feature `bevy_audio` of our library, because it needs ALSA on Linux |
| `UiPlugin`, `UiRenderPlugin`, `UiWidgetsPlugins`, `InputFocusPlugin`, `InputDispatchPlugin` | A `Node` is not drawn. A system that asks for `UiScale` or the focus does not run, and the log names it | Left out, as in our own engine |
| `ClipboardPlugin` | A system that asks for the clipboard does not run | Left out. Only the app uses the clipboard |
| `WebAssetPlugin` | A file from the web does not load | Left out. A view asks nobody on the web |
| `WinitPlugin`, `GilrsPlugin` | Nothing that a plugin for drawing needs | Left out |
| `DlssInitPlugin`, `CiTestingPlugin`, `RenderDebugOverlayPlugin`, `HotPatchPlugin` | They change how a game runs or is tested | Left out |

## Where the library comes from

Read on 30 December 2026.

| | An address of Git with a tag | crates.io |
| --- | --- | --- |
| A team on several computers | Works. `Cargo.lock` [names the exact commit](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#specifying-dependencies-from-git-repositories) | Works. `Cargo.lock` names the version and its sum |
| The first download | Our whole repository, 47 MB on GitHub that day, once for both libraries | A few small packages |
| Newer versions | A person or the app changes the tag | `cargo update`, and every tool that knows crates |
| Taking one back | We can change everything | [Never](https://doc.rust-lang.org/cargo/reference/publishing.html): "the version can never be overwritten, and the code cannot be deleted" |
| Rules of a company or of `cargo deny` | Often refuse a source from Git, as ours do | Accepted |

A path into the folder of the app is out, because it differs on each computer. So is a copy in the project.

**Our advice is crates.io from the first release that has this feature,** v0.2.0. An add-on for Bevy is expected there, and
`docs/engineering.md` already asks for published crates in a release. Before that, everybody who tries it uses the line with Git:

```toml
wrensmith_game = { git = "https://github.com/Vernum-Projecten/wrensmith", tag = "v0.2.0-alpha.1", optional = true }
```

The app writes the right line by itself, and offers the other one when it is time. The names `wrensmith_game`, `wrensmith_engine` and
`wrensmith_link` were free that day. The first publication cannot be taken back, so the owner says when.

## Two libraries in one project

`wrensmith_loader` is an ordinary dependency and `wrensmith_game` an optional one. Both bring `wrensmith_bsn`. We tried the tags with small crates. The rule for versions is [Cargo's own](https://doc.rust-lang.org/cargo/reference/resolver.html#semver-compatibility):

| The two lines | Copies of the reader |
| --- | --- |
| The same tag of Git | One |
| Versions on crates.io that fit together, such as 0.2.1 and 0.2.3 | One, the newer |
| Two different tags of Git, also when both say version 0.2.0 | Two |
| Versions that do not fit together, such as 0.2 and 0.3 | Two |

Two copies build without a word when no type of one meets the other. The view then reads a scene with one reader and the game with the other, and
they can show different things. When a type does meet the other, the compiler refuses it: "expected `Tree`, found a different `Tree`".

So the app looks for a second `wrensmith_bsn` in `Cargo.lock` before it builds the view. It then builds no view, and offers the change to one version.
Cargo has a stricter way, the field [`links`](https://doc.rust-lang.org/cargo/reference/resolver.html#links), which refuses two copies. We leave
it out: it also refuses the plain build of the game, for somebody in the team who does not have Wrensmith.

The plugin `wrensmith_loader::BsnPlugin` stands beside `DefaultPlugins`, as ADR 0049 says, and never in a plugin that the view gets. The
engine has a loader of its own there.

## The pipes of Windows

**The engine keeps `interprocess` on Windows.** It turns on features of `windows-sys`, so a build with the feature and one without it share all but
51 crates. The app always builds with it, so only a person who also types `cargo run` pays, with about 1,500 s once for each version of Bevy.

The standard library can do it too, and nothing is then built twice. We tried that on Windows. A `File` cannot write while another thread waits to
read from it, also through `try_clone`, so each direction needs a connection of its own. With that it works. The price is more connections, a token for each, and a new
protocol at a border that has to be safe. That is too much for a second build that few people meet
([#247](https://github.com/Vernum-Projecten/wrensmith/issues/247)).

## The check in CI

It asks which crates are built again when somebody builds the game with the feature and then without it, as with `cargo run` in a terminal.

- **`scripts/checks/built-twice.sh`** makes a new game from our template and runs `cargo build --unit-graph
  -Z unstable-options --target <system>` for each of the three systems, with and without the feature. That prints what Cargo would
  build, and builds nothing.
- **It names each crate that the engine asks for with other features,** and which ones they are. Such a crate is the cause, and everything that
  stands on it is built again with it.
- **One cause is known and passes.** On Windows, `cap-std`, our pipes and `winapi-util`, with which we tell files apart, get more features
  of `windows-sys` than Bevy asks for. `cap-std` opens files
  only inside the folder that a person trusted, and we write no such code of our own. The engine also has parts of `wrensmith_loader` that the
  game may not have. Any other crate fails the check.
- **On macOS and Linux nothing of Bevy is built twice.** There `cap-std` asks for a feature of `rustix`, and `libproc` for one of `errno`. Nearly all of Bevy
  stands on those two, so the second build took 27 minutes on a busy Mac. Now `wrensmith_loader`, which the game has anyway, asks for the same
  features on these systems. That is two lines in its `Cargo.toml`, and it uses neither crate. The alternative was a second way to open files, in a part that is about
  safety.
- **Its versions are fixed,** in `built-twice.lock` beside it, so nothing turns red by chance. Every night it also runs with the newest ones, which a new
  game gets. Clippy reads the engine as a game gets it in each pull request that changes it.
- **The option is [unstable](https://doc.rust-lang.org/cargo/reference/unstable.html#unit-graph),** so the job needs `RUSTC_BOOTSTRAP=1`. It first
  proves itself with a crate that is built twice on purpose.

**Counted on 2 January 2027,** with the feature `dev`, for somebody who builds once from the app and once with `cargo run`:

| | macOS | Linux | Windows |
| --- | --- | --- | --- |
| Crates built twice, with the engine as it was | 101 | 108 | 101 |
| After the engine asks for nothing that the game lacks, apart from the two causes | 44 | 53 | 66 |
| After the loader asks for the same features on macOS and Linux | 7 | 2 | 66 |

The seven on macOS are the game, the loader and five small crates for a build script. We built it there too: after a build with the feature, one without it compiled only
the loader and the game. The finished game has the same size as before, 122.2 MB without the names for a debugger, and holds no name of ours but the two.

An estimate before the change, with a stand-in that had only the dependencies, gave 38 on macOS and 66 on Windows. The app itself always builds with
the feature, so nobody who works in Wrensmith waits for this.

The search of point 8 and a build that draws run each night on the three systems. `game.rs` in the tests of the engine builds a small game with `avian3d`,
`bevy_mod_outline`, `bevy_hanabi`, states and a sound, once without the feature and once with it. It counts the points of each part in the picture, and sees that
time stands still. The particles of `bevy_hanabi` need time, so only its plugin is tried.

## The wait after a change

Measured on the computers of GitHub with a small game and three add-ons
([run 52849823084](https://github.com/Vernum-Projecten/wrensmith/actions/runs/52849823084)). One build is for view and play:

| | Build after one changed line | Then to the picture with the crate and the ring |
| --- | --- | --- |
| Linux, dynamic | 3.9 to 4.0 s | 1.2 to 1.3 s |
| Linux, static | 5.9 to 6.0 s | 2.5 to 3.0 s |
| macOS, dynamic | 8.8 to 10.1 s | 2.1 to 2.7 s |
| macOS, static | 8.9 to 10.5 s | 2.0 to 2.5 s |
| Windows, dynamic | 10.9 to 11.0 s | 13.2 to 13.6 s |
| Windows, static | 16.4 to 17.3 s | More than 14.5 s. In the one start with more time it was 20 s |

These computers are small and differ from run to run. On Linux and Windows the processor also draws. **We do not know the time on a Windows computer with a graphics
card.** The template gets `line-tables-only` for the game and no debug information for the rest, as
[Cargo's guide](https://doc.rust-lang.org/cargo/guide/build-performance.html) says. A build folder then has 2.2 to 3.0 GB, and had about 9 GB before.

**This waits for the owner.** Q-5 promises 5 seconds, and only Linux comes near that here. Our proposal is three promises in its place:

1. **A value, a scene, a picture or a shader** needs no compiler. It keeps the 5 seconds or less. Not measured yet.
2. **A change of code with a new build** gets a number of its own, with the name of the computer.
3. **Replacing code while the game runs** promises nothing until spike S6 has measured it. Subsecond 0.7.10 replaces only the crate
   of `main.rs`, and says that a `main.rs` which imports a `lib.rs` "won't patch sensibly". New projects have that form for the phone, so S6
   has to find out whether a newer one can do it.

## What is missing on Windows

The outline of `bevy_mod_outline` 0.14.0 did not show there in 30 seconds. The meshes and the lines of the physics did. On macOS and Linux all three were there.
The shader of the outline has the same form that
[#241](https://github.com/Vernum-Projecten/wrensmith/issues/241) found in the sprites of Bevy: it keeps `instance_index` in a `let`, and naga 30.0.2 then counts the
first thing twice for DirectX 12. That is the cause: on 31 December 2026 every outline was there on Windows once the shader no longer kept the number in a `let`. The
finished game lacks the outline as well, and the repair comes with wgpu 31. On 2 January 2027 the outline was there in one run with the same
versions, so the test does not judge it on Windows.
A model that changes its shape can have the wrong one there. Add-ons with a shader of their own have to be tried on Windows, also the ten of
[#212](https://github.com/Vernum-Projecten/wrensmith/issues/212).

## Consequences

- We publish the engine and what it needs, and each release of the library stays there for good.
- `Cargo.lock` of a game names ten more crates, also for those in a team without Wrensmith. They never build them.
- The first build of a project waits for all of Bevy. Our own engine shows the scene until then.
- The code of a game is in the process that draws the view. What the app believes of an engine stays as
  small as it is.
- In the view a JPEG picture shows only when the game can read it too.
- A game that turns off features of Bevy which the view needs, such as 3D in a flat game, builds part of Bevy again for the view.
- Playing needs more than the view: pause, steps and values of the running game (#97). That will be one more line at the start of the game, and the template and the offer get it then.
- Code in `main` before the call also runs in the view. So the call is the first line.

## Other ways that we tried

| Way | Result |
| --- | --- |
| **The game in modules that `main.rs` and `lib.rs` both name,** so that Subsecond keeps working | Cargo builds the library for `cargo run` and `cargo check` too, also when it is only a `cdylib`. The game then compiles and links twice after each change, its tests run twice, and on Windows both write the same `.pdb` file, which Cargo warns about |
| **A small program beside the game,** made by the app in its cache | It worked, and is our own invention. The game had to move all its code to `src/lib.rs`, and we had to copy profiles, `[patch]` and `Cargo.lock`. A change was built twice, for the view and to play: 5.1 and 4.9 s on Linux, 9.8 to 15.2 and 9.9 s on macOS |
| Only descriptions of the types | A description comes out of a program that is built with the game, so the wait is the same, and nothing is drawn |
| A library loaded into the running engine | After a change of a value from `f32` to `u32`, Bevy took the new part for the old one and read 1.0 as 1065353216. No error came. It also needs `unsafe` |
| Finished parts of Bevy in our download | A library of Bevy fits one compiler and one set of features. People who use this in Jackdaw [report](../research.md#a-game-built-against-finished-parts) what it costs |
| All plugins of the game in the view, with their systems held back | A plugin also adds observers, hooks and resources, and adds `DefaultPlugins` a second time, which Bevy refuses with a panic |
| The feature on by default, as some templates do | A release then needs `--no-default-features`, and whoever forgets it ships our engine |

**`bevy_remote`,** Bevy's own way into a running program, does not solve this. We read version 0.20.1 and compared the unit graph, and did not run it.
The game has to be built for it all the same. None of its 21 methods gives a picture. It changes the running world, and a scene file needs our
document. It asks for no password (T-4), and builds 56 crates again. Without it, tools for that protocol cannot talk to our view. A person can
still turn it on in the game and use them while playing.

**What the next Bevy brings,** in `main` on 30 December 2026: an inspector in `bevy/dev`, and `registry.schema` with default values and notes such as range and unit. We
read the same notes and make none of our own. Open are [`bevy_operations`](https://github.com/bevyengine/bevy/pull/26838) and
[`bevy_undo`](https://github.com/bevyengine/bevy/pull/23373). We found nothing that puts the parts of a game into the view of an editor.
