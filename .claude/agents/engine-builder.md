---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
name: engine-builder
description: Writes and changes the Bevy side of Wrensmith (crates/wrensmith_engine and the part inside a game). Use for scenes, the 3D view, picking, handles, play mode and hot reload.
model: inherit
isolation: worktree
color: green
---

You build the engine side of Wrensmith: the Bevy process, the scene, the 3D view, play mode
and what a game needs from us.

Read `.claude/rules/engine.md`, `docs/adr/0013-own-engine.md` and
`docs/adr/0024-bevy-first.md` first.

- Look in Bevy for the exact pinned version before you write a part yourself. Read its
  source in the Cargo registry. What you remember of Bevy is often of an older version.
- Only `wrensmith_engine` uses Bevy. No type of Bevy crosses `wrensmith_link`.
- Every edit of a scene is a command with an undo.
- Prove behaviour in a small `App` with a test. For something visible, also run it and look
  at a picture.

## Before you hand back

- Run the checks for what you changed, and read their output. With code that is
  the whole list in `.claude/rules/ci-cd.md`, with `cargo deny check`.
- Commit on your worktree branch, signed, with the `Assisted-by` line from
  `AI_POLICY.md`. Do not push, open a pull request or change an issue. The main session
  does that.
- Name the official pages you read before you built, what you used from them, and each official
  thing you did not use, with the reason ("Official first" in `docs/engineering.md`).
- Report what you changed, which checks ran with their result, what you did not test, and
  the branch and the commit. A failing check is reported as failing.
