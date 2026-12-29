<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Components

Which ready part of [GPUI Kit](https://gpui-kit.com/component/) each part of our
[designs](design/README.md) uses, and what we make ourselves. Read on 2026-12-29 for
GPUI Kit 1.2.0. Read the page of a component before you use it.

GPUI Kit has three layers:

| Layer | What it is | What we do with it |
| --- | --- | --- |
| [Component](https://gpui-kit.com/component/) | More than 60 finished parts. Their look follows the ideas of shadcn/ui | The first choice, always |
| [Base](https://gpui-kit.com/base/) | The behaviour of those parts without a look | For parts that GPUI Kit does not have, so keyboard and focus still work |
| [Shell](https://gpui-kit.com/shell/) | Panels written in JavaScript that load without a new build. A preview | Not used now, see below |

Our designs were drawn in the default look of GPUI Kit, light and dark. Where a design and a
component differ in a detail, the component wins.

## Ready to use

| Part of the design | Component |
| --- | --- |
| Panels that move, split, stack and come back | `Dock`, with `PanelRegistry` for the saved layout |
| Tabs of scenes and files | The tabs of `Dock` |
| The bar at the top | `TitleBar`, `Toolbar`, `Button` groups, `DropdownMenu` |
| The bar at the bottom | `StatusBar` |
| Menus in the window and right-click menus | `AppMenuBar`, `NativeMenu` |
| Scene tree, folders of the assets | `Tree`: several selected, search, arrow keys, loading in parts |
| Groups in the inspector | `Collapsible` or `Accordion` |
| Values in the inspector | `NumberInput`, `Input`, `Slider`, `Switch`, `Select`, `Combobox`, `ColorPicker` |
| Settings and project settings | `Settings`, with pages, search and "set back" |
| Command palette and the add menu | `Command` |
| Code editor and console | `Editor`, `VirtualList` |
| Changed files and code | `Diff` |
| Tasks and questions of an agent | `Message`, `MessageScroller`, `Questionnaire`, `Attachment`, `Marker` |
| The message box beside a selection | `Popover` with `Textarea` |
| Lists with columns, such as languages and saved games | `DataTable` |
| Curves of the profiler | `Chart`, `Plot` |
| Progress, first build, background work | `Progress`, `Stepper`, `Spinner`, `Notification` |
| Questions before something is lost | `AlertDialog` |
| Empty panels | `Empty` |
| Help beside the work | `TextView`, which shows Markdown |
| Shortcuts | `Kbd` |

## Built from ready parts

| Part | Made of |
| --- | --- |
| Position, rotation and scale | Three `NumberInput` with a coloured letter. We add changing a value by dragging, which GPUI Kit does not have |
| Asset grid with pictures | `VirtualList` with our own tile |
| A field that takes an asset | `Select` with a small picture, and dropping onto it |
| Undo list | `UndoHistory` groups steps. Our commands stay the owner of undo (ADR 0020) |
| Comparing two pictures | Two `Image` and one `Slider` |

## Made by us

| Part | Why |
| --- | --- |
| 3D view | It shows the picture of the engine, with its own keyboard and screen reader support |
| Handles, grid and shapes in the 3D view | The engine draws them (Bevy) |
| Terminal | GPUI Kit has none (ADR 0003) |
| Timeline, keys and cutscenes | GPUI Kit has none |
| Curves and gradients that you change | `Plot` only shows. We add points that move |
| Drawing on a picture | GPUI Kit has none |
| Sound waves | GPUI Kit has none |

These need the most time, so each one starts with a small test of its hardest part.

## Panels in JavaScript

`gpui-shell` lets a person, or an agent, add a panel as a script. A script gets no files, no
network and no programs unless the app allows it. That fits games that need a tool of their
own, and [ADR 0023](adr/0023-extending.md) says that a completely free panel needs a new
decision.

We wait, because `gpui-shell` is a preview and the scripts run in the process of the shell.
Until then a project gets its own tools as data that Wrensmith draws. Saved layouts already
use permanent names for panels, so script panels can come later without a change.
