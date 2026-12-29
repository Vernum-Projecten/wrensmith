<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# Roadmap

The order puts the largest risks first. A phase ends when its proof is
demonstrated on macOS and Linux.

## Phase 0: spikes

Throwaway code that answers one question each. The results go into the related
decision, which then becomes accepted or is replaced.

| Id | Question | Passes when | Decides |
| --- | --- | --- | --- |
| S1 | Can Jackdaw's editor run without a window and show its 3D view inside a GPUI app? | On both systems a GPUI window shows the view at 60 frames per second, orbits, selects an entity and reads its components. The delay is measured. | ADR 0002, ADR 0010 |
| S2 | Can a terminal panel in GPUI run the vendor CLIs well? | Colours, resize, paste, Unicode, input methods and links work in all three CLIs. | ADR 0003, ADR 0010 |
| S3 | Can the AI finish the loop? | Each CLI changes a scene and a system, plays, and reports from a screenshot, using MCP. | ADR 0005 |
| S4 | Does the app pass notarization? | A notarized build opens on a clean Mac and still builds, plays and loads what it needs. | ADR 0008 |
| S5 | Does saving in Blender update the scene? | A saved model appears without a restart, and a failed export leaves the old model in place. | ADR 0006 |

S1 and S2 come first. If S1 fails, the fallback is one Bevy app with a Wrensmith
theme, and after that a companion window beside an unmodified Jackdaw. If S2 fails, Wrensmith opens the user's own terminal app
with the project prepared.

## Phase 1: the loop

Project creation, trust prompt, toolchain check, agent terminal, both MCP
servers and checkpoints.

**Proof:** the evolution game gets terrain, food and moving creatures, built
through Wrensmith.

## Phase 2: models

Blender export on save, model preview, and output and error tools.

**Proof:** the evolution game uses Blender models for plants and rocks, and
bodies generated from genes for creatures.

## Phase 3: public release

Signed and notarized macOS app, Linux packages, updater, user guide and a
template gallery with one good template.

**Proof:** someone outside the project goes from download to a changed, running
game in under 30 minutes, excluding the first Bevy compile.

## Phase 4: wider

Windows with signing, AI-driven modelling in Blender, parallel AI sessions in
worktrees, and user-defined CLI adapters.

## Largest risks

| Risk | Response |
| --- | --- |
| The official Bevy editor arrives and replaces Jackdaw. | Keep the AI, Blender and checkpoint crates free of editor code. Move the shell. |
| Jackdaw is young and depends mainly on one maintainer. | Contribute fixes upstream, pin versions, and keep all contact in one crate. |
| Bevy releases break code. | One release line per Bevy minor version. |
| A vendor changes its CLI or terms. | Small adapters, three vendors, and a documented review before each release. |
| The project grows into an engine. | The non-goals, and the evolution game as the test of need. |
