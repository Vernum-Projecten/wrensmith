<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Components

Which ready part of [GPUI Kit](https://gpui-kit.com/component/) each part of our
[designs](design/README.md) uses, and what we make ourselves. All 129 pages were
read next to the first 61 screens on 2026-12-29, for GPUI Kit 1.2.0. Read the page of a component before you use it.

GPUI Kit has three layers:

| Layer | What it is | What we do with it |
| --- | --- | --- |
| [Component](https://gpui-kit.com/component/) | More than 60 finished parts. Their look follows the ideas of shadcn/ui | The first choice, always |
| [Base](https://gpui-kit.com/base/) | The behaviour of those parts without a look | For parts that GPUI Kit does not have, so keyboard and focus still work |
| [Shell](https://gpui-kit.com/shell/) | Panels written in JavaScript that load without a new build. A preview | Not used now, see below |

GPUI Kit draws with our own theme, in `crates/wrensmith/src/theme/`. The
[interface guide](interface.md#look) names its colours and sizes. Where a design and a
component differ in a detail that no theme and no style reaches, the component wins. To see
every component in our theme, run
`cargo run -p wrensmith --example pictures -- <folder>` and open the pictures of the gallery.

Six things to know for every component:

- **Fields:** an `Input`, `NumberInput`, `Textarea` or `Select` gets `.bg_field(cx)`. GPUI Kit
  makes a field lighter than its panel in the dark, and the designs make it darker.
- **Small labels:** a `StatusBar`, `Kbd` or `Tag` gets `.text_small()`. Without it their
  text is 11.1 px.
- **Never `xsmall()` on a part with text.** A `Button` of that size keeps its own 11.1 px.
- **Tables:** `DataTable` takes `Size::Size(scaled(26., cx))` and the same `header_row_height`.
  It keeps the widths of its columns, so call `refresh` when `Theme` changes. The width of a
  dock is the same, with `set_dock_size`.
- **Differences:** a `Diff` always gets `.text_normal()`. Without it the text is 48 px at 200%.
- **Dialogs:** a `Dialog` or `AlertDialog` gets `.width(scaled(448., cx))`.

## Ready to use

| Part of the design | Component | Know this |
| --- | --- | --- |
| Panels that move, split and stack | `DockArea` with `DockSkin` | A saved layout keeps panels it does not know. A panel cannot float or leave its window. The sizes of the sides are pixels, so we fit them to the window and the text size. Its edges and the buttons to close a side are not reached by the keyboard, so we have actions for that. Its tabs always have a button with three dots when one of them can close, close without a question, and cannot be dragged when they are the only one of a side. So its `TabBar` and `Tab` stand in our own head, `workspace/heads.rs`, with our buttons. It takes a panel only where another one is, so we add places to drop at empty sides, and draw the empty middle ourselves. It takes the shares of a saved split for pixels, and counts hidden parts, so we keep the shares ourselves and give it the sizes. A part never gets smaller than 100 pixels and then stands outside the window, so we leave out what has no room. `TabBar` shows its list of hidden tabs always or never, so we ask its scroll handle whether something is hidden. That button is named `more`, and a button of ours in the same bar needs another name, or the two share one menu |
| Tabs of scenes and files | `TabBar` and `Tab` in the head of a panel | A middle click and the x close, after a question when work is not saved. The right-click menu is ours |
| The bar at the top | `TitleBar`, `Toolbar`, `ToolbarGroup`, `DropdownButton` | Nothing moves to a menu by itself when the window is narrow |
| The bar at the bottom | `StatusBar` | Its two ends both get smaller in a narrow window. Ours stand in its middle, so that the end stays whole |
| Menus in the window | `AppMenuBar` | Its words stay in the order from left to right in Arabic and Hebrew. When the menus do not fit, the row scrolls |
| Right-click menus | `NativeMenu` | It shows no shortcuts and no red item |
| Scene tree, folders of the assets | `Tree` | `set_items` clears the selection, so we put it back by id. Search and dragging are ours |
| Pages of Home and Settings | `Sidebar` | Collapsed it is 48 pixels at every text size, and cuts its icons at 200%. The start screen then shows a column of `Button` |
| The bars at the left and the right | `Toolbar` of the base layer with `Button` | It goes up and down with the arrow keys. Each button is also a stop of the Tab key. GPUI shows a tip for the pointer only, so the bar draws it for the keyboard |
| Place in the assets | `Breadcrumb` | |
| Projects, checkpoints, problems, activity | `List` | It has sections, search and rows of different heights. The heights need `variable_item_height`. While it is not drawn it cannot have the focus, so the page has a focus of its own |
| The badge of a project | `Avatar` of [Base](https://gpui-kit.com/base/primitives/avatar) | The finished `Avatar` chooses its colour from the letters, and takes no other. Two projects with the same letters would look the same, and its contrast is 4.5 to 1, where our strong themes have 7 to 1. So the letters and the colour are ours, in `projects/badge.rs` and `theme/tints.rs` |
| The menu of projects | `Popover` with `Input` and `List` | The field stands outside of the list, because there are two buttons between them. A wrapper with the key context `List` gives it the arrow keys |
| Groups in the inspector | `Collapsible` or `Accordion` | |
| A number with X, Y, Z or a unit | `NumberInput` with `stepper(false)`, prefix and suffix | It takes only a point for decimals |
| On or off, one of a few, one of many | `Switch`, `ToggleGroup`, `Select` | A click on the chosen `ToggleGroup` item clears it, which we refuse. A segmented `TabBar` shows its choice too weakly in the dark |
| Names with check marks | `Combobox` with several choices | |
| A value on a scale | `Slider` | It can be logarithmic, and it says when dragging ends |
| A colour | `ColorSelect` | It keeps the lighter field of GPUI Kit, also with `bg_field`. It holds 0 to 1. Brighter light is a colour with a strength |
| Hour of the day | `TimeField` | |
| Settings and project settings | `Settings` | One column. It can open at one setting. It writes at every letter, so a project needs our own fields |
| Dialogs with fields | `Form`, `Field` | |
| Cards of which you choose one | `Radio` and `RadioGroup` of Base with our look | Arrow keys come with it |
| Two versions of one value | `Radio` and `RadioGroup` of the component library, in `scenes/compare` | The words of a `Radio` are also its name for a screen reader, so the value goes into `accessibility_label` |
| Command palette, and the matches in the add window | `Command` | Groups and no submenus. It finds exact text only, so the palette searches by itself and gives the list what fits. The selected row goes below the scroll bar and has no edge in a contrast theme, so the palette draws its own over it. The arrow keys skip a disabled row, so ours is only drawn in grey. A dialog around it has a name only with a title |
| Code editor | `Editor` | Completion, errors and hover are ready to fill. Lines of our own inside the code are not possible |
| Changed code, and merging it | `Diff`, `DiffFile::parse_conflicts` | It scrolls itself, so it never stands in another scrolling area |
| A few lines of code with a message | `DiffFile::excerpts` | |
| The line above the terminal of the agent | A row with an icon, text and a ghost `Button` | It says what goes along with the prompt. Its height never changes |
|| Tables, such as languages and add-ons | `DataTable` | Row heights do not follow the text size, so we pass one. `cell_label` and `cell_text` are ours |
| Short fixed tables | `Table` | |
| Names with values, only to read | `DescriptionList` | |
| Lines and bars that you look at | `Chart` | No clicks and no keyboard |
| Progress, first build, background work | `Progress`, `Stepper`, `Spinner` | |
| A message for the whole window | `Notification`, through our `messages` | One at a time. Its words are in a `LiveRegion`, because a `Notification` alone is not spoken. It can also go to the system |
| A message in one panel | `Alert` | |
| Two buttons before something is lost | `AlertDialog` | |
| More choices or content | `Dialog` | It puts the focus on the first control, so we set the focus ourselves. Enter runs `on_ok` when no button has the focus, so a question about safety returns `false` there |
| A command to copy | `Clipboard` | Each one needs an id of its own |
| Empty panels | `Empty` | A `Label` in it has its own colour, so we set the grey |
| Help beside the work | `TextView`, which shows Markdown | It fetches pictures from the internet, which we block |
| Shortcuts | `Kbd` | It writes `⌘P` on macOS and `Ctrl+P` elsewhere |
| Back and forward | `History` of Base | |

## Built from ready parts

| Part | Made of |
| --- | --- |
| Position, rotation and scale | Three `NumberInput` with a coloured letter. We add changing a value by dragging, which GPUI Kit does not have |
| Asset grid with pictures | `VirtualList` with our own tile |
| A field that takes an asset | `Select` with a small picture, and dropping onto it |
| Add window | `Input` above our own rows and tiles, with `uniform_list` for the tiles in sight, and `Command` for the matches while you type. In a small window a `PopupMenu` has the groups. No component has groups, pictures and search together. `Tabs` and `Sidebar` need the focus for their arrow keys, and here the field keeps it |
| Undo list | `List`, filled by our own commands (ADR 0020). `UndoHistory` does not let anyone read its steps |
| Comparing two pictures | Two `Image` and one `Slider` |

## Made by us

| Part | Why |
| --- | --- |
| 3D view, with bars and messages over it | It shows the picture of the engine, with its own keyboard and screen reader support |
| Handles, grid and shapes in the 3D view | The engine draws them (Bevy) |
| Terminal | GPUI Kit has none (ADR 0003). Its search is an `Input` with `Button`, its bar is the `Scrollbar` of Base, its questions are `Dialog`, and its menu is the native menu (ADR 0043) |
| One timeline for animation and cutscenes | GPUI Kit has none |
| Curves and gradients that you change | `Plot` only shows. We add points that move |
| Boxes with lines, for behaviour | GPUI Kit has none |
| Bars inside bars, for the profiler and the systems | `Chart` has one value for each bar. `Plot` and `Stack` help |
| Lines of a file that a person agrees to, before they are written | `pieces::change`. `Diff` needs a fixed height and scrolls inside it, and then the new line can be hidden below a long old one |
| Scene differences and merging | Only we know what a scene means |
| Wave and level of a sound | GPUI Kit draws only a live microphone |
| Recording a key or a controller button | GPUI Kit has none |

These need the most time, so each one starts with a small test of its hardest part.

## Panels in JavaScript

`gpui-shell` lets a person, or an agent, add a panel as a script. A script gets no files, no
network and no programs unless the app allows it. That fits games that need a tool of their
own, and [ADR 0023](adr/0023-extending.md) says that a completely free panel needs a new
decision.

We wait, because `gpui-shell` is a preview and the scripts run in the process of the shell.
Until then a project gets its own tools as data that Wrensmith draws. Saved layouts already
use permanent names for panels, so script panels can come later without a change.
