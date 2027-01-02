<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The library that loads scenes in a game

- It runs inside the game of a person. A scene file with a mistake never stops the game: the part is left out, and the log
  names the file and the line.
- When it gets a component or a resource with `Reflect`, or reads a part of Bevy in another way, run the tool that holds
  our list against Bevy. The job `bevy` at GitHub does the same:

  ```sh
  cd tools/bevy-values
  cargo run --locked -- check
  ```

  Put a new one into `data/bevy/parts.toml`: as a `part` when people add it, or in `not_offered` with the reason. Then run
  `cargo run --locked -- save`, and `check` again. The tool builds all of Bevy, so give it a build folder of its own with
  `CARGO_TARGET_DIR`, and delete that afterwards.
