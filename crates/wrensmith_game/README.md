<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# wrensmith_game

Shows the scenes of your game in [Wrensmith](https://github.com/Vernum-Projecten/wrensmith), a desktop app for making
games with Bevy. Your own components then have their fields in the inspector, and you see what your plugins draw.

```toml
[dependencies]
wrensmith_game = { version = "0.2", optional = true }

[features]
wrensmith = ["dep:wrensmith_game"]
```

```rust
fn main() {
    #[cfg(feature = "wrensmith")]
    wrensmith_game::view(LooksPlugin);

    App::new()
        .add_plugins((DefaultPlugins, LooksPlugin, PlayPlugin))
        .run();
}
```

`view` does nothing when you start the game yourself. Name only the plugins that draw, and keep the rules of the game in
others.

- It is never in the game that you give to others, because nobody turns the feature on there.
- It needs Bevy 0.20 and Rust 1.97.1.
- With sound in your game, add `"wrensmith_game/bevy_audio"` to the feature.

## Licence

MIT or Apache-2.0, as you like. The texts are in `LICENSE-MIT` and `LICENSE-APACHE`.
