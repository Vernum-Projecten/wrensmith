<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0033: You open the thing that you want to change

Status: accepted, 2026-12-29. Changes the modes of [ADR 0017](0017-full-editor.md).
[ADR 0057](0057-places-at-the-left.md) replaces points 1, 3 and 6, and the mixer in point 4.

## Context

ADR 0017 gave the window modes for terrain, animation and other work. In the first designs
eight of them stood in the top bar, four as icons without words. A second try put the last
four behind "More". The owner asked whether that makes sense. Nielsen Norman Group names such
a menu as a common mistake, because nobody can guess what is in it.

Other editors do it like this ([sources](../research.md#where-other-editors-put-their-tools)):

- A few fixed places at the top, such as the main screens of Godot.
- Terrain as a tool for work in the level.
- A material opens in its own editor with a double-click in the assets.
- Animation and sound have their own panel or window.

## Decision

1. **Two places at the top: Scene and Code.** They never change.
2. **Terrain is a tool of the 3D view,** beside select, move, rotate and scale. Its brushes
   appear when you choose it, or when you select the ground.
3. **What has its own editor opens in a tab beside the scene:** a material, an effect, a game
   menu, an animation, a cutscene and a template. You open it with a double-click or Enter in
   the assets, or with the button beside its name in the inspector.
4. **What belongs to the whole scene is a panel at the bottom,** such as the mixer. The View
   menu turns it on.
5. **Create** in the assets and the **Add** menu make new things. The command palette finds
   all of it.
6. A window that is too narrow shows the two places as one menu with the name of the current
   one.

## Consequences

- The top bar stays the same when the app gets more tools.
- Someone new has to learn that a double-click opens a thing. The Create menu, the button in
  the inspector and the first steps show it.
- Each editor is a tab with its own panels, which fits
  [ADR 0031](0031-interface-by-capability.md).
- On a full page, such as Git, neither place is marked. The scene stays open in its tab.
