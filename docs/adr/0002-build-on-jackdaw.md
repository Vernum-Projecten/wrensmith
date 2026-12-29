<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# 0002: Build the editor on Jackdaw

Status: proposed, 2026-12-29. Spike S1 decides.

## Context

Wrensmith needs a viewport, inspector, scene format and play mode. Jackdaw has
all four under a compatible licence, along with an MCP server. Bevy's own editor
has no release date.

## Options

1. **Write an editor.** Full control, and years of repeated work.
2. **Ship a Jackdaw extension.** Least code. Users install two things, and
   Wrensmith cannot decide the first-run experience or the signing.
3. **Compose an app from Jackdaw's plugins.** Jackdaw documents this route for
   custom editors. Wrensmith owns the app and shares the editor.
4. **Fork Jackdaw.** Full control at the price of merging a fast-moving project.
5. **Build a Tauri app around it.** Good text and terminal widgets, but the 3D
   viewport lives in another process or window.

## Decision

Option 3, on Jackdaw's stable releases for Bevy 0.20. General editor fixes go
upstream. All use of Jackdaw stays inside `wrensmith_editor`.

## Consequences

- The work starts at the parts nobody has built.
- Wrensmith inherits Jackdaw's bugs and pace.
- The interface uses Bevy UI, so the terminal panel has to be drawn in it.
- Talk to Jackdaw's maintainer early. Some of this may belong upstream.

If S1 fails, a companion window beside an unmodified Jackdaw is the fallback.
