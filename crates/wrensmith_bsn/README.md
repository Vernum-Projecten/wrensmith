<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# wrensmith_bsn

Reads the text of a Bevy scene file (`.bsn`) into a tree, with the line of each mistake. It uses no part of Bevy
and knows no type of a game.

```rust
let scene = wrensmith_bsn::read("#Door Size(2.0)")?;
assert_eq!(scene.things.len(), 1);
```

It has limits for the size of the text, for the parts in it and for brackets inside each other, so a file from
somebody else cannot fill the memory or end the program.

To load scenes in a game, use [`wrensmith_loader`](https://github.com/Vernum-Projecten/wrensmith/tree/main/crates/wrensmith_loader).
Both are parts of [Wrensmith](https://github.com/Vernum-Projecten/wrensmith), a desktop app for making games with
Bevy.

## Licence

MIT or Apache-2.0, as you like. The texts are in `LICENSE-MIT` and `LICENSE-APACHE`.
