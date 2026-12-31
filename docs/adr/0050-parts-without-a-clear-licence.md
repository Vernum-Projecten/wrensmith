<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0050: Two parts without a clear licence stay, and the page with the licences names them

Status: accepted, 2026-12-31. The owner decided it (issue 252).

## Context

Two things come with the libraries that we use, and we cannot say under which licence they stand. An AI
looked into this and is no lawyer. This record says what we found and what we do. It says nothing about
what the law asks.

1. **Tables of colours in Bevy.** The feature `tonemapping_luts` puts three tables into the engine. The
   one of AgX goes back to Troy Sobotka and MrLixm, who name no licence in their repositories. The one of
   Filmic was made with Blender, and the repository of Filmic names none either. The third one, Tony
   McMapface, has a clear licence and is the default of Bevy.
2. **Descriptions of KDE for Wayland, on Linux only.** The library `wayland-protocols-plasma` says MIT.
   17 of the files that it makes its code from say LGPL 2.1 or later.

The [research](../research.md#two-parts-without-a-clear-licence-2026-12-31) has the addresses, and what
Bevy, Blender, Godot, Filament, three.js, Debian and Fedora do.

## Decision

1. **Both stay.**
2. **The page with the licences names both**, in the app, on the website and in every package. It says
   what is not clear. For KDE it has the text of the LGPL and names the holders of each file.
3. **When a maker objects, the part goes out in the next version.** For the tables that means that the
   engine is built without `tonemapping_luts`, or with a Bevy that has another table. For KDE it means a
   GPUI without that library.
4. **We follow Bevy and GPUI.** When one of them changes or removes a part, we take that over with the
   new version.

## Open: the owner decides about these

Later the same day we found more work in Bevy whose licence we cannot tell. The page names all of it, and
each part stays as it is until the owner decided.

- **The order of a Hilbert curve**, in the soft shadows of corners (`bevy_pbr`, `ssao/mod.rs`). Bevy names a
  page on Shadertoy and no licence. The terms of Shadertoy did not open for us, so nobody here could read
  them. XeGTAO of Intel has the same steps under the MIT licence and names the same page.
- **The shapes of a capsule and a ring** (`bevy_mesh`), with code adapted from two articles that name no
  licence as far as Bevy says.
- **Depth on flat surfaces** (`bevy_pbr`, `parallax_mapping.wesl`), with code derived from an article on
  sunandblackcat.com. We found no licence on its page.
- **The colours of dark, middle and light parts** (`bevy_core_pipeline`, `tonemapping.wesl`). Bevy says that the
  formulas are taken from the compositor of Blender. The file of Blender 4.2 with these steps says
  GPL-2.0-or-later. The steps are the same but for three things: one line that Bevy got wrong and repaired
  later, a mask that only Blender has, and the exposure that only Bevy has. No feature of Bevy takes this
  part out.

## Why

- Without `tonemapping_luts` the table of Tony McMapface is gone too. Then the view shows other colours
  than the game of the person, and the view is there to show that game.
- GPUI always brings the library of KDE along on Linux. It uses one description, for the blur behind a
  window, and we have no such window.
- Everybody who gives away a game with this feature of Bevy, or an app with GPUI for Linux, has the same
  parts.

## Consequences

- A question about the licence stays open, and people can read that.
- Somebody who makes a game with Bevy has the same tables in it. The page is about our app, so it does
  not answer that for them.
- A removal can change the colours of the view between two versions. The notes of that version say so.
