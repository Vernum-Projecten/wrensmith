<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# Requirements

"Must" marks what the first public release needs. "Should" marks what follows
it. Each requirement has an id that issues and tests refer to.

## Who it is for

- **The developer with an AI subscription** writes or reads Rust and wants the
  AI to see the running game.
- **The solo game maker** wants to go from an idea to a playable prototype and
  is willing to work with real code.

Someone who wants to make games without any code is better served by another
tool.

## Goals

- An AI can complete the whole loop: edit, build, play, look, correct.
- A person can see and undo everything the AI did.
- Every project keeps working when Wrensmith is uninstalled.

## Non-goals

- A new game engine or renderer. Bevy does that.
- A code editor that competes with RustRover, VS Code or Zed.
- A modelling or sculpting tool. Blender does that.
- Visual scripting.
- An AI service, AI accounts or resold model access.

## Functional requirements

### Projects

| Id | Level | Requirement |
| --- | --- | --- |
| PRJ-1 | Must | Create a Bevy project from a template that builds and runs unchanged with `cargo run`. |
| PRJ-2 | Must | Open an existing Cargo project that uses a supported Bevy version. |
| PRJ-3 | Must | Check for the Rust toolchain and system libraries, and say how to install what is missing. |
| PRJ-4 | Must | Ask whether a project is trusted before running any of its code. |
| PRJ-5 | Must | Open a file and line in the user's own code editor. |

### Desktop

| Id | Level | Requirement |
| --- | --- | --- |
| DSK-1 | Must | Show the menus in the system bar at the top of the screen on macOS, with the standard app, Edit and Window menus. |
| DSK-2 | Must | Show the same menus in a menu bar inside the window on Linux. |
| DSK-3 | Must | Use each system's own shortcuts, and show them in the menus. |
| DSK-4 | Must | Use the system's file dialogs, and follow its light or dark setting. |
| DSK-5 | Should | List recent projects in the File menu and the macOS Dock menu. |

### Scene and play

| Id | Level | Requirement |
| --- | --- | --- |
| SCN-1 | Must | Show the scene in a 3D viewport with an entity tree and an inspector. |
| SCN-2 | Must | Save scenes as text that a person can review in Git. |
| SCN-3 | Must | Play, pause, step and stop the game in its own process. |
| SCN-4 | Must | Survive a crash of the game. |
| SCN-5 | Must | Show compiler errors and game output. |
| SCN-6 | Should | Show live component values of the running game. |

### AI tools

| Id | Level | Requirement |
| --- | --- | --- |
| AI-1 | Must | Run the user's installed, unmodified vendor CLI in a built-in terminal. |
| AI-2 | Must | Support Claude Code, Codex CLI and Antigravity CLI through one common adapter. |
| AI-3 | Must | Leave sign-in to the vendor's own flow. Never read, store or forward credentials. |
| AI-4 | Must | Offer project tools to every CLI over the Model Context Protocol (MCP). |
| AI-5 | Must | Let the AI read the scene, change it, play the game, take screenshots and read errors. |
| AI-6 | Must | Work fully with no AI installed. |
| AI-7 | Should | Let users add another CLI through configuration. |
| AI-8 | Should | Run more than one AI session, each in its own Git worktree. |

### Blender

| Id | Level | Requirement |
| --- | --- | --- |
| BLN-1 | Must | Open a project's `.blend` file in the installed Blender. |
| BLN-2 | Must | Export a saved `.blend` file to glTF and reload it in the scene. |
| BLN-3 | Must | Accept glTF files from any other source. |
| BLN-4 | Should | Let the AI create and change models in Blender. |
| BLN-5 | Should | Show a preview of an AI model change before it is accepted. |

### Checkpoints

| Id | Level | Requirement |
| --- | --- | --- |
| CHK-1 | Must | Record a checkpoint before an AI session starts and whenever the user asks. |
| CHK-2 | Must | Show what changed since a checkpoint. |
| CHK-3 | Must | Restore a checkpoint, after first recording the current state. |
| CHK-4 | Must | Leave the user's branch, index and commit history untouched. |

## Quality requirements

The numbers are targets. The roadmap's spikes measure them, and a target that
proves wrong is changed here with the measurement.

| Id | Requirement |
| --- | --- |
| Q-1 | macOS on Apple Silicon and Linux on x86-64 are supported from the first public release. Windows on x86-64 follows. |
| Q-2 | The macOS app is signed with a Developer ID and notarized, so it opens without an unidentified developer warning. |
| Q-3 | Every download has a published checksum and a signature that the updater verifies. |
| Q-4 | The app opens to the project list within 3 seconds on an M1 Mac. |
| Q-5 | A small Rust change in the template project is playable again within 5 seconds, after the first build. |
| Q-6 | The editor stays above 60 frames per second with 5,000 simple entities on an M1 Mac. |
| Q-7 | The app sends no telemetry. The only request it makes on its own is an update check, which can be turned off. |
| Q-8 | Every action has a keyboard route, and text size is adjustable. |
| Q-9 | The interface text is English and kept in translation files. |

## The proving project

A small evolution game is built alongside Wrensmith: creatures with genes,
food, mutation and selection on a terrain. It lives in its own repository. It
tests procedural bodies, thousands of entities, live inspection and long AI
sessions. A Wrensmith feature that the game never needs gets a lower priority.
