<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0050: Parts without a clear licence stay, and the page with the licences names them

Status: accepted, 2026-12-31. The owner decided it (issue 252).

## Context

Some parts come with the libraries that we use, and we cannot say under which licence they stand. An AI
looked into this and is no lawyer. This record says what we found and what we do. It says nothing about
what the law asks.

1. **Tables of colours in Bevy.** The feature `tonemapping_luts` puts three tables into the engine. The
   one of AgX goes back to Troy Sobotka and MrLixm, who name no licence in their repositories. The one of
   Filmic was made with Blender, and the repository of Filmic names none either. The third one, Tony
   McMapface, has a clear licence and is the default of Bevy.
2. **Descriptions of KDE for Wayland, on Linux only.** The library `wayland-protocols-plasma` says MIT.
   17 of the files that it makes its code from say LGPL 2.1 or later.

3. **More code in Bevy.** Bevy gives all of it out under MIT or Apache-2.0.
   - The colours of dark, middle and light parts (`bevy_core_pipeline`, `tonemapping.wesl`). Bevy says that
     the formulas are taken from the compositor of Blender. The file of Blender 4.2 with these steps says
     GPL-2.0-or-later. The steps are the same but for three things: one line that Bevy got wrong and
     repaired later, a mask that only Blender has, and the exposure that only Bevy has.
   - The order of a Hilbert curve, in the soft shadows of corners (`bevy_pbr`, `ssao/mod.rs`). Bevy names a
     page on Shadertoy and no licence. The terms of Shadertoy did not open for us, so nobody here could read
     them. XeGTAO of Intel has the same steps under the MIT licence and names the same page.
   - The shapes of a capsule and a ring (`bevy_mesh`), with code adapted from two articles. The one about the
     ring names no licence, and the one about the capsule did not open for us.
   - Depth on flat surfaces (`bevy_pbr`, `parallax_mapping.wesl`), with code derived from an article on
     sunandblackcat.com, which names no licence.

The [research](../research.md#two-parts-without-a-clear-licence-2026-12-31) has the addresses, and what
Bevy, Blender, Godot, Filament, three.js, Debian and Fedora do.

## Decision

1. **All of them stay, and so does the next one of this kind.** The code of others that comes with Bevy or
   GPUI is kept.
2. **The page with the licences names each**, in the app, on the website and in every package. It says what
   the part is, where it comes from, which licence its source names or that it names none, and that Bevy
   gives it out under MIT or Apache-2.0. For KDE it has the text of the LGPL and names the holders of each
   file. Naming a part does not settle the question of the law, and the page does not say that it does.
3. **When a maker objects, the part goes out in the next version.** For the tables that means that the
   engine is built without `tonemapping_luts`, or with a Bevy that has another table. For KDE it means a
   GPUI without that library. No feature of Bevy takes the other parts out, so that needs a changed Bevy.
4. **We follow Bevy and GPUI.** When one of them changes or removes a part, we take that over with the
   new version.

## Why

- Without `tonemapping_luts` the table of Tony McMapface is gone too. Then the view shows other colours
  than the game of the person, and the view is there to show that game.
- GPUI always brings the library of KDE along on Linux. It uses one description, for the blur behind a
  window, and we have no such window.
- The other parts are in the shaders and shapes that a game uses. Without them the view differs from the game
  too, and we would keep a Bevy of our own.
- Everybody who gives away a game with Bevy, or an app with GPUI for Linux, has the same parts.

## Consequences

- A question about the licence stays open, and people can read that.
- A new find needs no new decision. It goes to the page, and `scripts/checks/notices.py` asks about each new
  name in the source.
- Somebody who makes a game with Bevy has the same parts in it. The page is about our app, so it does
  not answer that for them.
- A removal can change the colours of the view between two versions. The notes of that version say so.
