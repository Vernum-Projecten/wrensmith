<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# Architecture

This describes the planned design. Nothing here is built. The
[decisions](adr/README.md) hold the reasons.

## Overview

```mermaid
flowchart TB
  subgraph App["Wrensmith shell (GPUI)"]
    UI["Panels<br/>scene tree, inspector, diffs"]
    TERM["Agent terminal"]
    CHK["Checkpoints"]
    BLN["Blender bridge"]
    CTL["Local control endpoint"]
  end
  ED["Wrensmith engine (Bevy, no window)<br/>Jackdaw plugins: scene, 3D view, play"]
  CLI["Vendor CLI<br/>claude, codex or agy"]
  JMCP["Jackdaw MCP server"]
  WMCP["Wrensmith MCP server"]
  GAME["The game<br/>own process"]
  BL["Blender<br/>own process"]
  FILES[("Project folder<br/>Rust, .bsn, .blend, .glb, Git")]
  IDE["Your code editor"]

  UI <-->|frames, input, scene data| ED
  TERM -->|starts in a pseudo-terminal| CLI
  CLI -->|stdio| JMCP
  CLI -->|stdio| WMCP
  JMCP -->|loopback| ED
  WMCP -->|private socket| CTL
  CTL --> CHK
  CTL --> BLN
  ED -->|builds, starts, streams| GAME
  BLN -->|starts| BL
  CLI --> FILES
  BL --> FILES
  ED --> FILES
  CHK --> FILES
  IDE --> FILES
```

The project folder is the shared truth. Every tool reads and writes ordinary
files, so any of them can be replaced.

## Parts

### Shell

The window the user sees is a GPUI app with components from GPUI Kit
([ADR 0010](adr/0010-gpui-shell.md)). It draws all panels, holds the terminal
and starts the engine.

### Engine

A Bevy process without a window, built from Jackdaw's `JackdawEditorPlugins`
([ADR 0002](adr/0002-build-on-jackdaw.md)). It owns the open scene and draws the
3D view. The shell sends it input and shows its frames. Wrensmith depends on
Jackdaw through one crate, `wrensmith_engine`, so an upstream change or a later
move to the official Bevy editor has one place to land.

### Agent terminal

A terminal panel runs the vendor's CLI in a pseudo-terminal with the project as
its working directory. The planned parts are `portable-pty` for the process and
`alacritty_terminal` for the terminal state; Wrensmith draws the cells itself.

An adapter describes each CLI: how to find it, how to read its version, and how
to register an MCP server. It contains no login code.

| CLI | Command | Project MCP file |
| --- | --- | --- |
| Claude Code | `claude` | `.mcp.json` |
| Codex CLI | `codex` | `.codex/config.toml` |
| Antigravity CLI | `agy` | `.agents/mcp_config.json` |

Wrensmith shows the change to an MCP file before writing it, and keeps the
entries that are already there. Each vendor's own trust and approval prompts
stay in place.

### MCP servers

Two servers run side by side ([ADR 0005](adr/0005-mcp-for-project-tools.md)):

- **Jackdaw's server** covers the scene, operators, play and screenshots.
  Scene edits land on the editor's undo stack.
- **Wrensmith's server** covers what Jackdaw lacks. Planned tools:

| Tool | Does |
| --- | --- |
| `project_info` | Reports the Bevy version, crates and conventions of the project |
| `build_errors` | Returns the last compiler errors as structured data |
| `game_output` | Returns recent output of the running game |
| `checkpoint_create`, `checkpoint_list`, `checkpoint_diff` | Work with checkpoints |
| `blender_export` | Exports a `.blend` file to glTF |
| `model_preview` | Renders a model from several angles |

Restoring a checkpoint is a user action in the app. The AI can only propose it.

### Game process

The game is the project's own Cargo binary, started as a child process. A
crash ends the game and leaves the editor running. Jackdaw provides the build,
the launch, the frame stream and the live values.

### Blender bridge

The first form watches saved `.blend` files and exports them with Blender in
background mode. The export goes to a temporary file that replaces the old
`.glb` when it is complete. AI-driven modelling comes later through a separate
Blender add-on ([ADR 0006](adr/0006-blender-as-a-separate-process.md)).

### Checkpoints

A checkpoint is a Git commit under `refs/wrensmith/checkpoints/`, written with a
temporary index ([ADR 0007](adr/0007-git-checkpoints.md)). The user's branch,
index and history do not change.

## The main loop

```mermaid
sequenceDiagram
  actor You
  participant CLI as Vendor CLI
  participant W as Wrensmith
  participant G as Game
  You->>W: Start an AI session
  W->>W: Record a checkpoint
  W->>CLI: Start in the terminal
  You->>CLI: "Make fast creatures use more energy"
  CLI->>CLI: Edit Rust files
  CLI->>W: Play
  W->>W: cargo build
  alt The build fails
    W-->>CLI: Compiler errors
    CLI->>CLI: Correct the code
  else The build succeeds
    W->>G: Start
    CLI->>W: Screenshot and output
    W-->>CLI: Image and log lines
  end
  CLI-->>You: Result
  You->>W: Keep it, or restore the checkpoint
```

## Planned crates

| Crate | Holds | Depends on Bevy |
| --- | --- | --- |
| `wrensmith` | The GPUI shell: window, panels and theme | No |
| `wrensmith_engine` | The engine process, and the only code that touches Jackdaw | Yes |
| `wrensmith_link` | Messages and frames between shell and engine | No |
| `wrensmith_terminal` | Pseudo-terminal, terminal state and panel | No |
| `wrensmith_agents` | CLI adapters and MCP file edits | No |
| `wrensmith_checkpoint` | Checkpoints in Git | No |
| `wrensmith_blender` | Finding, starting and exporting from Blender | No |
| `wrensmith_mcp` | The MCP server and its tools | No |

The crates without Bevy compile fast and are tested without a window.

## Files in a project

| Path | Holds | In Git |
| --- | --- | --- |
| `src/`, `Cargo.toml` | The game | Yes |
| `assets/*.bsn` | Scenes as text | Yes |
| `art/*.blend` | Blender sources | Yes, Git LFS advised |
| `assets/models/*.glb` | Exported models | Yes, Git LFS advised |
| `wrensmith.toml` | Shared project settings | Yes |
| `.wrensmith/`, `.jackdaw/` | Local state and build output | No |

## Versions

One Wrensmith release line supports one Bevy minor version. The first line
targets Bevy 0.20 and Jackdaw's `release-0.20` branch. A project records its
version in `wrensmith.toml`, and Wrensmith refuses to open a mismatch without
explaining it.
