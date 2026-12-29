<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0023: Extending the editor without foreign code in the app

Status: proposed, 2026-12-29. Decided when a component from a game's own code shows in
the inspector.

## Context

Unity and Godot let a project add its own panels and tools. In both, that code runs
inside the editor, and a mistake can stop it. Rust has no stable way to load compiled
code into a running app.

## Decision

1. Add-ons are ordinary Rust crates that a project lists in `Cargo.toml`.
2. A component appears in the inspector through Bevy's own type information. Short
   notes in the code set its range, unit, help text and group.
3. An add-on can bring templates, shapes for the add menu, commands and handles. The
   game process describes them as data, and Wrensmith draws them.
4. No code from a project or add-on runs in the shell.
5. Other programs can use the MCP server, with the permissions that you set.
6. Wrensmith has no shop. It searches crates.io and shows the version, licence and
   Bevy support before you add something.

## Consequences

- A broken add-on can stop the game process, and the editor stays open.
- An add-on cannot draw a completely free panel. If people need that, a new record
  decides it.
- The app has to download from crates.io when you search. Nothing is sent before that.
