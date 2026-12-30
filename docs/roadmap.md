<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Roadmap

The order puts the largest risks first. A phase ends when its proof is
demonstrated on Windows, macOS and Linux.

## Phase 0: spikes

A spike is a small test program that answers one hard question before we build on the
answer. Its code is thrown away. What we learn goes into the related decision, which is
then accepted or replaced.

| Id | Question | Passes when | Decides |
| --- | --- | --- | --- |
| S1 | Can a running Bevy game live inside a GPUI window, where you select, move and change things? | On all three systems the game shows at 60 frames per second and takes input. Selecting a character shows its values, moving it with handles works, and changing a value works at once. The delay is measured. | ADR 0010, ADR 0012 |
| S2 | Can a terminal panel in GPUI run the vendor CLIs well? | Colours, resize, paste, Unicode, input methods and links work, first in Claude Code and later in Codex and Antigravity. Another tool can be added with a text file. | ADR 0003, ADR 0010 |
| S3 | Can an agent finish a game task and prove it? | Each CLI works through goals of growing difficulty with our MCP tools. The app's own checks are compared with what the agent claims. | ADR 0005, ADR 0017 |

**Result on 29 December 2026:** all three questions are answered with yes on macOS, with Claude
Code. The [checks on Windows and Linux](https://github.com/Vernum-Projecten/wrensmith/issues/83) and [with
the other AI tools](https://github.com/Vernum-Projecten/wrensmith/issues/84) moved to phase 1, because they
need computers and accounts that were not there. The numbers are in the decision records.
Version 0.1.0 has the separate engine process
([ADR 0012](adr/0012-process-protocol.md)).

If S1 fails on another system, the fallback is one Bevy app with a Wrensmith
theme. If S2
fails, Wrensmith opens the user's own terminal app with the project prepared.

## Phase 1: the first working editor

The workspace with its lints and CI on three systems comes first. Then, in this order:

1. Project creation, trust prompt, toolchain check, menus, movable panels, settings, and
   the list of background work. Getting a project from Git, commits, branches, pull and push.
2. The view with its camera and handles, for 3D scenes and for 2D scenes with pictures, scene tree, inspector, asset browser and
   console. Commands with undo, saving and recovery come with the first edit.
3. Play, and changed values and assets going into the running game.
4. Add-ons from the community of Bevy, with their parts in the editor. A spike decides first how
   the code of a game reaches the editor. The add menu, right-click menus, working on several things at once, and the small code
   editor.
5. The agent terminal with adapters that a user can add, the MCP server with its button,
   checkpoints, the message box on a selection, and tasks with proof.

Four smaller spikes belong to later work. S4 checks early in this phase that a
notarized build opens on a clean Mac (ADR 0008). S5 checks at the start of phase 2
that saving in Blender updates the scene (ADR 0006). S6 checks early in phase 1 how
Rust code can change while the game runs, and how long each way takes (ADR 0025). S8
checks before the 2D view is built that a 2D scene can be edited in our window (ADR 0034).

**Proof:** the example game is built in Wrensmith: terrain, plants and moving
characters. Part of it is made by hand and part by an agent.

## Phase 2: your own models, and more tools

Blender export on save, model preview, a material editor, templates, collision shapes,
controls, light and sky, the undo list, a profiler, the history of Git, and moving a project to
a new Bevy version. A character that walks with a camera that follows, settings for the player,
data of a game in files, and paths that things follow. For 2D games: tiles, animation with
pictures and collision shapes.

**Proof:** two people outside the project each start a small game of their own, with
their own models, and say what they missed.

## Phase 3: public release

Finished games for Windows, macOS and Linux, with their licences, that others can download.
Signed Windows installer, signed and notarized macOS app, Linux packages, updater,
merging of scenes and code, pull requests, a user guide, and a template gallery with one good template. Signing
for Windows is arranged in this phase, with a test on a clean computer (S7).

**Proof:** someone outside the project goes from download to a changed, running
game in under 30 minutes, excluding the first Bevy compile. Someone without Rust starts a game
that was made with Wrensmith.

## Phase 4: wider

AI-driven modelling in Blender, comparing versions of an idea, parallel AI sessions in
worktrees, the tools for terrain, animation, effects, sound
and game menus. Then path finding, behaviour, cutscenes,
languages and saved games. The people who use Wrensmith decide
the order.

## Largest risks

| Risk | Response |
| --- | --- |
| The official Bevy editor arrives. | Our strength is the AI loop, Blender and the interface. Adopt Bevy's scene format and shared parts. |
| Building our own engine side takes longer than expected. | Reuse small libraries, and follow the order of the requirements. |
| Bevy releases break code. | One release line per Bevy minor version. |
| A vendor changes its CLI or terms. | Small adapters, three vendors, and a documented review before each release. |
| Agents claim success for work that is wrong. | The app measures proof itself, and a person plays before accepting. |
| Agent apps change fast. | Keep the vendor side behind small adapters. Put the effort into what is special about games. |
| A full editor is a lot of work. | Build one panel at a time, each useful in the example game, and use what Bevy already has. |
| Without a game of our own we miss what hurts. | Find testers from phase 2 on, and let them make their own games. |
| A library we chose stops following Bevy. | One boundary per area ([ADR 0022](adr/0022-game-libraries.md)), and a game opens without it. |
| The project grows into an engine. | The non-goals, and the list of what is left out in the [comparison](comparison.md). |
