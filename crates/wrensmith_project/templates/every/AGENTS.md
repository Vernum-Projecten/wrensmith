# {{title}}

A game in Rust, made with [Bevy](https://bevy.org) {{bevy}}.

## Commands

- `cargo run` builds and starts the game. The first build takes minutes.
- `WRENSMITH_FOLLOW=1 cargo run` also shows a saved scene, model or picture in the running game at once. In PowerShell it is
  `$env:WRENSMITH_FOLLOW = 1; cargo run`. Wrensmith sets this by itself. It changes nothing in the build.
- `cargo run --features dev` builds faster after a change. Never use it for a game that others get.
- `cargo check` finds mistakes in the code without building the game.
- `cargo test` runs the tests.

## Where things are

- `src/lib.rs` starts the game, and the code of the game goes there or in a module of it.
- `src/main.rs` only calls that. A phone starts the library and has no `main.rs`, so nothing else belongs in it.
- `assets/` holds scenes, models, pictures and sounds. Bevy looks there.
- `assets/scenes/first.bsn` is the scene that the game opens with. The Wrensmith editor changes these
  files, and `wrensmith_loader` reads them in the game. Components of the game need
  `#[derive(Component, Reflect, Default)]` and `#[reflect(Component, Default)]` to stand in one.
- A scene can set resources, such as its background or a resource of the game with `#[reflect(Resource, Default)]`. They stand
  beside `wrensmith_loader::SceneSettings` on one thing of the file, and are as before when the scene goes.
- The name of the game stands in `src/lib.rs`, as the title of its window, and in `Cargo.toml` under
  `[package.metadata.wrensmith]`, for the Wrensmith editor.
- `wrensmith.toml` holds settings of the Wrensmith editor. Leave the `id` in it as it is.

## Working on it

- Bevy changes a lot between versions. Use the documentation of the version above:
  <https://docs.rs/bevy/{{bevy}}> and
  <https://github.com/bevyengine/bevy/tree/v{{bevy}}/examples>.
- Run `cargo check` after a change, and start the game to see it.
