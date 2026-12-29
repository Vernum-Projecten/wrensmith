<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Interface guide

How Wrensmith should look and behave. It follows GPUI Kit's
[design guide](https://gpui-kit.com/docs/design-guides/) and adds what is specific
to this app. The layout is a plan that the first working version tests.

## Character

Calm, precise and fast. The game and the code are the colourful parts, so the
interface around them stays neutral. One accent colour marks the main action and
the current selection.

## Main window

```text
+----------------------------------------------------------------+
| Project     Play  Pause  Step  Stop      Status      Checkpoint |
+------------+-------------------------------------+-------------+
| Scene      |                                     | Inspector   |
|            |            3D view / Game           |             |
|            |                                     |             |
+------------+                                     |             |
| Files      |                                     |             |
|            +-------------------------------------+-------------+
|            | AI terminal | Errors | Output | Changes           |
+------------+---------------------------------------------------+
```

- The 3D view gets the most space and is never covered by a panel.
- Panels can be resized, hidden, moved and reset. The layout is remembered per
  project.
- "AI beside the scene" is a second layout with the terminal on the right at full
  height.

## Screens

| Screen | Main task | Main action |
| --- | --- | --- |
| Start | Get into a project | Open or create |
| New project | Choose a name, place and template | Create |
| Trust | Decide about someone else's project | Trust, or open as files only |
| Setup | See what is missing on this computer | Install guide per item |
| Main window | Build the game | Play |
| Changes | See what changed since a checkpoint | Keep or restore |
| Settings | Change a preference | Applies at once |

## Rules

- **Every state is designed:** empty, loading, failed, unknown and disabled. An
  empty panel says what belongs there and offers the first step.
- **Long work shows progress.** It names the current step, can be cancelled and
  leaves the rest of the app usable. The first Bevy build takes minutes, so it
  gets real attention.
- **Errors help.** They say what happened, what it affects and what to do. The
  technical detail is one click away and can be copied.
- **Undo before asking.** A confirmation appears only when an action cannot be
  undone, and its button names the action.
- **Nothing depends on hover or colour alone.**
- **The command palette reaches every action.** Menus show the same names and
  shortcuts.
- **Colours, sizes and spacing come from the theme.** A fixed colour in a view is
  a defect.
- **Movement explains a change of place or state.** It is short, and follows the
  system's setting for reduced motion.
- **AI actions are visible.** The app shows when an AI changes the scene or starts
  the game, and what changed.
- **Words are plain.** Buttons are verbs. The same thing has the same name
  everywhere.

## Names

| Name | Meaning |
| --- | --- |
| Project | A folder with a Cargo game |
| Scene | A saved arrangement of entities |
| Play | Run the game from the editor |
| Checkpoint | A saved state of the whole project |
| AI session | One vendor CLI running in the terminal |

## Before a screen is finished

- Try it at the smallest window size and at 200% text size.
- Use it without a mouse, and with VoiceOver on macOS.
- Look at it in light and dark, on macOS and Linux.
- Fill it with nothing, with one item and with ten thousand.
- Ask whether the main action is obvious within a few seconds.
