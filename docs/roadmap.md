<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Roadmap

The order puts the largest risks first. A phase ends when its proof is
demonstrated on macOS and Linux.

## Phase 0: spikes

Throwaway code that answers one question each. The results go into the related
decision, which then becomes accepted or is replaced.

| Id | Question | Passes when | Decides |
| --- | --- | --- | --- |
| S1 | Can our own Bevy process run without a window and show its 3D view inside a GPUI app? | On both systems a GPUI window shows the view at 60 frames per second, orbits, selects an entity and reads its components. The delay is measured. | ADR 0010, ADR 0012 |
| S2 | Can a terminal panel in GPUI run the vendor CLIs well? | Colours, resize, paste, Unicode, input methods and links work in all three CLIs. | ADR 0003, ADR 0010 |
| S3 | Can the AI finish the loop? | Each CLI gets one goal, changes a scene and a system, plays, and hands in proof through MCP. The app's own checks agree with it. | ADR 0005 |
| S4 | Does the app pass notarization? | A notarized build opens on a clean Mac and still builds, plays and loads what it needs. | ADR 0008 |
| S5 | Does saving in Blender update the scene? | A saved model appears without a restart, and a failed export leaves the old model in place. | ADR 0006 |

S1 and S2 come first. If S1 fails, the fallback is one Bevy app with a Wrensmith
theme. If S2
fails, Wrensmith opens the user's own terminal app with the project prepared.

## Phase 1: the loop

The workspace with its lints and CI comes first. Then project creation, trust
prompt, toolchain check, menus, saving and recovery, the agent terminal, the MCP
server, checkpoints, tasks with proof, and pointing and tuning in the running game.

**Proof:** the evolution game gets terrain, food and moving creatures, built
through Wrensmith.

## Phase 2: models and placing

Moving, copying and deleting things in the scene. Blender export on save, the asset browser, model preview, and output and error
tools.

**Proof:** the evolution game uses Blender models for plants and rocks, and
bodies generated from genes for creatures.

## Phase 3: public release

Signed and notarized macOS app, Linux packages, updater, user guide and a
template gallery with one good template.

**Proof:** someone outside the project goes from download to a changed, running
game in under 30 minutes, excluding the first Bevy compile.

## Phase 4: wider

Windows with signing, AI-driven modelling in Blender, comparing versions of an idea, parallel AI sessions in
worktrees, user-defined CLI adapters, terrain tools, prefabs and release builds of
games.

## Largest risks

| Risk | Response |
| --- | --- |
| The official Bevy editor arrives. | Our strength is the AI loop, Blender and the interface. Adopt Bevy's scene format and shared parts. |
| Building our own engine side takes longer than expected. | Reuse small libraries, and build only what the evolution game needs next. |
| Bevy releases break code. | One release line per Bevy minor version. |
| A vendor changes its CLI or terms. | Small adapters, three vendors, and a documented review before each release. |
| Agents claim success for work that is wrong. | The app measures proof itself, and a person plays before accepting. |
| Agent apps change fast. | Keep the vendor side behind small adapters. Put the effort into what is special about games. |
| The project grows into an engine. | The non-goals, and the evolution game as the test of need. |
