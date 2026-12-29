<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0002: Build the engine process on Jackdaw

Status: replaced by [ADR 0013](0013-own-engine.md), 2026-12-29.

## Context

Wrensmith needs a viewport, inspector, scene format and play mode. Jackdaw has
all four under a compatible licence, along with an MCP server. Bevy's own editor
has no release date.

## Options

1. **Write an editor.** Full control, and years of repeated work.
2. **Ship a Jackdaw extension.** Least code. Users install two things, and
   Wrensmith cannot decide the first-run experience or the signing.
3. **Compose a program from Jackdaw's plugins.** Jackdaw documents this route for
   custom editors. Wrensmith owns the program and shares the editor code.
4. **Fork Jackdaw.** Full control at the price of merging a fast-moving project.

## Decision

Option 3, on Jackdaw's stable releases for Bevy 0.20. General editor fixes go
upstream. All use of Jackdaw stays inside `wrensmith_engine`. The interface
around it is a separate decision, [ADR 0010](0010-gpui-shell.md).

## Consequences

- The work starts at the parts nobody has built.
- Wrensmith inherits Jackdaw's bugs and pace.
- Jackdaw's own panels go unused, so the shell needs a scene tree and inspector.
- Talk to Jackdaw's maintainer early. Some of this may belong upstream.

If S1 fails, a companion window beside an unmodified Jackdaw is the fallback.
