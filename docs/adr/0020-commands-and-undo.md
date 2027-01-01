<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0020: Every edit is a command

Status: proposed, 2026-12-29. Decided when the first scene edit works in phase 1. The owner decided on
2026-12-30 that it is code of our own ([ADR 0041](0041-no-jackdaw.md)). `wrensmith_scene` has the commands and the list for scenes, and
[ADR 0042](0042-scene-document.md) says how. [ADR 0048](0048-scenes-in-the-app.md) changed point 2 on
2026-12-30: the app runs them, and the engine does no more. `wrensmith_desk` does it for every scene that the app opens.
Since 2027-01-01 the 3D view edits scenes this way, for 0.2.0.

## Context

The mouse, the inspector, menus, the command palette, shortcuts and an agent can all
change the same scene. Undo has to work for all of them (SAV-1). Adding undo to a
finished editor means changing every tool, so the model has to be there first.

## Decision

1. Every edit is a command with a name, readable text, its targets, its author, and
   what it needs to be undone.
2. The app runs commands and keeps the list, outside of the engine. The interface and the MCP
   server send the same commands and have no other way to change a scene. Until 2026-12-30 this point said
   that the engine does it. The engine runs code of the game too, and its crash would have taken the
   scene along ([ADR 0048](0048-scenes-in-the-app.md)).
3. A command works on one or many entities. Selecting several things needs no special
   path.
4. Commands can be grouped. Dragging is one step, and so is one tool call of an agent.
5. A changed code or asset file is a step too. Undo puts the old content back only if
   the file has not changed since.
6. Values changed while playing join the list when you keep them.
7. Each open scene has its own undo list, so undo in one scene never changes another file.
   The owner decided this on 2026-12-30 ([ADR 0042](0042-scene-document.md)). Edits outside a
   scene, such as the settings of the project and the files of point 5, get a list of their
   own and never go into the list of a scene. Values from point 6 go into the list of their
   scene. The list of a scene is kept for recovery after a crash. Checkpoints remain the way back over
   a longer time ([ADR 0007](0007-git-checkpoints.md)).

## Consequences

- Menus, shortcuts, the palette and the MCP tools can be made from one register.
- A tool that writes to the scene directly is a defect. A test compares the scene
  before a command with the scene after its undo.
- An action that cannot be undone, such as a build, is a task and has no place in
  the list.
