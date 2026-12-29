<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0005: Offer project tools over MCP

Status: accepted, 2026-12-29, on the results of spike S3 with Claude Code. It is decided again
if the test with [the other tools](https://github.com/Vernum-Projecten/wrensmith/issues/84) fails.

## Context

The three CLIs all support local MCP servers over standard input and output.
An earlier plan also registered Jackdaw's MCP server. ADR 0013 removed its editor
from the design.

## Decision

Offer one MCP server, `wrensmith`, for everything: the scene, play, screenshots,
build errors, game output, checkpoints and Blender. Tools have narrow, typed
inputs. The server reaches the app through a private socket or named pipe.

The user sets what AI tools may do per kind of action, for all vendors at once (AI-14).
The status bar shows the server's state and the number of connections (AI-13).

## What S3 found

Tested on 2026-12-29 on macOS with Claude Code 2.1.358 and Opus 5.6. It got ten tools
of ours to build, play, look, read values and hand in proof, and no command line. Each goal
ran once, in a small game.

| Goal | Time | Tool calls | Checked by us |
| --- | --- | --- | --- |
| A red creature, twice as big, that never touches another | 80 s | 22 | All passed |
| Energy that runs out, and plants that give it back | 111 s | 37 | All passed |
| A hill that creatures walk over with their feet on the ground | 255 s | 47 | All passed |

- The tool list costs Claude Code about 200 tokens when it loads tools as needed, and
  about 1,000 when it loads them all. Ten tools are no problem.
- Missing was a tool to run tests. Claude Code named this itself. `checks_run` fills it.
- Missing was a way to follow values over time. In one goal it read the world ten times,
  and worked out the time from an angle. `world_read` needs the time in the game, and a way
  to record values for some seconds.
- Missing was a way to measure distance to the ground. Claude Code wrote measuring code in
  the game for it, and removed it afterwards.

Codex, Antigravity and a local model still have to be tested.

## Consequences

- One set of tools serves every vendor.
- The user sees one entry in the CLI's MCP list, and one place to turn it off.
- Scene tools use the same commands as the interface, so undo covers AI edits.
- Too many tools cost the AI context. S3 measured it for ten tools.
- Restoring a checkpoint stays with the user.
