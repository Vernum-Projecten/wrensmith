<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0023: Extending the editor without foreign code in the app

Status: proposed, 2026-12-29. Decided when a component from a game's own code shows in
the inspector. [ADR 0046](0046-engine-with-the-game.md) changed points 2 and 3 on 2026-12-30.

## Context

Unity and Godot let a project add its own panels and tools. In both, that code runs
inside the editor, and a mistake can stop it. Rust has no stable way to load compiled
code into a running app.

## Decision

1. Add-ons are ordinary Rust crates that a project lists in `Cargo.toml`.
2. A component appears in the inspector through Bevy's own type information. It comes from the view that is
   built with the game, and from what that view wrote down when it cannot run. Range, unit and help
   text come from the notes that Bevy itself reads, which arrive with 0.21.
3. What an add-on draws shows in the 3D view when the game names its plugin for the view. An add-on can also bring
   templates, shapes for the add menu, commands and handles. The view describes these as data, and
   Wrensmith shows them.
4. No code from a project or add-on runs in the shell.
5. Other programs can use the MCP server, with the permissions that you set.
6. Wrensmith has no shop. It searches crates.io and shows the version, licence and
   Bevy support before you add something.

## Consequences

- A broken add-on can stop the game and the view. The editor stays open, and our own engine shows the scene.
- An add-on cannot draw a completely free panel. If people need that, a new record
  decides it.
- The app has to download from crates.io when you search. Nothing is sent before that.
