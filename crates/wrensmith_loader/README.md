<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# wrensmith_loader

Loads the `.bsn` scenes of a game made with Bevy 0.20. Bevy can include a scene file, and has no loader for one
before version 0.21.

```rust
use bevy::prelude::*;
use wrensmith_loader::BsnPlugin;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(BsnPlugin)
        .add_systems(Startup, first_scene)
        .run();
}

fn first_scene(mut commands: Commands) {
    commands.queue_spawn_scene(bsn! { :"scenes/first.bsn" });
}
```

The file becomes a `ScenePatch` of Bevy, so a game uses only the ways of Bevy. When Bevy loads these files
itself, take the plugin out and nothing else changes.

- Components of your game work when they have `#[derive(Reflect)]` and `#[reflect(Component)]`.
- A list of values stands in a file as `wrensmith_loader::List(1, 2)`, because Bevy has no form for one yet. What belongs
  together, such as a name and its price, is a `wrensmith_loader::Pair("egg", 0.5)` in it.
- A scene can set resources, such as the background or one of your own with `#[reflect(Resource)]`. They stand on a thing
  with `wrensmith_loader::SceneSettings`. A setting belongs to its scene and goes with it.
- A part that the game does not know is left out. The log names the file and the line.
- A changed scene, model or picture shows at once and the game goes on, when you start it with the variable
  `WRENSMITH_FOLLOW=1`. Wrensmith sets it for you. Without it the game does no work for this. Nothing of Bevy is built
  again for it, as with the feature `file_watcher`.
- It brings our reader for text, and nothing that opens a window or draws. The types of Bevy for models come along,
  and every game in 2D or 3D has them anyway. It needs Rust 1.97.1, as Bevy 0.20 does.

It is a part of [Wrensmith](https://github.com/Vernum-Projecten/wrensmith), a desktop app for making games with
Bevy. A game does not need the app.

## Licence

MIT or Apache-2.0, as you like. The texts are in `LICENSE-MIT` and `LICENSE-APACHE`.
