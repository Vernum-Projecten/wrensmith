<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0005: Offer project tools over MCP

Status: proposed, 2026-12-29. Spike S3 decides.

## Context

The three CLIs all support local MCP servers over standard input and output.
An earlier plan also registered Jackdaw's MCP server. ADR 0013 removed its editor
from the design.

## Decision

Offer one MCP server, `wrensmith`, for everything: the scene, play, screenshots,
build errors, game output, checkpoints and Blender. Tools have narrow, typed
inputs. The server reaches the app through a private socket or named pipe.

The user sets what AI tools may do per kind of action, for all vendors at once (AI-14).
The status bar shows the server's state (AI-13).

## Consequences

- One set of tools serves every vendor.
- The user sees one entry in the CLI's MCP list, and one place to turn it off.
- Scene tools use the same commands as the interface, so undo covers AI edits.
- Too many tools cost the AI context. S3 measures this.
- Restoring a checkpoint stays with the user.
