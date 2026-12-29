<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0016: Agent first, with hands-on control beside it

Status: replaced by [ADR 0017](0017-full-editor.md), 2026-12-29

## Context

The first design was a scene editor with an AI terminal beside it. Developers now
hand whole tasks to agents. Cursor 3 added a window built around agents and kept
its editor beside it. Google made Antigravity 2.0 an agent app apart from its
IDE. Sources are in the [research](../research.md#agent-first-apps).

Games add something those tools do not cover. Code that compiles can still be a
bad game. Someone has to see it, play it and judge how it feels.

## Decision

The main object in Wrensmith is a task, and the main view is the running game.

1. **You say what you want.** A task is a goal given to one AI session.
2. **The agent does the work and shows proof.** It builds, plays, tests and brings
   back pictures, results and the list of changes.
3. **You play and judge.** Accept it, ask for a change by pointing at something in
   the game, or go back.

Hands-on control comes in layers, each useful alone:

| Layer | You can | Order |
| --- | --- | --- |
| Point | Click something in the game and tell the agent about it | First |
| Tune | Change values such as speed or colour while playing, and keep them | First |
| Place | Move, rotate, copy and delete things in the scene | Next |
| Build | Terrain, prefabs and the wider editor | Later |
| Code | Open the file in your own editor, at any time | First |

A change by hand and a change by an agent use the same commands, undo and files.

The conversation starts as the vendor's own CLI in the terminal
([ADR 0003](0003-run-vendor-clis.md)). Wrensmith learns what the agent does from
its MCP server, and from the CLI's hooks where the user allows them. A
conversation view drawn by Wrensmith can follow, using the interfaces the CLIs
document for other programs. It then needs its own decision record.

## Consequences

- The first release needs much less editor, and that was the most expensive part.
- Proof becomes the most important feature. Without it, agent first means trusting
  text.
- Taste stays with people. An agent can show that a jump works. Whether it feels
  good is decided by playing.
- Everything in a game has to be readable and changeable as text or through a tool,
  or an agent cannot work on it.
- Someone without an AI can play, tune and use checkpoints. They miss the main
  point until the editing layers are there.
- Several agents at once need separate copies of the project, and each copy
  compiles Bevy. One task at a time comes first.
