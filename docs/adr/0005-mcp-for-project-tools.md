<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# 0005: Offer project tools over MCP

Status: proposed, 2026-12-29. Spike S3 decides.

## Context

The three CLIs all support local MCP servers over standard input and output.
Jackdaw already has a server for the scene and play mode.

## Decision

Register Jackdaw's server unchanged and add a small Wrensmith server for
checkpoints, Blender, build errors and game output. Tools have narrow, typed
inputs. Wrensmith's server reaches the app through a private socket or named
pipe.

## Consequences

- One set of tools serves every vendor.
- Two entries appear in the CLI's MCP list. A single combined server would hide
  that and would have to follow every Jackdaw change.
- Too many tools cost the AI context. S3 measures this.
- Restoring a checkpoint stays with the user.
