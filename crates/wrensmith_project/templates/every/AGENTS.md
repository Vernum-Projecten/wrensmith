# {{name}}

A game in Rust, made with [Bevy](https://bevy.org) {{bevy}}.

## Commands

- `cargo run` builds and starts the game. The first build takes minutes.
- `cargo run --features dev` builds faster after a change. Never use it for a game that others get.
- `cargo check` finds mistakes in the code without building the game.
- `cargo test` runs the tests.

## Where things are

- `src/main.rs` starts the game.
- `assets/` holds pictures, models, sounds and scenes. Make it when you need it. Bevy looks there.
- `wrensmith.toml` holds settings of the Wrensmith editor. Leave the `id` in it as it is.

## Working on it

- Bevy changes a lot between versions. Use the documentation of the version above:
  <https://docs.rs/bevy/{{bevy}}> and
  <https://github.com/bevyengine/bevy/tree/v{{bevy}}/examples>.
- Run `cargo check` after a change, and start the game to see it.
