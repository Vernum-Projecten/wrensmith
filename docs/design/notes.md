<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# What the pictures do not show

On 2026-12-29 the first designs were held against the 129 component pages of GPUI Kit 1.2.0
and its design guide. The [pictures](../design/README.md) were drawn again with the result. This page
holds what a picture cannot show, for the person who builds the screen. Nothing was run, so
each point is tried again then. A point leaves this list when the app has it.

## For every screen

- `Kbd` writes the shortcuts: `⌘P` on macOS and `Ctrl+P` on Windows and Linux.
- A button with only an icon has a name and a tooltip.
- Two columns go below each other in a narrow window and at 200% text. Wide tables keep
  their first column in place and scroll sideways. Cards wrap.
- `Dialog` puts the focus on its first control, and its footer does not wrap by itself. We set
  the focus on the safe button and turn wrapping on. Only the middle part scrolls.
- `Diff` needs a fixed height and scrolls itself, so it never stands in another scrolling area.

## Where GPUI Kit differs from the pictures

Found on 2026-12-29 with every component in our theme. No theme and no style changes these.

- The keys beside an item in a menu inside the window, and in a tooltip, are 11.1 px at 100%.
  So are the names of groups in `Sidebar` and `Command`, and the head of a file in `Diff`.
- The bar of a `Slider` is thinner than in the pictures, and the empty part is a pale form of
  its colour.
- The chosen part of a segmented `TabBar` is only a little lighter than its bar in the dark.
  `ToggleGroup` comes closer to the switch between 3D and 2D.
- A `NumberInput` puts its number in the middle.
- A menu or a list that opens has a thin and pale edge, also with strong contrast.

A few colours differ a little from the pictures, so that text stays readable on a selected row,
in selected code and on a button to delete. These are red, the grey of comments, and what is
behind selected text.

**The edge of a field is pale on purpose.** Its contrast with the panel is 1.32 in the dark and
1.38 in the light, as in the pictures, because an inspector has dozens of fields and strong lines
around each make it hard to read. A field is still recognised without its edge: it has a name
beside it, a value or a hint inside it that is readable, a fill of its own, and a clear blue
line when it has the focus. With strong contrast every field has an edge of more than 4.5.

## The frame

- **The bar at the left** is `Sidebar` once its icons grow with the text, and a column of its buttons before that
  ([ADR 0057](../adr/0057-places-at-the-left.md)).
- **The + after the tabs** stands at the far right, where `DockSkin` puts panel buttons.
- **Windows and Linux:** the project name stands in the middle of the room between the menus and
  the window buttons. In a narrow window it goes first.
- **Linux:** the window buttons follow the desktop, so they may stand at the left or be
  missing. When the system draws its own title bar there are two bars.

## Scene and tools

<<<<<<< HEAD
- **Scene tree:** only the arrow of a row opens it. `Tree` opens a row with a click on it too, so
  the row takes the click first. Its right-click menu is that of `Tree`, which has shortcuts.
- **Message box:** a `Popover` closes when you click outside it. Here you click in the 3D view
  to add a thing, so only Escape and the cross close it.
=======
- **Scene tree:** a click on a thing with children also opens or closes it in `Tree`. We want
  only the arrow to do that.
>>>>>>> 449f1121 (docs: every screen in the new window, without a text field of our own for an AI)
- **Add window:** the left and right arrow go between groups and pictures, and typing starts the
  search from anywhere in it. Escape first clears the search, and then closes.
- **Axes:** X is `#df2a2a`, Y is `#4ade80` and Z is `#3072f0`, and an older picture that still shows another
  red or blue gets these when its board is drawn again.
- **Assets:** a double-click opens, and so does Enter. In the drawing on the canvas one click
  opens, because a drawing has no double-click.
- **Right-click menus** are `NativeMenu`, without shortcuts and without red items.
- **Terrain:** the brushes are tiles on the `RadioGroup` of Base. Ground layers change order by
  dragging and with the keyboard. The eye says "shown" or "hidden" to a screen reader.
  "Keep away" takes several values.
- **Physics:** each cell of "What collides" has a name, such as "Ground and Food". "Touches"
  takes several values.
- **Light and sky:** the slider of the sun runs over a large range of lux, so it is
  logarithmic. The hour is a `TimeField`.
- **The colour of a shape:** each shape has its own, so a change never colours another one.
- **Choose a colour:** the sliders, the code and the ready colours come from the colour picker of
  GPUI Kit. The colour field, the pipette and the numbers for red, green and blue are not in it,
  so we add those around its state. A glow brighter than white is a colour times a strength,
  because the picker cannot go above 1.
- **Fields that open:** each change shows in the scene at once and is one step to undo. Escape
  closes and puts back what was there. All of it works with the keyboard.
- **Sound:** the mixer scrolls sideways when it does not fit.
- **Behaviour:** the list beside the boxes is the way for keyboard and screen reader.
- **Animation and cutscene** share one timeline, with one ruler and one zoom. Its rows grow
  with the text.
- **Game menus:** the arrow keys move the selected box.
- **First steps:** the card stays inside the window and does not cover the thing it explains.

## Inspector

- **Units:** the small button beside a name changes the unit of that one field. The app
  remembers it for that field. The file always holds what Bevy stores.
- **Four sides:** the chain button joins or splits them. Splitting gives all four the same value.
- **Groups:** a group such as "Picture quality" shows several components of Bevy as one. A
  search for the name in Bevy finds it too.
- **What the camera sees** draws the scene a second time. It is off by default on a slow
  computer, and its cost is measured first.

## Git

- **History:** a `DataTable` or `VirtualList` with a column that we paint for the lines. A
  person with a screen reader hears the branches and parents of a commit as text.
- **The colour of a line** says nothing alone. The names of the branches stand in the row.
- **List of branches:** a `Tree` in a popover that is never higher than the window. The commands
  at the top stay in place and the branches scroll. "Recent" holds five. The slash in a name
  makes the folders, and a setting turns them off. A search shows a flat list.
- **Clean up** shows the merged branches first and deletes what you leave checked. It never
  offers the current branch or one that you keep at the top.
- **Commit numbers** are short in the list and whole when you copy them.
- **Errors of Git** show in full in a window that you can copy from, with our advice above.
- **Two versions of code:** `Diff` of GPUI Kit knows conflicts and shows two sides. The three
  columns are ours. In a narrow window the result stands below.
- **Every AI tool:** the button is "Ask about this…" and puts the conflict into the prompt of the tool that you chose.
  It is not there without one.
- **Counts:** the numbers behind Pull and Push come from the last fetch, and the
  tooltip says when that was.

## Agent, code and messages

- **Agent:** the terminal shows what the program of the vendor draws, and we draw nothing in it. That a tool waits comes
  from the tool itself, and about a tool that does not say it we say nothing.
- **The line above the terminal** keeps its height with and without a selection, because a terminal that changes its
  size draws its whole screen again.
- **Code:** the editor has no buttons inside a line. "Ask about this" is our own button over
  the editor.
- **Build error:** the message stands below the code, and the bar in the 3D view is an `Alert`
  in that view. A `Notification` would cover the panel below.
- **Get from Git, Learn and Waiting** are on the picture of Home and not in the app. They come
  with their features. So do pictures of projects, because nothing makes one yet.
- **MCP server:** the title and the server buttons stay, and the rest scrolls. Without
  connections it says that a tool connects by itself when it starts in the project.
- **A model to look at** is not in the project before "Put it in the game".
- **Draw:** "Add a thing from the scene" is the way without a mouse.
- **Profiler and systems:** a `Chart` has no clicks and no keyboard. Buttons go to the slow
  frame before and after, and the same numbers stand in a table.
- **Languages:** `DataTable` has no key to change a cell. Enter opens it, Enter keeps it and
  Escape leaves it.
- **Keys and buttons:** `Kbd::label` writes the keys of the game as words, such as Shift.
- **Game stopped:** a card in the 3D view takes the focus and is announced. The console and
  the inspector stay usable.

## Nothing gets lost

| Screen | The focus starts on | Escape and the cross |
| --- | --- | --- |
| Unsaved work | Save and close | Cancel |
| Recovery | Bring my changes back | The choice comes back at the next start |
| Compare with the file | Keep both, or the first thing to choose | Nothing is written |
| Connect an AI tool | Add and connect | Not now |
| The export runs | Hide | Hide, and never Stop |
| Update | What changed | Later |

"Throw away" in Git asks first, because it cannot be undone.

- **Update:** the words, the arrow and the colour of the button say the same, so nobody has to see green.
  The changes are Markdown in the `TextView` of GPUI Kit. No picture is loaded from the internet, HTML does
  nothing, and a link opens the browser. An app from `apt`, winget or Homebrew says how to update there.

## 2D games

- **Switch 3D or 2D:** each scene opens the right way. The switch is there for a scene that
  holds both kinds, and then shows one kind at a time.
- **Handles:** Bevy draws its own handles with a 3D camera. S8 finds out what a 2D view needs.
- **Tiles:** the brushes work like those of terrain, and each one has a key. Tiles that you
  place in one drag are one step to undo.
- **Frames:** the arrow keys go to the frame before and after, and moving a frame works with
  the keyboard too.
- **Cut a picture:** the numbers of the frames stay the same when the picture is saved again
  with the same size. When the size changes, the app shows the clips that no longer fit.

## Not drawn yet

- An empty 2D scene, playing a 2D scene, and the collision shapes of tiles.

- An export that fails.
- Missing files with hundreds of rows.
