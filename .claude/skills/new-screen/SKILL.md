---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
name: new-screen
description: Designs, builds and checks a screen, panel, window or dialog of Wrensmith by the design and coding guides of GPUI Kit. Use before writing interface code for a new part or a large change of one.
argument-hint: "[issue number or name of the screen]"
---

# /new-screen

Builds one part of the interface in the order that GPUI Kit's guides ask for: the task
first, then the parts, then the code, then the proof.

## 1. Read

- The issue, `docs/interface.md`, and the picture of the screen in `docs/design/`.
- `docs/design/notes.md`, for what the picture does not show. Remove a point there when the
  screen has it.
- `docs/components.md`, which names the ready component for each part of the designs.
- `crates/wrensmith/CLAUDE.md`, with the pages that its table names for this part.
- `data/gpui-kit/pages.txt`, from top to bottom, for anything else that fits this screen or the
  way to test it. Change a line when you make another choice.
- The nearest screen we already have, its tests, and the source of each GPUI Kit component
  you plan to use. Take signatures from the pinned source, never from React or memory.

## 2. Write down before any code

Put this in the plan or the issue, in a few lines:

- What the user wants to do here, and which thing they look at or change.
- The one main action, and which actions stay visible.
- Each state: empty, loading, failed, offline, read only and no permission.
- The way through it with the keyboard alone.
- Who owns the state and how long it lives. What another feature may see of it.
- Which components it is made of, and what may shrink, wrap or scroll in a small window.

The design comes first and stays true. A new or changed screen is drawn in Claude Design, which is the
original. Its source goes to `scripts/design/` and its picture to `docs/design/` in the same pull request.
When the real window turns out better than the drawing, change the drawing on the same day.

Stop and ask when the design and the guides disagree.

## 3. Build

- Put it in the folder of its feature.
- Make the actions, their shortcuts and menu items first, and then the view that uses them.
- Build every state from step 2, with real texts from the translation file.

## 4. Prove

Tests, at the lowest level that can prove it:

- State changes without a window.
- Mouse and keyboard, focus after an overlay, and disabled controls in a headless window.
- The complete task in a real window, through roles and names, on Windows, macOS and Linux.

Then look at it yourself. Add the screen with its states to
`crates/wrensmith/examples/pictures/main.rs`, run
`cargo run -p wrensmith --example pictures -- <folder>`, and hold each picture beside the one
in `docs/design/`. Change the code and draw again until they agree, or write down why they
differ. Look at:

- Light and dark. Text at 100% and 200%. The smallest window.
- The keyboard alone, and with reduced motion.
- Nothing in it, one item, and ten thousand. Long words of another language.
- Edges and gaps that should be equal are equal to the pixel.

## 5. Judge

Answer these, and fix what fails:

1. Can someone new see what this is for and what to do next?
2. Does each label say what happens?
3. Is the most important thing the clearest thing?
4. Can something be left out?
5. Does it still work in every state above?

Report what you tested and what you did not. A nice picture is no proof. Say that a person
still has to look at it.

Sources: <https://gpui-kit.com/docs/design-guides/> and
<https://gpui-kit.com/docs/coding-guides/>.
