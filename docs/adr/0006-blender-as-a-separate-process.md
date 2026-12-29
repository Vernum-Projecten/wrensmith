<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0006: Keep Blender a separate program

Status: proposed, 2026-12-29. Spike S5 and a licence check decide.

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
licence, expected to be GPL-3.0-or-later. Confirm this with Blender's licence
page before any such script is written.

## Consequences

- Wrensmith's Rust code keeps its own licence
  ([ADR 0015](0015-dual-licence.md)), as a separate program.
- glTF carries meshes, materials and animations. Blender-only effects need
  baking.
- Existing community Blender MCP servers can be used meanwhile, at the user's
  choice.
