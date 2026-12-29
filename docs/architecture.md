<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Architecture

This describes the planned design. A part that is built says so. The
[decisions](adr/README.md) hold the reasons.

## Overview

Wrensmith is a full game editor with an agent inside
([ADR 0017](adr/0017-full-editor.md)). You and the agent use the same commands on the
same files, and the app shows what the agent changed, with proof.

```mermaid
flowchart TB
  subgraph App["Wrensmith shell (GPUI)"]
    UI["Panels<br/>scene tree, inspector, code, assets, console, agent"]
    TERM["Agent terminal"]
    CHK["Checkpoints"]
    BLN["Blender bridge"]
    CTL["Local control endpoint"]
  end
  ED["Wrensmith engine (Bevy, no window)<br/>scene, 3D view, build and play"]
  CLI["Vendor CLI<br/>claude, codex or agy"]
  WMCP["Wrensmith MCP server"]
  GAME["The game<br/>own process"]
  BL["Blender<br/>own process"]
  FILES[("Project folder<br/>Rust, .bsn, .blend, .glb, Git")]
  RA["rust-analyzer<br/>own process"]
  IDE["Another code editor<br/>if you want one"]

  UI <-->|frames, input, scene data| ED
  TERM -->|starts in a pseudo-terminal| CLI
  CLI -->|stdio| WMCP
  WMCP -->|private socket| CTL
  CTL --> ED
  CTL --> CHK
  CTL --> BLN
  ED -->|builds, starts, streams| GAME
  BLN -->|starts| BL
  CLI --> FILES
  BL --> FILES
  ED --> FILES
  CHK --> FILES
  IDE --> FILES
  UI -->|language server protocol| RA
  RA --> FILES
```

The project folder is the shared truth. Every tool reads and writes ordinary
files, so any of them can be replaced.

## Parts

### Shell

The window the user sees is a GPUI app with components from GPUI Kit
([ADR 0010](adr/0010-gpui-shell.md)). It draws all panels, holds the terminal
and starts the engine.

### Code editor

A small editor built on the one in GPUI Kit, with the user's own `rust-analyzer` for
completion and errors ([ADR 0018](adr/0018-code-editor.md)). It starts
`rust-analyzer` only in a trusted project.

### Engine

The shell talks to it through a versioned protocol
([ADR 0012](adr/0012-process-protocol.md)). It is our own Bevy
process without a window ([ADR 0013](adr/0013-own-engine.md)). It owns the open
scene, draws the 3D view, and handles selection, editing and undo. The shell sends
it input and shows its frames. Only this crate uses Bevy, so a new Bevy version
has one place to land.

### Agent terminal

A terminal panel runs the vendor's CLI in a pseudo-terminal with the project as
its working directory. The starting point is the terminal of condr, listed
in the [reuse map](reuse.md), on the core of Alacritty
([ADR 0003](adr/0003-run-vendor-clis.md)).

An adapter describes each CLI: how to find it, how to read its version, how to
register an MCP server, and how it reports that it is working, waiting or finished.
An adapter is a small text file. The program itself knows no tool by name, so the
tools we ship and the ones a user adds work the same way. It contains no login code.
The app never starts a tool from an adapter file inside a project before the user
trusts that project, because such a file names a program to run.

A model on the user's own computer comes in the same way. Ollama, for example, starts a
coding tool with a local model through one command.

| CLI | Command | Project MCP file |
| --- | --- | --- |
| Claude Code | `claude` | `.mcp.json` |
| Codex CLI | `codex` | `.codex/config.toml` |
| Antigravity CLI | `agy` | `.agents/mcp_config.json` |

Wrensmith shows the change to an MCP file before writing it, and keeps the
entries that are already there. Each vendor's own trust and approval prompts
stay in place.

### MCP server

One server, `wrensmith`, gives every CLI the same tools
([ADR 0005](adr/0005-mcp-for-project-tools.md)). Scene edits use the same commands
as the interface, so you can undo them. Planned tools:

| Tool | Does |
| --- | --- |
| `scene_read`, `scene_edit` | Read the scene, and change it with undo |
| `play`, `stop`, `screenshot` | Run the game and look at it |
| `task_update`, `proof_add` | Report progress, and hand in proof |
| `project_info` | Reports the Bevy version, crates and conventions of the project |
| `world_read` | Reads resources, states and values of the running game with the time in the game, once or for some seconds |
| `world_measure` | Measures in the running game, such as distances and the height above the ground |
| `checks_run` | Runs the tests and the rules of the game |
| `build_errors` | Returns the last compiler errors as structured data |
| `game_output` | Returns recent output of the running game |
| `checkpoint_create`, `checkpoint_list`, `checkpoint_diff` | Work with checkpoints |
| `blender_export` | Exports a `.blend` file to glTF |
| `model_preview` | Renders a model from several angles |

Restoring a checkpoint is a user action in the app. The AI can only propose it.

The MCP button in the status bar shows this server, the connected tools and
what they may do. The app starts it with the project.

### Commands and undo

Every edit is a command, whoever makes it ([ADR 0020](adr/0020-commands-and-undo.md)).
The engine runs commands and keeps the list for undo. Menus, shortcuts, the command
palette and the MCP tools come from the same register.

### Changes while the game runs

Values go straight to the running game, changed assets are loaded again, and the code of
a system can be replaced. Other code changes need a build and a restart
([ADR 0025](adr/0025-hot-reload.md)). The engine and the game build on Bevy's own handles,
cameras, picking, reflection and Remote Protocol
([ADR 0024](adr/0024-bevy-first.md)).

### Background work

Builds, imports, exports, tests and AI tasks are jobs with a name, progress, a result
and a way to stop. The shell shows them in one list. No job blocks the window.

### Tools per area

Physics, controls, path finding, sound and the other areas each have one chosen
library behind one boundary ([ADR 0022](adr/0022-game-libraries.md)). Components from
the game's own code show in the inspector through Bevy's type information
([ADR 0023](adr/0023-extending.md)).

### Starting other programs

The crate `wrensmith_process` starts every other program: the AI tools, Cargo,
`rust-analyzer`, Blender, Git, the engine and what runs in the terminal
([ADR 0032](adr/0032-fixed-from-the-first-release.md)). It is built. The parts that use it
are not. A lint in `clippy.toml` refuses `std::process::Command` everywhere else.

- **Who decides.** An argument comes from our own source code, from the user, or it is the
  full path of a file. Text from a project does not fit in the type. A command of a project
  has its own type and starts only with a proof that holds the exact command the user saw.
  A value that the code marks as the user's choice is believed, so reviewers look at every
  `UserChoice::made_by_the_user`.
- **Environment.** At the start the app asks the login shell once, in the background and with
  a time limit of 15 seconds. When that fails, programs get the app's own environment with
  the usual folders for tools, and the app says so. On Windows it reads the present values
  from the registry. `Programs::refresh` asks again. The app calls it from a "Look again"
  button, and when its window comes to the front while a program is missing.
- **Finding.** A program is never taken from the project or the current folder, also not
  through a link. A batch file on Windows runs with `NoDefaultCurrentDirectoryInExePath`, so
  that `cmd.exe` does not look there either.
- **AppImage.** Every entry inside the image leaves the environment, in whichever variable it
  stands.
- **Ending.** On Windows a job object holds each program, and the system ends the job with
  the app. On macOS and Linux each program leads its own session. The app starts itself a
  second time as a guard, which ends the programs when the app is gone. A list on disk lets
  the next start find what was left when the guard was gone too. It shows them and ends
  nothing by itself. A process counts as ours only when its number and its start time match.
- **Terminal.** `alacritty_terminal` starts its program itself. `Programs::for_terminal` gives
  it the same program, arguments and environment, and `Programs::adopt` ends that program
  with the app.

What the system does not allow: a process that leaves its session and whose parent has ended
is not found on macOS and Linux, as with a server that puts itself in the background. An app
that is killed in the moment between a start and writing it down leaves that program running.
On Windows, a program without a window does not hear that it is asked to end. A program in
the terminal joins its job just after its start there, so a child from before that moment
stays outside.

### Game process

The game is the project's own Cargo binary, started as a child process. A
crash ends the game and leaves the editor running. The engine builds and
starts it, shows its frames and reads its live values.

### Blender bridge

The first form watches saved `.blend` files and exports them with Blender in
background mode. The export goes to a temporary file that replaces the old
`.glb` when it is complete. AI-driven modelling comes later through a separate
Blender add-on ([ADR 0006](adr/0006-blender-as-a-separate-process.md)).

### Tasks and proof

A task joins a goal, an AI session, the checkpoint before it and the proof after it.
The app gathers proof itself where it can: it runs the build and tests, takes the
pictures and lists the changes. A statement by the agent is kept apart from what the
app measured. Tasks are stored under `.wrensmith/`.

### Checkpoints

A checkpoint is a commit in a separate Git store that Wrensmith keeps outside the
project ([ADR 0007](adr/0007-git-checkpoints.md)). The project's own repository is
never written to.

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
  You->>CLI: "Make running cost more energy"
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
| `wrensmith_engine` | The engine process, and the only code that uses Bevy | Yes |
| `wrensmith_process` | Finding, starting, watching and ending every other program | No |
| `wrensmith_link` | Messages and frames between shell and engine | No |
| `wrensmith_project` | Project paths, folders, safe saving, [settings](settings.md) and window places | No |
| `wrensmith_desktop` | Logs, crash reports, noticing a crash, and one app at a time | No |
| `wrensmith_terminal` | Pseudo-terminal, terminal state and panel | No |
| `wrensmith_agents` | CLI adapters and MCP file edits | No |
| `wrensmith_lsp` | The connection to `rust-analyzer` | No |
| `wrensmith_task` | Tasks, their states and their proof | No |
| `wrensmith_checkpoint` | Checkpoints in Git | No |
| `wrensmith_blender` | Finding, starting and exporting from Blender | No |
| `wrensmith_mcp` | The MCP server and its tools | No |

The crates without Bevy or GPUI compile fast and are tested without a window. The
[engineering guide](engineering.md) shows which crate may use which.

## Files in a project

| Path | Holds | In Git |
| --- | --- | --- |
| `src/`, `Cargo.toml` | The game | Yes |
| `assets/*.bsn` | Scenes as text | Yes |
| `art/*.blend` | Blender sources | Yes, Git LFS advised |
| `assets/models/*.glb` | Exported models | Yes, Git LFS advised |
| `wrensmith.toml` | Shared project settings | Yes |
| `.wrensmith/` | Local state and build output | No |

Assets are referred to by path, as Bevy does, without id files beside them
([ADR 0021](adr/0021-project-data.md)).

## Versions

One Wrensmith release line supports one Bevy minor version. The first line
targets Bevy 0.20. A project records its
version in `wrensmith.toml`, and Wrensmith refuses to open a mismatch without
explaining it. A check compares our list of parts with each new Bevy, and rules move a project
along ([ADR 0036](adr/0036-follow-bevy.md)).
