<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0013: Our own engine process, with Jackdaw libraries as parts

Status: accepted, 2026-12-29. Replaces [ADR 0002](0002-build-on-jackdaw.md).
[ADR 0024](0024-bevy-first.md) adds that Bevy's own parts come first, such as its
handles, cameras and picking. [ADR 0041](0041-no-jackdaw.md) replaces the table of crates and the
fallback: no crate of Jackdaw is left.

## Context

ADR 0002 ran Jackdaw's whole editor inside the engine. Two things changed since.
The shell now draws every panel itself, so Jackdaw's interface would go unused.
The owner also wants Wrensmith to be its own product, with one MCP server.

Jackdaw does much of the same job: a Bevy scene editor with play mode. The overlap
is real, and size is no reason to avoid it. The reason is how it is put together.
Its editor core has about 176,000 lines, and by a rough count 56% of them stand in
files that build or touch its own Bevy interface. The scene logic and the interface
are often in the same file, so running it without its interface means carrying and
working around that code. Jackdaw's small crates do not have this problem.

## Decision

Wrensmith writes its own engine process on plain Bevy. It owns the scene, the 3D
view, selection, editing, undo, building and play.

It may use a small Jackdaw crate when that saves real work, like any other
dependency:

| Crate | For | Needs from Jackdaw |
| --- | --- | --- |
| `jackdaw_bsn` | Reading and writing `.bsn` scenes | Nothing |
| `jackdaw_commands` | Undo and redo | Nothing |
| `jackdaw_geometry`, `jackdaw_select`, `jackdaw_snap` | Shapes, selection and snapping | Only each other |
| `jackdaw_pie_protocol` | Frames and input between game and editor | Nothing |
| `jackdaw_terrain` | Terrain tools, later | Two small crates |

Its editor is not a dependency. Parts of its code that have no interface in them,
such as gizmos, brushes, prefabs and play mode, may be copied and adapted under
[ADR 0014](0014-reuse.md). That is allowed by its licence and saves months.

## Consequences

- Wrensmith decides its own behaviour, pace and look.
- The engine starts smaller and is easier to understand.
- Wrensmith has to build what Jackdaw's editor would have given: gizmos, the
  component data for the inspector, asset handling and the build and play flow.
  This is the price, and it is a large one. Starting from Jackdaw's logic
  lowers it.
- Each borrowed crate sits behind a Wrensmith type, so it can be replaced when
  Bevy ships its own version. Bevy plans its own `.bsn` file support.
- Wrensmith differs where it matters to its users: the AI loop, checkpoints, the
  Blender round trip and its own interface.
- Spike S1 tests the 3D view. If building the editing side turns out slower than
  expected, running Jackdaw's editor inside the engine is the fallback.
