<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Decided by the owner

Settled. Do not ask again, and do not build it another way. A new decision of the owner replaces the line here in the
same pull request. The reasons stand in `docs/adr/`.

## The product

- Wrensmith is a full game editor for other people, measured against Unreal, Unity and Godot, with the person's own AI
  tool inside. We make no game of our own.
- It is our own product with its own engine. Other Bevy editors give ideas and no code.
- It stays open about AI: each issue and pull request names the exact model.
- Running the official command line tools of AI vendors in the terminal needs no permission from them.
- Nobody sees a field or window of ours for asking an AI. The selection goes along with the prompt of the real tool.
- No panels made of scripts for now (#62). Add-ons for Bevy are wanted and come with 0.6.0.

## Systems

- macOS, Windows and Linux are equal. Name all three, and name a system by its number, never as "the newest".
- macOS on Apple Silicon only. The oldest Ubuntu is 24.04, and packages are tried on 24.04 and 26.04.
- Games for the web, Android, iPhone and iPad come before 1.0.0, and XR after it. Windows and Linux on ARM come with
  0.17.0. No consoles, no Apple TV and no Vision Pro.
- Signing for Windows waits for 1.0.0. Do not remind the owner of it before.

## The window

- The bar at the left has one place for each kind of work, with icons only. A right-click shows the names.
- Something is a place only when people work on it apart from the scene, with tools of its own.
- **Blue and grey:** a chosen row is blue everywhere, in menus, lists, trees and the palette, without a line in front of
  it. In the bars an open part is grey and the one where the person works is blue. The 3D view counts as Scene, and a code
  file as Code. The pages at the side of the start screen and of the settings are grey.
- RustRover is a good example for menus, side bars, the terminal and Git. Renzora's editor is one for the places.
- A panel is hidden with a minus. An x only stands where something really closes.
- No "More" menus and no small icons. Text is 13 px.
- A change of a value, hover or focus never moves or resizes anything.
- "Editor settings" belong to the person, and "Project settings" to the game. A project never sets the look. For a new
  name, look first what other game editors call it.
- About is our own window on all three systems. What belongs to a system are menus, file dialogs and title bars.
- "Transform" is the name of that part, as in other editors.

## Inside

- Each open scene has its own list of undo.
- There is no save button in the bar. Mod+S, the File menu and the mark of unsaved work stay, and so do Undo and Redo. To start
  the game saves everything first. A code file saves itself when the person goes to another window, and a scene waits for
  the person, because people try things out in it.
- A program in the terminal never writes to the clipboard by itself.
- A game takes what it needs from us as a library. New games start in `src/lib.rs`.
- The offer to take the newer library stays (#443).
- The updater is our own code. The installer for Windows is made with WiX 7, and we build the DirectX compiler from its
  source.
- Code of others in Bevy or GPUI without a clear licence stays, and the licences page names it.
- New files carry "2026 Wrensmith contributors" and never the name of a company.
- GPUI Kit comes from one exact commit of its `main`, because the bottom panels below the left side need it. It goes back to
  a published version with its next release. `docs/engineering.md` has the steps.
- The website shows screens of the design and no pictures of tests.
- Everything stays in this repository. No second one for experiments or the compiler.
