<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0017: A full game editor with the agent inside

Status: accepted, 2026-12-29. Replaces [ADR 0016](0016-agent-first.md).
[ADR 0033](0033-open-what-you-change.md) replaces the modes.
[ADR 0057](0057-places-at-the-left.md) replaces the message box of point 3: you write in the prompt of the tool itself.

## Context

ADR 0016 put tasks and the conversation at the centre and moved the editing tools to
later. The first designs that followed from it looked like a chat app with a
picture of a game. The owner rejected them: the assets, the scene and the other
things every game maker expects were missing.

Unreal Engine, Unity, Godot and Roblox Studio share a base: a scene tree, a 3D view
with transform handles, a properties panel, an asset browser, a console and play
controls. Roblox puts its assistant in a panel beside these. Sources are in the
[research](../research.md#game-editors).

## Decision

1. **Wrensmith is a full game editor.** You can make a whole game by hand.
2. **The agent works inside that editor.** It uses the same commands, undo and files
   as you do, and its changes show in the scene tree, the inspector and the files.
3. **Select something and talk about it.** Selecting one or more things opens a
   small message box beside them, with the selection attached. It works on entities,
   assets, components, bones and console messages.
4. **All values live in the inspector.** It shows every component. There is no
   second window with a few chosen values.
5. **Proof stays.** Results measured by the app stay apart from what an agent says,
   and you keep or undo each change.

## What S3 found about proof

Three goals were given to Claude Code on 2026-12-29. A checker that it could not see
measured the results afterwards ([ADR 0005](0005-mcp-for-project-tools.md)).

- Nothing it claimed turned out to be false. In the hill goal our checker measured a gap of
  5 cm below the middle of the feet, and Claude Code claimed 5 mm at the nearest point of the
  round foot. Both fit together. Proof has to say how it was measured.
- Asking for "what I did not check" worked well. Every proof had an honest answer, such as
  "heights were read at two moments".
- The three runs are too few to say that an agent is always right. Proof measured by the
  app stays apart from what the agent says.
- A check is tried on the game before the change first, where it must fail. This showed
  that our checker could say no.

## Consequences

- The scene tree, transform tools, inspector and asset browser move to the first
  release. This is much more work than ADR 0016 planned, and phase 1 takes longer.
- Terrain and animation tools follow. The window has a place for them from the
  start, as modes.
- Jackdaw's libraries for selection, snapping, terrain and animation become more
  valuable. [ADR 0013](0013-own-engine.md) still holds.
- Someone without an AI gets a complete product.
