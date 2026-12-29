<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0006: Keep Blender a separate program

Status: proposed, 2026-12-29. Spike S5 decides. The licence was checked the same
day.

## Context

Blender is the modelling and sculpting tool. It is GPL software with a Python
interface. Current AI handles simple props better than detailed characters, so
people keep working in Blender by hand.

## Decision

Use the Blender the user installed, and exchange files.

1. Export saved `.blend` files to `.glb` in background mode.
2. Later, offer an optional add-on that lets the AI work in an open Blender
   through typed tools. Running free-form Python needs the user's approval each
   time.

Python that uses Blender's `bpy` module lives in its own folder with its own
licence, GPL-3.0-or-later. Blender asks for a GPL compliant licence on every published
script that uses its Python interface, and its extension site asks for exactly this
one. Sources are in the [research](../research.md#blender-licence).

## Consequences

- Wrensmith's Rust code keeps its own licence
  ([ADR 0015](0015-dual-licence.md)), as a separate program.
- A `.blend` file and everything else a user makes in Blender belongs to that user.
- glTF carries meshes, materials and animations. Blender-only effects need
  baking.
- Existing community Blender MCP servers can be used meanwhile, at the user's
  choice.
