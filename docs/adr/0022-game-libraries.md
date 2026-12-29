<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0022: Chosen libraries for physics, controls and more

Status: proposed, 2026-12-29. Each library is accepted when a small test has used it
with the editor. None of them has been run yet.

## Context

Bevy leaves physics, path finding and other parts to libraries. An editor needs to
know which one a project uses, because its handles, panels and files depend on it.
Supporting every library is too much work, and choosing late means rebuilding panels.

## Decision

Wrensmith builds its tools for one library per area. Versions, licences and support
for Bevy 0.20 were read on crates.io, see the [research](../research.md#libraries-for-games).

| Area | Choice | Why |
| --- | --- | --- |
| Physics | `avian3d` | Made for Bevy, so its values are components the inspector can show. The most downloaded of the two. `avian2d` for 2D scenes ([ADR 0034](0034-2d-and-3d.md)) |
| Controls | `bevy_enhanced_input` | Has situations and conditions, close to what Unreal users know |
| Path finding | `bevy_rerecast` for the ground, `bevy_landmass` for the walkers | Both support Bevy 0.20 |
| Particles | `bevy_hanabi` | Runs on the graphics card, and is the most downloaded |
| Sound | `bevy_seedling` | Has a mixer. `bevy_kira_audio` is the fallback |
| Saved games | `moonshine-save` | Saves chosen components |
| Languages | `fluent-bundle` | Handles plurals and word order. Also for Wrensmith itself |
| Behaviour | None yet | The known libraries do not support Bevy 0.20 |

A project adds a library only when it uses that area. A game with other libraries
still opens, and its components show in the inspector. The special tools are then
unavailable, and the app says why.

## Consequences

- A new Bevy version waits for these libraries. The editor opens such a project with
  the missing area switched off.
- Each area's tools live behind one boundary, so another library can replace it.
- Behaviour starts by showing what a character decides and why. Editing choices waits
  for a library.
