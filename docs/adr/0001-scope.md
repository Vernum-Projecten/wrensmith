<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0001: A workspace around Bevy, with no new engine

Status: accepted, 2026-12-29. [ADR 0017](0017-full-editor.md) and
[ADR 0019](0019-complete-product.md) widen what we build: Wrensmith is a complete
editor. The rest stands: Bevy is the engine, Blender models, and Rust is the game's
language.

## Context

The wish is an app with the role Unreal Engine's editor has, built on Bevy, with
AI and Blender beside it. Unreal is the work of a large company over decades.
Bevy, Blender, code editors and AI CLIs already cover most of the parts.

## Decision

Wrensmith connects those parts and builds only what is missing: the AI loop,
the Blender round trip, checkpoints, project setup and one signed installer.
Rust code is the way to write game logic. The viewport and inspector are there
to look, place and adjust.

## Consequences

- Users need a Rust toolchain, and Blender for modelling.
- Requests for visual scripting are declined. A built-in code editor was declined
  too, until [ADR 0018](0018-code-editor.md).
