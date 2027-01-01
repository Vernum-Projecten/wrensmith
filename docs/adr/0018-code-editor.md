<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0018: A small code editor inside Wrensmith

Status: accepted, 2026-12-29. Changes one consequence of
[ADR 0001](0001-scope.md), which declined a built-in code editor.
[ADR 0057](0057-places-at-the-left.md) replaces the message box of point 4: you write in the prompt of the tool itself.

## Context

Games in Wrensmith are written in Rust. Sending people to another program for every
small change breaks the flow, and they lose sight of the running game. The owner
asked for a small editor that fits the look of the app, and suggested Zed's.

Zed's `editor`, `language`, `project` and `lsp` crates are under GPL-3.0-or-later.
Building them in would put Wrensmith as a whole under the GPL, against
[ADR 0014](0014-reuse.md) and [ADR 0015](0015-dual-licence.md).

GPUI Kit 1.2.0 has its own code editor under Apache-2.0. It has places to connect
completion, hover help, definitions, rename, signature help, inlay hints and code
actions. Sources are in the [research](../research.md#code-editing).

## Decision

1. Use GPUI Kit's `Editor` for Rust, TOML, WGSL and scene files. Bevy 0.20 writes its own
   shaders in WESL, so those files open too (added 30 December 2026).
2. Start the `rust-analyzer` from the user's Rust toolchain as a separate process,
   and connect it to the editor through the Language Server Protocol.
3. Keep it small: open, edit, save, search, completion, errors in the text, go to
   definition, rename and formatting. A debugger and editor extensions are left to
   other editors. Git has its own small view ([ADR 0019](0019-complete-product.md)).
4. The game keeps running beside the code, and the message box for the agent works on
   selected code.
5. Any other editor still works on the same files. The user can choose one to open
   files in.

## Consequences

- We write the part that talks to `rust-analyzer`.
- `rust-analyzer` runs a project's build scripts and macros, so it starts only in a
  trusted project.
- It also uses much memory in a Bevy project. The first version measures how much.
- An open file can change through the agent. Unsaved edits are never overwritten
  (SAV-4).
