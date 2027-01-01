<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0025: Changes reach the running game as fast as they can

Status: proposed, 2026-12-29. Spike S6 decides the part about Rust code.

## Context

Compiling Rust takes time, and a restart loses your place in the game. Bevy can reload
changed assets while the game runs. It also supports replacing the code of systems in a
running game, through Subsecond from the Dioxus project. That support is experimental.
According to its documentation it works only in the crate that holds `main.rs`, and a
changed struct can crash the game.

## Decision

Wrensmith uses the fastest way that is safe for each kind of change:

| Change | How it reaches the game | What you lose |
| --- | --- | --- |
| A value in the inspector | Sent to the running game | Nothing |
| A model, image, sound, material, shader or scene | The file is loaded again | Nothing |
| The body of a system | The code is replaced while the game runs | Nothing |
| A struct, a new component, `Cargo.toml` | Build, start again, and go back to the same place | A few seconds |

1. The app decides which way applies and says so after each save: live, or restarted.
   It never leaves you guessing which code is running.
2. When it is unsure, it restarts. A crash after a replacement starts the game again
   with a normal build.
3. Going back to the same place means that the camera, the scene and the components
   that can be saved are put back.
4. The replacement of code can be turned off per project, and the first version works
   without it.
5. Projects made by Wrensmith get Bevy's settings for fast development builds.
   The game stands in a library, because a phone starts it that way ([ADR 0046](0046-engine-with-the-game.md)). Replacing
   code waits until Subsecond can do that in a library beside the program. Version 0.7.10 cannot.
6. An agent uses the same ways. The proof of a task always comes from a normal build.

## Consequences

- Replacing code needs a second tool, `dioxus-cli`, or our own use of the same
  libraries. S6 compares them.
- Loading `.bsn` scenes again depends on the loader we choose. The engine has its own way
  ([ADR 0042](0042-scene-document.md)). The game itself needs one too.
- The times on the screens in the design are examples. S6 measures real ones.
