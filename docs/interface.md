<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Interface guide

How Wrensmith should look and behave. It follows GPUI Kit's
[design guide](https://gpui-kit.com/docs/design-guides/) and adds what is specific
to this app. The layout is a plan that the first working version tests.

## Character

A professional game editor: calm, precise and fast. The game and the code are the colourful parts, so the
interface around them stays neutral. One accent colour marks the main action and
the current selection.

## Look

The app has four themes of its own: light and dark, each with a normal and a strong contrast.
It offers no other themes. View changes all of it, every window follows at once, and the choice
stands in the [settings](settings.md) for the next start.

| Choice | Values | From the start |
| --- | --- | --- |
| Light or dark | As the system, light, dark | As the system |
| Contrast | As the system, normal, strong | As the system |
| Size of the interface | 75 to 200 percent. The menu goes through 75, 90, 100, 110, 125, 150, 175 and 200 | 100 percent |

Text has a contrast of at least 4.5 to 1, and 7 to 1 with strong contrast. A test checks
the pairs of text and background that our screens use, so a new pair belongs in it.

**As the system** follows "Increase contrast" of macOS, the contrast themes of Windows and "High contrast" of
GNOME, also when they change while the app runs ([ADR 0055](adr/0055-look-of-the-system.md)). KDE tells no app
which contrast it has, and the settings say so there.

- In a contrast theme of Windows the app has the eight colours of that theme. Light and dark are no choice then. A
  chosen row has an edge, which every list of ours gets with `edge_of_choice`. The main button and the chosen page at
  the side are filled, because they have a text colour of their own. Errors and warnings keep their icon and their
  words. The 3D view keeps the colours of the game.
- With strong contrast of any kind a line below the open tab says which one it is.
- What has the focus has a ring of 3 pixels around it with a contrast of at least 3 to 1, or a line of 1 pixel where
  there is no room. Nothing else has that colour. A test goes through the windows with the Tab key and looks for it.
- The size of the interface is multiplied with the text size of the system, and goes to 225 percent together.
- "Strong contrast" in the View menu turns it on or off, also when the system turned it on.

The blue of a chosen row is as clear as the words, the keys and the status colours on it allow, and a test holds their
contrast. A plain button without a fill gets grey under the mouse. It is made with `flat`, because `ghost` of GPUI Kit
takes the blue of a chosen menu item there. A button that GPUI Kit draws inside a part of its own keeps that, such as
"File" in the row of menus on Windows and Linux.

A view takes a colour by its name in the theme, and never writes one:

| In the design | In `cx.theme()` | Dark | Light |
| --- | --- | --- | --- |
| Window, behind panels and whole pages | `tab_bar` | `#0a0a0a` | `#e8e8e8` |
| Panel, dialog, menu | `background`, `sidebar`, `popover` | `#171717` | `#ffffff` |
| Bars at the top and bottom | `title_bar`, `status_bar` | `#202020` | `#f3f3f3` |
| Field | `.bg_field(cx)` | `#0f0f0f` | `#f6f6f6` |
| Edge | `border` | `#2e2e2e` | `#dbdbdb` |
| Text, and text beside it | `foreground`, `muted_foreground` | `#f5f5f5`, `#a3a3a3` | `#171717`, `#525252` |
| Main action | `button_primary` | `#1d4ed8` | `#1d4ed8` |
| What is on | `primary` | `#2563eb` | `#2563eb` |
| Selected row | `list_active` | `#1d3963` | `#d2e2fa` |
| Link, and words of the selection | `link` | `#93c5fd` | `#1d4ed8` |
| Wrong, good, take care | `danger`, `success`, `warning` | `#fa8080`, `#4ade80`, `#fbbf24` | `#a91919`, `#166534`, `#92400e` |

**Sizes.** GPUI Kit has one number for every size, the root size, and draws the text of
buttons, fields, menus and tables at 0.875 of it. Our root size is 13 / 0.875, which is 14.86
pixels, so all of that text is 13 pixels. The root size also sets most heights and gaps, so
they grow with the text. A view uses `text_normal` and `text_small` of `theme::TextSizes`.

Some sizes are pixels in GPUI Kit. The app or the view has to give these for each size:

| What | How it grows |
| --- | --- |
| Our bars at the top and bottom, and where messages and sheets start below it | The theme does it |
| Width of a dialog | `.width(scaled(448., cx))`. The window limits it |
| Rows and columns of a `DataTable` | `scaled`, and again after every change of `Theme` |
| Width of a message (382 pixels) and of a sheet (350) | They stay, because together they just fit in the smallest window. Their text wraps |
| Space at the sides of fields, cells and messages, bars for scrolling, buttons of the window | They stay |

**Fonts.** The interface uses Inter, and code, numbers and the terminal use JetBrains Mono.
In the app they are called Wrensmith Sans and Wrensmith Mono, so an installed font with the old
name cannot take their place. Both come with the app, so it looks the same everywhere. They hold Latin, Greek and Cyrillic.
Each system adds its own fonts for Chinese, Japanese, Korean, Arabic, Hebrew and emoji. A Linux
without such a font shows boxes, so our Linux packages will ask for the Noto fonts.

## Messages of the app

A question or a message can come between looking and clicking. So its buttons take no click, and a question no
Enter or Space, before it was there for half a second. Escape and what you type in a field always count. This is
in one place for the whole app (`window/questions.rs`), so a new question needs nothing for it.

What the app itself has to say stands in one card at the bottom end of the main window. At the
top it would cover the buttons of a page. It never takes the focus and never goes away by itself. While a
dialog is open in the window, the card goes to another window of the app, or waits until the dialog is gone. In a small
window it would cover the buttons. So a dialog that stays open after something went wrong says that itself.

- **One at a time.** The most important one comes first: a choice that was not saved, then a
  part that stopped, then the settings file, then the start, then an earlier crash. The card says how many follow.
- **It says what to do,** and offers it as a button where the app can help: try again, show the
  file, show the report. Close is always there. Tab reaches each button, and Escape closes.
  When large text does not fit, the arrow and page keys scroll it, and the buttons stay.
  Closing gives the focus back to where it was.
- **It goes when it is no longer true,** such as after you repair the file.
- **A closed message does not come back** for the same problem. When one of two wrong values is
  repaired, the other one stays silent. Another wrong value is a new problem, and the message
  then names only that one.
- A screen reader says the words when the card appears.

The list of GPUI Kit around the card is a stop of the Tab key that shows nothing. We take it out
of the order, because it only helps when several notifications lie on each other.

In the settings window the card has a place of its own below the pages, never much more than half of the
height. There it would otherwise cover the buttons that repair what it names.

A view gives a message with `messages::show`, and takes it back with `messages::withdraw`.

## Main window

The window follows what Unreal Engine, Unity, Godot and Roblox Studio share, so a
game maker finds things where they expect them. The
[screen designs](design/README.md) show every screen and the logo, and
[the notes](design/notes.md) hold what a picture cannot show.

This is the window as it is planned from 0.3.0 on. The bars at both sides show icons, and the sketch has the first letter
of each.

```text
+--------------------------------------------------------------------+
| Home Project Branch | Undo Redo ...      | Play Stop | Find ...    |
+---+-----------+-------------------------------+----------------+---+
| S | Scenes |  | island.bsn                    | Inspector      | I |
| M | In this   | Move Turn Scale      Lit View | Transform      | A |
| E | scene     |                               | Mesh, material |   |
| A |           |            3D view            | Every          |   |
| M |           |          [selected]           | component      |   |
| S +-----------+-------------------------------+ of the thing   |   |
| C | Assets                                    |                |   |
| G | folders | previews of every asset         |                |   |
| - |                                           |                |   |
| A |                                           |                |   |
| T |                                           |                |   |
| C |                                           |                |   |
| P |                                           | Add component  |   |
+---+-------------------------------------------+----------------+---+
| [Work] Saved                      Errors  Warnings   [MCP 1 *]     |
+--------------------------------------------------------------------+
```

**What works today.** The frame has its bars, its panels, layouts and the command palette. A
project opens in it with these panels. A bar shows only what works. The
bars at the sides have Scene and the panels, and the project at the top left opens its menu. The other places and the
branch are planned.

- **Scenes**, at the left, lists every `.bsn` file below `assets`. A click or Enter opens one in a
  tab in the middle. A file that comes, goes or gets another name is in the list within two seconds
  while the window is in front, and at once when the window comes back. In a very large game, or while
  the computer is very busy, it takes longer. The tabs open again with the project. `Mod+W` closes one
  while it has the focus, and a middle click does too.
- **Game**, in the middle, has the [build](#from-the-first-start-to-a-built-game) and what to know
  about the project.
  A game from an older Wrensmith has an older version of our library. Then a note says so in one sentence, with "See
  the change…" and "Not now". The question shows the line of `Cargo.toml` before and after, says that the next build
  takes longer, and writes only after a yes. Only the version in the line changes. The note then offers to go
  back to the old version by its number, which works while the file stays as the app left it. After "Not now" the app does not ask again for that
  version. The problems still name it, and "Use the newer library…" in the menu Game opens the question again. A build
  that runs begins again with the new line, and a game that runs goes on. A newer library than that of this Wrensmith
  stays, and so does a line with a folder, a branch or a commit.
- **Inspector**, at the right, has the thing that was selected last: its name, its transform and all its parts, also those
  that the game adds by itself. Enter, or leaving a field, makes one step for undo. Escape brings the old value back. A comma counts as the
  point, and the unit can stand behind the number. Saving and closing take a text or a colour along that is still in a field, and closing
  says which text is no value. When the 3D view or the disk is too busy to take a change, closing waits two seconds and then
  names what is still on its way. Saving waits for it once more, and nothing closes without it. A change that does not work meanwhile keeps the
  question open, with the reason. When everything arrived, the question says "There is nothing to save now." and stays until the person answers.
  A value that differs from its start has a brighter name, and beside it a button that brings the start back.
  The room for that button is always there, so a change moves nothing.
  A drag to the side on the letter or the name of a number changes it, and the 3D view follows. `Shift` goes ten times as
  fast and `Alt` ten times as slow, and the whole drag is one step for undo. `Escape` brings back
  the value from before, also after a save in the middle. A save, or an edit by an AI tool, splits the drag into more steps.
  A colour follows in the same way while its picker is open, but that of a simple shape comes when the picker closes.
  The field of a colour opens with its code, and three ways to choose: a square with all shades of a hue, sliders, and ready
  colours. The pipette takes the next click in the 3D view, on all three systems, and `Escape` puts it away first. Below are
  the colours that the scenes of the game have most, and those that the person chose last, in `colours.toml` in the folder
  with the data of the app. "Brighter than white" multiplies the light of a colour. The file has only the light, so a dark colour
  that glows comes back as a light one with less glow the next time.
  A ready curve of Bevy for a movement has its picture in the list, with the usual ones first. No component of Bevy 0.20.1 has
  one, but those of a game can.
  A colour that is too dark to be brighter than white says so, and so does a number that its field cannot have. A click on
  a bar or a menu over the view is no click for the pipette. The pipette and the click for another thing end each other.
  What has no field yet, such as a list, shows its value with a lock and the reason. While the 3D view does not have the
  scene, the panel shows what the file says, and nothing can change.
  A simple shape has the row "Colour" below "Mesh". Each colour is a small file of the game, such as
  `assets/materials/ff8800.gltf`, that Bevy reads by itself. It comes when the person closes the field of the colour,
  and it never changes after that, so no other shape changes with it. A material of a model or of the game is locked.
- **Problems**, at the bottom, has what the compiler says, the older library of the game, and what the 3D view says about the open
  scenes: the parts that it leaves out, and the files that are missing, too large or slow. Each one
  has its file, and the errors stand first. The numbers in the bar at the bottom count both and go
  there. What belongs to a scene goes when its tab closes.

The tab of a scene has its 3D view. It needs no build of the game, and nothing of it runs before the
person trusts the project. The engine draws one scene at a time, which is the one in use. It hears
the pointer, the wheel and the keys while the picture is live. The keys of the app come first, so
Tab always leaves the view.

While there is no picture, a card in the tab says why:

| State | What the card offers |
| --- | --- |
| The 3D view starts, or opens the scene | Nothing. It goes on by itself |
| The picture lacks something for longer than 2 seconds, because the graphics card gets ready. On Windows that can happen at each start | That it does, and how long it can take. It goes on by itself |
| It stopped unexpectedly | Nothing. It starts again with the same scene, after pauses of 0, 1, 4 and 15 seconds |
| It stopped five times in a row, said nothing for a minute at its start, or cannot start | The reason, and "Start it again" |
| The graphics card did not open five times in a row, or its driver refused a shader and no scene was open | That reason, and "Start it again". No scene is closed or counted for it |
| Its driver refused a shader five times in a row with this scene, or three times after a minute of work | That reason. The scene stays closed until "Open it again", and the others open |
| The engine says that it stopped because of this scene, it stopped twice in a row while it opened it, or it stopped three times while it was open and never worked for an hour | The reason when the engine knows it. The scene stays closed until "Open it again" |
| Nothing stands in the scene | That it is empty, and "Add something" |
| The scene has a mistake or is gone | The reason with the line, and "Open it again" |
| It does not answer for 5 seconds, or a scene takes longer than 2 minutes | "Start it again" |
| The project is not trusted | "Look and decide" |
| The folder of the project is not there | Nothing. The scene opens when the folder is back |
| The system does not say which folder it is | "Look and decide". The scene opens when the system says it again |
| The disk of the project gives no answer for a minute | "Start it again" |
| Another scene is in the 3D view | "Show this one" |

When another program removes the file of an open scene, the picture stays and a line at the bottom of it says so, with "Save it
again". When that fails, the reason stands there. When the file comes back with a mistake in it, the line says that the app
still has the scene from before. The scene stays in the list with "Not on the disk", also after its tab
closed, and the bar at the bottom names it. All of it goes when the file is back.

Save, Undo and Redo are in the menus and on their usual keys, and Undo and Redo in the bar at the top too. To start the
game saves every open scene first. When one cannot be saved, its file is gone or a field has no value, no game starts. The
corner says which one and why, with a button that shows it. "Stop the game" calls off a start that waits for the disk.
Save, Undo and Redo are about the scene in the 3D view, wherever the focus is. Only a text that has the focus takes the keys for undo and redo for itself. Undo and redo
select what the step was about, so you see what came back. When a click loses two or more selected things, undo first
selects them again, until the next edit. When a save fails, the same line over the picture gives the reason. With large
text in a small window the words of such a line have the whole width, and the button stands below them with its name.
The line can cover the whole view then, and longer words scroll. Over a card, such as that of an empty scene, and in the
inspector it takes no more than half, and scrolls with its buttons. When another program changed the file and the scene
has work that nobody saved, the line asks what should stay. "Keep both" takes the changes of the file beside yours in
one step, which undo takes back. "Use the file" takes what the file has, and undo brings the work back. "Save over the
file" writes the scene. Undo that takes the work of the other program out of the scene brings the question back, so no
save writes over that work by itself. A file that is no scene any more has the last button too.

"Compare…" opens a window that names what you changed and what changed in the file. When both changed the same thing in
another way, you choose for each one which counts, and "Keep both" waits for that. A line stands below each number that
is not what it was. A question about a thing that one of the two deleted also names what the other one changed in it,
because that goes too. Two values that differ never look the same, and things with the same name have what they are in
beside it. Nothing is written to the file before you save. Every button counts only for what the window showed: when the
scene or the file changed since, it asks once more. "Save over the file" in the bar does the same. Where the view has
little room, the line has only "Compare…", and its window has the other buttons. In the smallest window with large text
the whole first choice is in sight, and how many are left stays in its place while the choices scroll.

"Save all" in the File menu writes every open scene with unsaved work, also one without a tab.

A tab with unsaved work has a dot before its name. A name that you still type in the tree and a thing that you still drag
count as work too, and a save takes the name along. Before such a tab, its project, the app or a restart for a new
version closes, one dialog names the scenes and offers to save them, to close without saving, or to cancel. It closes
only when every scene is saved. When a save fails, the dialog stays and says why below that scene. A scene whose file is
gone says there that all of it would be lost. "Close without saving" throws away the work that the dialog names, and no
other. What happens stands above the scenes, and the buttons below them. The arrow and page keys show the rest when it does not
fit. Below a scene that could not be saved stands "Save a copy elsewhere…", which opens the window of the system for choosing a
place. The dialog then says where the work is, and closes only after "Close". Two scenes never go into one file, and the dialog
waits while the window of the system is open. Before the app ends, it looks once more at every project, because a person can
go on in another window. When only a game still runs, the dialog asks about
that alone: "Stop the game and close?" When the system ends the app, such as at a shutdown, nothing asks, and the work comes back
at the next start.

The list also shows scenes with work from an earlier time that nobody saved, such as after a crash. "Not saved yet" stands
below a scene whose file has older contents, and "Not on the disk" below one without a file. A click opens the scene with
that work. "The game starts here" stands below the scene that the game opens first. Wrensmith reads that from
`src/lib.rs` or `src/main.rs`, when the code opens one scene as our templates do. Else it says nothing.

"New scene…" below the list, in the File menu and on `Mod+N` asks for a name, a folder in `assets`, and whether the scene
starts in 3D, in 2D or empty. What the first scene of the game has is chosen already. The scene then opens. It never goes
over a file that is there, and a name that one of the three systems cannot have is refused with the reason.

A right click on a scene has Open, Rename, Duplicate, Delete and Show the file. `F2` and `Mod+D` do the same
while the list has the focus. Delete has no key, because the focus is in the search field: whoever empties the search with
a key held down would delete a scene right behind it. Delete is also in the menu Edit and in the palette.

- **Rename** is typed in the row. What is wrong with the name stands in a small box over the rows below, so none of them
  moves. When scenes or code name this one, Enter asks once more: a tick changes the name in those scenes too, and it is on
  from the start. All of it happens or nothing: when one of the files cannot be written, no name changes and a message
  says why. Once it began, the window stays until the disk is done. An open scene keeps its steps of undo, its unsaved
  work and what is hidden or locked in it. When one that uses it is open with unsaved work, the window says that its file
  gets the new name when it is saved. What could not be read, of the scenes or of the code, it says too. The code of the game stays as it is, and the
  window names the files that have the old name. The old name given back does the same in the other direction.
- **Duplicate** writes a copy beside it, such as `first-2.bsn`, also with what is not saved.
- **Delete** moves the file to the trash of the system, and a message says so. It asks first when other scenes or the code
  name it, when the game starts with it, or when it has unsaved work. With "Save and delete" the trash has that work too,
  and without saving it gets the scene as it was saved last. Once the work is in a copy elsewhere, the
  window says that only the scene goes, as it was saved last. When the system takes nothing into its trash, the file stays
  and a message has the reason. The words are "Recycle Bin" on Windows and "Trash" on macOS and Linux, as those systems
  write them.

A scene with work from an earlier time has to open before its file can change, and one without a file has to be saved.
None of this is a step of undo in a scene. You give the old name back, or put the file back from the trash.

### The assets

The panel "Assets" at the bottom shows every file below `assets`, and only once you trust the project. Before that nobody
reads the folder. Hidden files stay out.

- **Folders and files.** At the left is the tree of the folders, each with the number of files in it and below it. At the
  right is the open folder, as pictures, as a list or as names. A double click or Enter opens a folder here and a scene
  in its tab.
  The path at the top goes back to each folder around it. The back and forward buttons of a mouse work, and so do the keys of the file manager:
  `Cmd+Up`, `Cmd+[` and `Cmd+]`, or `Alt` with the arrows on Windows and Linux. Whoever goes up sees where they were.
- **"View"** in the bar has the looks: pictures, the list, or "Compact" with only the icons and names, as many beside each
  other as fit. Pictures come in Small, Medium and Large, and the other looks have these in grey. "Sort by" has what the
  files are sorted by, and with which end they begin.
- **The list** has Name, Kind, Size and Changed. A click on a title sorts by it, and the next click turns the order.
- **Search** begins with a letter while the files have the focus. While the folders have it, the letters go to the folder
  with that name. It looks in the open folder and everything below it, and
  each match says its folder. Beside it you choose the type. When nothing is found, the panel offers
  "Search in all folders" and "Show all types", each only when it helps.
- **The line at the bottom** counts what is here. For the chosen file it says how many scenes use it. The app reads the
  scenes only for that one file, as they are on the disk, and the line says when one could not be read.
- **A look takes its time in the background,** every two seconds while the window is in front, so the files of other programs
  come by themselves. When a look does not finish, a line over the bottom says so, and everything that was found can be used. The numbers
  then say "More than" or "At least". Only where more time can help there is "Look again".
- **With little room,** such as at 200% in the smallest window, the panel is a list without the tree. Its first row goes up
  a folder. The search is a button beside the title, the types and orders are in "View", and a button lets the panel
  fill the window.

Each project remembers its open folders, the folder in front, how the files look and how large the pictures are.

The panel "In this scene" shows every thing of the scene in front as a tree, with the scene at the top and the number of its
things. A thing without a name shows in grey what it is. What is chosen here is chosen in the 3D view too, and the other
way round, and the tree opens itself so far that you see it. A click only chooses, and the arrow of a row opens it. `F2`,
a double click or the right-click menu changes a name. `Enter` or a click elsewhere keeps the new name, and `Escape` the
old one. `Delete` removes what is chosen, with everything in it. Then the thing behind it is chosen, or else the one before
it or around it, so the keys go on from there. When the last thing goes, nothing is chosen. In the 3D view `Delete` leaves
nothing chosen.

Drag a row between two others, or onto one to put it in there. What is chosen goes along. `Alt` with the arrows does the
same. A thing keeps its place in the world when it goes into another one, and only the running 3D view knows that place.
While the view is busy, such a move or a step with an arrow key waits up to ten seconds, and then a message says that
nothing was changed.
So without the view such a move stays undone, and the panel gives the reason below the tree. It also says there when a
thing looks different in its new place, which happens to a turned one in something that is scaled unevenly. Each of these changes is one
step of undo.

`Delete` right behind a click in the view is for what that click chose. Until the view says what that is, everything that
a person does to a scene waits, and then it goes in its order. When the view does not say it within two seconds, a
command for the chosen things does nothing and a message says so, until the person chooses something again. A click on a
dim view is the same. What was pressed behind that command does not happen
either, such as undo, but a save always does. Closing waits in the same way before it asks about unsaved work.

The plus at the end of the field above the tree opens "Add something…", and its tip has the keys. Without an open scene
neither of them is there.

The field above the tree finds things by their names, or by what they are when they have none. The tree then shows what
it found with everything around that. `Enter` chooses the first one, and `Escape` shows the whole tree again.
Meanwhile only what it found can be chosen, so `Delete` and the other commands never reach a thing that you do not see,
apart from what is inside a thing that it found. The search ends when you choose something else in the 3D view, or when another scene comes to the front.

`Mod+G` puts what is selected into a new group, which comes in the place of the first thing and stands in the middle of
them. Everything stays where it is in the world. A group has the sign of a folder. It is a thing that does nothing but hold others, so `Mod+Shift+G`
takes the things out of it and removes it. Anything that is more than that says so and stays. When a group is hidden or locked while you take it
apart, its things stay so. Something that looks different in its new place, because what is around it is scaled unevenly,
says so in a message. A group stays when a value in the scene points to it by its name.

A thing without a `Transform`, such as one that only holds others, moves nothing that is in it. When something with a place
goes into it, or into a group there, the same step gives it a `Transform`, so the thing stays where it is. A note says so
with its name. When other things are in it, the note adds that they can stand elsewhere now, where the file has them. A menu gets none, because a 3D thing has no place there.

The eye at the end of a row hides a thing in the 3D view with everything in it, and the lock lets a click there go past
it. Both show on a selected row, below the pointer, and always when they are on. The names of what is hidden along with
a thing are grey too, and only the thing that hides them shows its eye. `H` and `L` do the same for what is selected.
Letters in the tree are only commands. It does not go to a name that you type there, because "chair" has an `H` in it. The
field above it finds names.
They change how you see a scene while you work: the file, the list of undo and the game have nothing of it. A hidden or
locked thing can still be chosen in the tree, and it has no handles.

The 3D view does not delete, cut, duplicate or move a thing that is hidden itself or sits in something hidden, and it
pastes nothing beside one. It says why. Copy works. A thing that shows can have something hidden inside, and that goes
along when you move or copy it. When you delete or cut it, a message says that something hidden is gone too, and has a
button for undo.

When you hid everything, a line at the bottom of the picture says so and has a button that shows it all. Everything is
as you left it when you open the scene again. When a thing has another name or place by then, it shows and is not
locked.

Cut, copy, paste, duplicate, rename and delete are about what is selected, in the 3D view as in the tree. What you paste
comes behind the thing that was selected last, or at the end of the scene, and is selected then. It can come from another
scene. Other programs see the text of the copied things. When you open a scene, its tree comes before the other tabs
beside it.

A bar over the picture has the tools, in the corner where a line begins: Select, Move, Turn and Scale.
`Q`, `W`, `E` and `R` choose them while the view has the focus, and the command palette has them too. While a
button of the mouse is down, the same keys fly the camera. With Select a click only selects. The others show
handles at what is selected. The engine has the last word about the tool, and a new engine gets the same one. A
flat scene has no handles, so it has no bar.

The arrows, `Page Up` and `Page Down` do the same as the handles without the mouse: half a
metre, 15 degrees or a tenth of the size for each press, and each press is one step of undo. Left and right are the X
axis, up and down the Z axis, and the page keys the Y axis. Scaling always follows the axes of the thing.
`Shift` with the page keys makes the selection larger or smaller on all sides.

`F` brings the camera to the selection. Without one it shows the whole scene, so nobody gets lost. The View menu has it
too.

Two buttons in the bar have the steps: one for moving, with those for scaling in its list, and one for turning. Their
lists switch Snap on and off and say how large a step is, and choosing a size switches it on. The handles and the keys
take the same steps, and the next start of the app still has them. In a narrow view the bar goes on in a second line and
shows only icons, and one button "View" below it has what the bar at the end has. In a view that is also low, such as
with a panel open below, one line has the four tools and "View", and the axes and the steps are in the Edit menu.

`End` puts the selection on the ground, and the Edit menu and the right-click menu have it too. Each thing falls by
itself, the lowest one first, until it stands on what is below it. What is in one group stays together. Without
anything below, it comes to stand at the height 0. A thing that stands partly in the ground goes up, and one that is
wholly below everything goes up to the height 0.

"Put this camera where I look" gives the selected camera the place and the direction of the view, and keeps its own lens. A
light that shines to one side has the same, and both are in the Edit menu, the right-click menu and the palette. It is one
step of undo. From a straight side, which has no depth, the camera goes so far away that it sees as much from top to
bottom. In a flat scene it keeps its turn and its depth. A camera without a Transform gets one, and so does what is
around it, and a message names that.

The tree marks the camera that the game starts with by a flag: the one that is on, draws in the window and has the lowest
Order. Its tip says that code can choose another one. Two cameras that are on with the same Order have no flag, because
Bevy can draw either of them over the other, and a line over the bottom of the view names them, unless one of them draws
in a part of the window only. When no camera of a scene is on, a line says to switch one on, unless the
code brings one. That line stays away when the scene has a component of the game or of an add-on, or another
scene, because those can switch a camera on. In a small window both lines have a few words only, so that the tools stay
in sight, and a screen reader gets the whole sentence.

While one camera is selected, a small picture in the lower left corner shows what it sees, with the sky, the fog and
every other part of that camera, and without the grid and the marks. It is 16 to 9, the form of the usual window, and
it stays above the line at the bottom. A camera that is off says so in it. So does one that draws over another camera
or under one, one for a part of the window, and one that draws into an image or another window. For a part of the
window it has the form of that part, and the rest of the card stays plain. A camera that draws into an image is shown
16 to 9, whatever form the image has. The picture goes when it would cover more than 60 per cent of the width of the
view or half of its height. A grey line over the bottom of the view then says "Make the 3D view larger to see what this
camera sees.", or "No room to show what it sees." in a small window. A line that warns of something comes before it. What you hide in the 3D view is missing in it too, and so is the light while the view
shows "Unlit". Effects that change with time are not in it, such as eyes that get used to the light, and neither are
effects that the code of the game adds.

"Look through this camera" shows the scene with the place and the lens of the selected camera. The button in the title of
the small picture has it, and so have the right-click menu, the View menu and the palette. When you move the view, the
camera moves too, and each move is one step of undo. Moves that follow each other within half a second are one, such as
the lines of a wheel. Nearer means that the camera goes there, and its lens stays. For a camera without depth
nothing gets larger that way, so the wheel does nothing there. A change of the camera from elsewhere
takes the view along, such as an undo or a value in the inspector. A locked camera does not move, and neither does the
view. A blue frame and a line with the name of the camera say where you are, and a small window has only the name and the
button there, as it has below a line about the file.

"Back to my view" in that line, `Escape`, `F`, a straight side, another tab and the end of the camera lead back to where
you looked before, and the camera stays where you put it. Closing the scene or the app ends a move first, so the
question about unsaved work knows it. The app never starts in a camera. The view has the sky of that
camera. Its fog and its effects show in the small picture only.

At the other end of the view two buttons say how it shows the scene. "Lit" shows it with its lights, "Unlit" in the
own colours of everything, and "Wireframe" with the edges of every triangle, when the graphics card can draw those.
"Show" has the grid, the marks of lights, cameras and empty things, the sky, and "What the camera sees". What you hide
there stays hidden at the next start of the app, and the look begins with "Lit". Nothing of it changes the scene. A
flat scene has only "Show". The View menu has all of it.

The button "World" in the bar says whose axes the handles and these steps follow. With "Own" they are those of the
thing that was selected last. The Edit menu has both choices too.

When a scene does not take an edit, a message in the corner says "Nothing was changed" with the reason, and the things in
the view go back. A panel with a place of its own, such as a field of the inspector, says the reason there.

A drag of a handle goes on outside the window. It is one step of undo, and nothing of it is in the scene before
the person lets go. `Escape` and undo both take a drag back while it goes on.

The mouse in the 3D view does this. Each action is also a message, so that a key, a menu or an agent can do the
same.

| Mouse | What it does |
| --- | --- |
| Click | Selects what is in front. The next click at the same place takes what stands behind it |
| `Shift` and click | Adds a thing to the selection, or takes it out |
| Drag | Draws a box. Everything with its middle in the box is selected, also what stands behind something |
| Drag a handle | Moves, turns or scales the selection. The whole drag is one step of undo |
| `Control` while you drag a handle, `Command` on a Mac | Goes in steps, or freely while Snap is on |
| `Shift` and drag a handle | Leaves the things where they are, and moves a copy |
| `Alt` and drag | Turns the camera around what is under the pointer |
| `Alt` and drag with the right button | Comes nearer to what was under the pointer, to the right or up, and goes away again to the left or down |
| Middle button, also with `Alt` | Slides the camera. In a flat scene the right button does too. The camera stops with the hand, for turning too |
| Wheel | Comes nearer to what is under the pointer. With `Shift` it slides |
| Click with the right button | Selects what is under the pointer, unless it is selected already, and opens the menu of the tree |
| Right button | Looks around, and flies with `W`, `A`, `S`, `D`, `Q` and `E`. The wheel sets the speed, and the switch "Invert up and down in the 3D view" in the editor settings changes the direction |
| `Escape` | Takes a box or the drag of a handle back |

- Each selected thing has an orange line with a dark edge around it, also where something stands
  before it. Line and edge have a contrast of at least 3 to 1 on every colour. In a flat scene, things
  that overlap have one line together. One selected light also shows how far it reaches.
  A light, a camera, and a thing without a body have a mark of the same size at every distance. A
  click on the mark selects the thing. Each of the three kinds of marks can be turned off.
  A thing whose model or picture is still read has no mark, and gets one when the file fails.
- The keys for flying are where an American keyboard has them: `W`, `A`, `S` and `D` on a German keyboard, and `Z`, `Q`, `S`
  and `D` on a French or Belgian one. On Dvorak, Colemak and BÉPO they stay with their letters, because GPUI 0.3.0 does
  not say where a key is.
- A hidden thing cannot be selected in the view.
- A drag goes on when the pointer leaves the view. The app sends the places outside too, also below
  zero, for as long as a button is down.
- The camera belongs to the view. Moving it never changes the scene and is no step of undo. Each open
  scene keeps its own, so a change of tabs comes back to the same picture.
- "Look through this camera" is the one exception: until "Back to my view", moving the view moves that camera of the
  scene, and each move is one step to undo. A blue frame and a line over the bottom say so for the whole time. A locked
  camera can be looked through and stays where it is. In a low view the line has only the name and the button. Planned
  for 0.3.0.
- Top, Front and the other straight sides show no depth. Turning the camera brings the depth back. A click with the right
  button keeps the side, and a flight leaves it.
- `7`, `1`, `3` and `5` show the scene from the top, the front, the right and in perspective, as in Blender and Godot. They
  follow the place of the key, so a French or Belgian keyboard needs no `Shift` for them. Windows and Linux send `End` for
  the `1` of the number pad while Num Lock is off, and then it puts the selection on the ground.
- The mark below the bar shows where X, Y and Z point. A click on a letter looks along that axis, and a click on the ball
  without one from behind. The button "Perspective" has the same choices for the keyboard. A view without room for the
  mark leaves it out.
- Where the two bars do not fit beside each other, the second one becomes one button, "View". Its menu has the sides, the
  surfaces, what shows, and the speed. Where the tools alone do not fit on one line, as in the smallest window with
  large text, "World" and the two steps show only their icon. Their tip and a screen reader still say the value.
- The button with the speed says how fast the camera flies. The wheel changes it during a flight. It stays until the app
  closes, and then it is 4 m/s again. A second window that is open already keeps its own speed.
- Several things turn and scale around their middle. What is inside another selected thing moves
  with that one. "Local" takes the axes of the thing that was selected last.

**Panels**

- They stand at the left, at the right, at the bottom, and in the middle. The bottom
  goes on below the left side, because the files need the width, and the right side has the full height for the
  inspector. In the View menu you can also put the bottom below the middle only, or below everything. That belongs to
  the layout. A side of its own can close, open and keep its size.
- You drag a tab or the title of a panel to another place, or an edge to make a side larger. A right-click on the
  title or the tab, or `Shift+F10`, has the same as commands: fill the window, move, and hide or close. In the tree of a scene
  and in a field the keys open the menu of those. The commands stand in the menus too, and the palette has all of them with their [keys](menus.md#only-in-the-command-palette). Only the mouse
  can split an area into a new one.
- The parts of a split keep their shares in every window. A hidden part keeps its share too, and
  the others divide its room.
- A part is at least 100 pixels. When you drop a panel where there is less, its side gets larger as
  far as the middle allows. When that is not enough, the panel joins what is there.
- In a smaller window the last parts of a split go until there is room again. The View menu
  brings such a panel back, in front of the others of its side. Nothing stands outside the window.
- The panels at the right and the bottom have a title, and each side shows one of them, or several that you put beside
  each other. The minus hides a panel, and no other one comes in its place. The left side and the middle have tabs, and
  so has a file that you move to the right or the bottom, because no bar has an icon for it.
- A panel that you drop has the focus. Escape lets go of a panel that you carry.
- A side that is empty or closed has nothing to drop on. While you carry a panel, a place to
  drop it appears at that edge, and the panel opens the side.
- A hidden panel comes back where it was. A panel keeps its content when it moves, and when you
  choose another layout.
- A tab has the icon and the name of its panel, and that of a scene has the mountain.
- A command works on the panel with the focus, and also while its tab has the focus.
- **When there is little room,** the middle keeps 480 by 300 pixels, or 55% of the width and half
  of the height in a smaller window. The sides get smaller first. When both would become less
  than 220 pixels wide, one closes, and the one that you opened last stays, also after a restart. The bottom closes
  whole and leaves no strip, because its buttons stand in the bar at the left. These sizes grow with the text. With more
  room everything comes back. The bottom opens by itself only when there is room for it beside 60% of the height for the
  middle, and gets up to half. The tab in front stays in sight. The picture of the smallest window shows none of the sides and no bottom.

**The command palette** lists every command of the menus with its keys and its menu, and also those
that have no menu item. You can type words in any order. When nothing fits, one wrong letter in a
word of four or more letters is forgiven. What cannot run now stands last, in grey,
with the reason. The arrow keys reach it too, so that you learn that it exists, and Enter does nothing
there. The chosen line is blue. A command that is on has a mark. The first Escape clears the words, and the
next one closes. An open menu closes when the palette opens.

**The bars** have a fixed spot for each part. At the top stand home, the project, the branch, saving,
undo and redo with the checkpoints beside them, playing, finding, Export… and the cog. At the bottom stand work, saving,
errors, warnings and the MCP button.

### Icons of files and things

One place in the code says which icon and which colour each kind has (`crates/wrensmith/src/kinds.rs`), and every list
asks it: the assets, the scene and its tab, the window "Add something", the components and the inspector. The designs are
`design/kinds.jpg` and `design/code-kinds.jpg`. The second one comes with the code editor.

- The shape says what something is. The colour only helps, so two kinds beside each other never differ by colour alone.
  In a strong contrast every icon has the colour of the text beside it.
- Each colour stands for a family: amber for folders, yellow for lights, cyan for what you see, green for what you hear,
  blue for scenes and models, orange for code, violet for how something looks or moves, and grey for everything else.
- A file says its kind in the list. A screen reader also says it behind the name of a thing in a scene, such as "Kestrel
  41, Model", unless the name says it already.
- The icons are from Lucide. Four are our own: the crab, the mountains with a sun, the surface light and the folder assets.

| Kind | Icon | Family |
| --- | --- | --- |
| Rust code | Crab, ours | Code |
| `Cargo.toml` | `package` | Code |
| `Cargo.lock` | `file-lock` | Code |
| Other TOML | `sliders-horizontal` | Others |
| Scene, and a thing from another scene | Mountains with a sun, ours | Scenes |
| Model | `chess-knight` | Scenes |
| File of Blender | `file-box` | Scenes |
| Shader | `blend` | How it looks |
| Picture | `image` | What you see |
| Film | `film` | What you see |
| Sound | `volume-2` | What you hear |
| Font | `case-sensitive` | Others |
| Text, Markdown | `file-text` | Others |
| JSON, RON | `braces` | Others |
| Licence | `scale` | Others |
| File for AI tools, such as `AGENTS.md` | `bot` | Others |
| File for Git | `git-branch` | Others |
| Any other file | `file` | Others |
| The folder `assets` | Folder with two signs, ours | Folders |
| Any other folder, and a thing that only holds others | `folder` | Folders |
| Empty thing | `square-dashed` | Others |
| Thing with something else in it, such as a fog | `component` | Others |
| Thing or component from your code | `code-xml` | Code |
| Sun | `sun` | Lights |
| Lamp | `lightbulb` | Lights |
| Spotlight | `spotlight` | Lights |
| Surface light | Ours | Lights |
| Sky | `cloud-sun` | What you see |
| Camera | `video` | What you see |
| Text | `type` | Others |
| Button, panel | `panel-top` | Others |
| Cube, ball, capsule | `box`, `circle`, `pill` | Others |
| Cylinder, cone, ring | `cylinder`, `cone`, `torus` | Others |
| Floor, stairs | `square`, `chart-no-axes-column-increasing` | Others |
| Animation | `spline` | How it looks |

### The places

The bars at both sides are in the app, with Scene as the first place, its dot, the panels and "Show names"
([ADR 0057](adr/0057-places-at-the-left.md)). The rest of this part is planned from 0.3.0 on. The [roadmap](roadmap.md)
says which release brings which place.

| Place | What you do there | Its own panel at the bottom |
| --- | --- | --- |
| Scene | Put things in the world, with ground, light, paths and physics | None |
| Materials | Say how a surface looks | Pictures |
| Effects | Make fire, smoke and rain | Over its life |
| Animation | Move skeletons and frames, and make cutscenes | Timeline |
| Menus | Lay out the title screen and what stands over the game | None |
| Sound | Choose sounds and music, and mix them | Mixer |
| Code | Write Rust, with the running game beside it | None |
| Git | Commit your changes, see the history and answer pull requests | None |

**The bar at the left**

- Above are the places, and below a line the panels for the bottom. The same thin line stands between Code and Git:
  you make the game in the places above it, and Git is apart from them. Without Git in the app there is no such line.
  The chosen place and every open panel have a grey field and a bright icon, and the one where you work is blue.
  That is the place while you work in its middle or in its panel at the left, such as the 3D view and the tree for
  Scene, or a file and the list of files for Code. Work in a panel at the bottom or at the right, and that panel is
  blue and the place grey. One icon is blue at a time. Only the colour changes, never the size or the place.
- It shows icons. The name comes as a tip, for the pointer and for the keyboard. A right-click on the bar, the View menu
  and the command palette have **Show names**, which puts the names below the icons at both sides. The names are hidden at
  first, and the choice stays.
- The bars at both sides are equally wide: 48 pixels, or 72 with names. An icon is 20 pixels in a button of 40 by 36, or
  64 by 46 with its name.
- **Three things say what an icon means** without its name: the tip, the name that a screen reader says, and the list
  of all places with their names in the View menu and the palette ("Go to Materials"). Each new place comes with all
  three.
- **Nothing else changes its width.** The pointer, the focus, a dot or a longer word never moves anything.
- A dot in the colour of the text says that something in this place is not saved. Yellow stays for the agent. A screen
  reader says "Code, not saved yet".
- To a screen reader the places are one group of which one is chosen. One press of Tab reaches the group, and the
  arrow keys go through it. `F6` goes to each bar as to a panel.
- A second click on an open panel hides it, and the view gets the room. An open panel has its name and a minus at its
  top, in a row of 32 pixels, as high as the tabs. A click on the chosen place changes nothing.
- **A minus hides, and an x ends or closes.** The inspector, the agent and the panels at the bottom have a minus with the
  tip "Hide", because they come back as they were. The tab of a file, a tab of the terminal and a window have an x.
  It is there with unsaved work too, and then the app asks before it closes.

**In a place**

- It keeps its tabs, the sizes of its panels and its layout, for each project. Choosing it brings back what was open
  last.
- Its tools belong to it. Move, Turn and Scale stand above a scene and never above a material.
- Undo, Redo and Save are about what is open in the place, and the tips of the first two name it: "Undo in
  creature_skin". Save and Save all are in the File menu.
- Play saves the open scenes and plays the game from every place, and the view of the place stays.
- **Every place except Scene and Git has a row with the way here** below its tabs: Back, then `island.bsn`, `Kestrel
  41` and `creature_skin`. Back selects Kestrel 41 in the scene again. A file that you open from the assets has its
  folder there and no Back. The row is always there, so nothing moves.
- Materials and Effects have a small picture of your scene at the left, where you see a change on the thing that you
  came from. Without such a thing the picture is not there.
- When nothing is open, the place says what belongs in it, with a button that makes one and the newest ones to open.

**In Git** the changed files and the message stand at the left, and the difference in the middle. Planned for 0.4.0.

- Its icon has the number of changed files, without yellow, because a changed file is nothing to worry about. Above 99 it
  says 99+. The tip says "Git: 6 changed files".
- A row at the top has Back, what there is to push and to pull, then Changes, History and Pull requests, and Pull and
  Push. The branch is not in it, because it stands at the top of the window.
- Commit… in the menu of the branch and in the menu Git leads here. Back leads to where you were.
- The bottom is hidden at first. The agent can be opened as everywhere. The button of the inspector stays and is off, and
  its tip says "The inspector has nothing to show here".
- A project without Git says "This project does not use Git yet", what Git is good for, and has the button "Start using
  Git…". When Git is not on this computer, the button leads to Setup.

**The terminal at the bottom** is your own shell in the folder of the project. It is planned for 0.5.0.

- It is the same in every place, and its programs go on while it is hidden.
- Each terminal has a tab. The + opens another one with your usual shell at once. The arrow beside it, the second part of
  the same button, has every shell that is installed, such as zsh, bash and fish, or PowerShell, the Command Prompt, Git
  Bash and each Linux of WSL. The usual one has a mark, and two with the same name show their path. "Settings" at the
  end opens the page Programs in the editor settings, with the row "Shell for new terminals". At first it is the shell
  that the system has for you.
- The x ends a terminal. When a program still runs in it, the app asks first.
- It opens only in a project that you trust, because a shell can run what the folder holds.
- The AI tool keeps its own terminal in the Agent panel. The icon `>_` belongs to the terminal, and the console has the
  icon with lines.

**The scene has two tabs at the left**

- **Scenes** lists every scene of the project with its name. A second line has what you need to know: "The game starts
  here", "Not saved yet", "Not on the disk", "Flat scene, 2D", or else its folder. A dot marks work that is not saved.
- "New scene…" stands below the list. The [right-click menu](menus.md#right-click-menus) has the rest. You type a new
  name in the row, without `.bsn`.
- A project without a scene says "No scenes yet. A scene is a part of your game, such as a level."
- **In this scene** has the things of the open scene.

**Home, the project and the branch**

- Home shows all projects, and the open one stays open.
- The name of the project opens a [menu](menus.md#file). Typing finds a project by its name or folder, the arrow keys go
  through the list, and Enter opens one. The first and the last entries stay when the list scrolls.
- Each project has a badge with one or two letters of its name. Its colour comes from the folder, so it is the same each
  time, also on the start screen. White letters have a contrast of more than 7 to 1 on each colour. The badge is the same
  in every theme.
- A project without Git says "No Git". One whose folder is gone stays in the list with "Its folder is not there" or "Its
  disk is not connected". A long name or folder ends in dots and is whole in its tip.
- The branch comes from the files of Git, and nothing of a project runs for it. Its menu is the Branches screen.
  Below Pull, Commit and Push stands in small words what each one does.

**The cog** at the far top right opens a menu: Settings and Shortcuts, then Theme, Text size and Layout, which change at
once, and Check for updates. Project settings and AI tools come with their pages. Each entry also stands in one of the
[menus](menus.md), so nothing is only there.

**In a small window** parts go in this order: the word of the project beside its badge, the branch, and then Undo
and Redo, which the menus and keys still have. Last the bars at both sides go: when the window is
less than 480 pixels wide at 100%, or too low for the longer bar. A button at the top then has the name of the place, and
the dot of unsaved work. Its menu has the places with a mark at the one where you are, and below a line the panels of
all sides, with a mark at each open one. The button pushes Play aside, and the cog keeps its place. The board has "…"
there, which is not needed, because the panels stand with the places.

**In a low window** (planned with the second place) the last places go behind a button "…" below the others, and the panels below stay. Its menu has
them with their names, dots and the line above Git. The button has a dot when one of them has one, and a field when
one of them is chosen: blue while you work in that place, and grey while you work in a panel. All eight places and
five panels need 541 pixels at 100%, or 671 with names. The smallest window has 426 on macOS, and about 398 where the
menus stand in the window. When not even three places and "…" fit, such as in the smallest window with text at 200%,
the button at the top takes the place of the bar.

**What GPUI Kit has for it.** `DockArea` holds the panels. Its `BottomDockSpan` says
what the bottom stands below. It is not in a release yet, so we take
[one commit](engineering.md#gpui-kit-from-one-commit). The bars stand outside the dock, so a layout never
moves them.

### The agent

Planned for 0.5.0. Wrensmith shows the real program of your AI tool and draws no talk of its own.

- **Wrensmith has no text field of its own for an AI.** You write in the prompt of the tool, where you have its
  commands, its history and its permission questions.
- **The Agent panel is a terminal with the unmodified tool.** It opens with the button at the right edge, in the place
  of the inspector, and is 80 letters wide. Where both fit, they stand beside each other. A double-click on a thing
  brings the inspector back while the agent is open, and the button brings the agent back with everything in it. Each
  session has a tab, and the + starts another one or another tool. Without an AI tool the panel says how to get one,
  and everything else works.
- **One thin line above the terminal says what goes along with your prompt:** "With your prompt: Kestrel 41 in
  island.bsn", or "energy.rs, lines 29 to 31" in Code. The x leaves it out this time, and the next selection is there
  again. Without a selection it says "With your prompt: nothing selected". The line keeps its room, so the terminal
  never changes its size. A tool that cannot take the selection has no such line.
- **"Ask about this…"** stands where you meet something to ask about: in the code, in the right-click menus and beside
  a problem. `Mod+K` does the same with the selection. It puts a prepared text with the place or the problem into the
  prompt of the tool and shows the Agent panel. You read it, go on typing and press Enter. The app never presses Enter
  for you. Without an AI tool there is no such button.
- **The names of the makers** stand on the tabs, in the menu of the + and in the settings, and on no button that asks.
- **"Waits for you" comes only when the tool says so.** The button of the agent then has a yellow dot, and the list
  of background work has a line with "Show". You answer in the tool. About a tool that does not say it, the app says
  nothing.
- **What the agent changed** has a yellow dot in the tree, the inspector and the files. A bar over the bottom of the
  3D view says "Claude Code changed 12 creatures", with "Look" and "Stop". Stop ends the access of this session to the
  scene and the game at once. What it did stays, and you can undo it. The tool goes on running, and you stop that in
  its terminal.
- **The large Agent panel** has the view and the list of changes to check beside the terminal. That list shows what
  Wrensmith measured itself.
- **A model that a tool hands in** opens as "A model to look at", before it is in the game: the picture, the numbers that
  Wrensmith measured, "Open in Blender", "Throw away" and "Put it in the game". Planned for 0.16.0.

**Adding to the frame**

| What | How |
| --- | --- |
| A panel | `panels::add(PanelKind::new(name, title, side, order, build), cx)` at the start of the app. The name stands in files, so it never changes. The View menu, the bar at its side and the palette get it by themselves |
| A tab for one kind of file | `documents::add(kind, build, cx)` at the start of the app. `documents::Open` opens a file. The layout of the project keeps the open ones, and a layout with a name leaves them out |
| A part of a bar | `bars::add(Spot::Errors, build, cx)`, with the `Spot` that is meant for it. It redraws when its own view changes. Words at the bottom use `StatusWords`, which ends with dots when there is no room, and has all the words in its tooltip and its name |
| A command | `item` or `item_with_keys` of `Menus`, in `add_items` of the feature. `command` and `command_with_keys` add one that stands only in the palette |

- **You open what you want to change.** A double-click or Enter on a material, effect, game
  menu or animation opens it in [its place](#the-places). A small button beside its name in the
  inspector does the same.
- **Terrain** is a tool of the 3D view, beside move, rotate and scale. Its brushes appear at
  the left when you choose it or select the ground.
- **In this scene** is the tree at the left, with the things of the open scene. Only the files have the name
  **Scenes**, and only the place is called **Scene**.
- **The eye in the tree** hides a thing only while you work. Its tip says "Hidden here. Players still see it".
  The value "Shown" in the inspector hides it in the game, and its tip says so.
- **"You cannot see this, because Creatures is hidden."** Such a line comes over the bottom of the inspector, where it moves no value, when
  a chosen thing cannot be seen and the app knows why: it or something around it is hidden, its size is zero, a file
  is missing or broken, it has no shape or no material, or it is outside of the view or too far away. Its button
  repairs the reason, as one step to undo, or brings the camera there. For a file it opens the list of problems, and "Choose another file…" puts another
  model of the project in place of one that is missing or broken.
  While Move, Turn or Scale is chosen, the line also says when a thing cannot be moved, because it or something around it
  has no Transform, and gives it one.
  For a thing that the eye in the tree hides it says "This is hidden here. Players still see it.", and "Show it" turns
  the eye on again.
  Without a reason there is no line, and none comes while the camera moves.
- **A line about the scene lies over the bottom of the picture,** such as "island.bsn is not on the disk any more" with
  "Save it again". The picture never moves or changes its size for it. When two scenes are inside each
  other, perhaps through others, a game shows nothing of them. An undo can bring that back, and a file written by hand can
  have it. The line then names both, and the button names the scene in this one that leads there, such as "Take town.bsn
  out". It is one step for undo, and the thing that had it stays with its name and place. When both scenes are further
  inside, the line says that you can repair it there too. It goes away by itself when another program repaired it.
- **The button Play** says in its tip which scene it starts, such as "Play from title_menu, the first scene".
  The arrow beside it has a menu: from the first scene, this scene, or in its own window. Play builds by
  itself, so "Build" and "Run the game" do not stand beside it once it works. It is off only when the scene
  that it would start has no camera. The view then says "This scene has no camera" and has the button "Add a
  camera". Planned for 0.3.0.
- **Export…** stands in the top bar, and "Export the game…" in File. It makes a finished game for your own system, and at
  the end shows the folder and how to give it to a friend. Planned for 0.6.0. The other systems come in 0.12.0,
  made by your GitHub.
- **2D and 3D** use the same window ([ADR 0034](adr/0034-2d-and-3d.md)). A scene is one of
  them, and a switch in the view shows which. In 2D the view is flat, positions have two axes,
  and a tool for tiles takes the place of terrain.
- **The add window** opens with groups at the left and pictures at the right, four in a row. It keeps its size,
  however much there is to add. Typing turns it into one list of matches with a heading for each group, and an empty
  field brings the groups back. The groups are Used lately, Shapes, Lights, Cameras, Sky and From this project, which has
  the models and the other scenes. "Empty thing" stands below them. "Used lately" has at most eight things, also after
  the next start, and a file stands there only in its own project.
  The focus stays in the field. The arrow keys move among the pictures, and the left one goes from the first picture of a
  row to the groups. Enter adds what is chosen. Tab goes from the field to the groups and then to the pictures, and a
  letter searches from everywhere. Space chooses a picture too, once Tab reached it. In a small window one button has the groups: the up arrow goes to it from the first
  row, Enter opens it, and the down arrow goes back to the pictures.
  While you type, what is blue is what Enter adds. It stays the same thing when the files of the project arrive and its
  row moves. A group with a name that begins with your letters comes before one that has them only inside a word. A
  screen reader hears what is chosen, from the opening on. A name has two lines below its picture, and a longer one has
  a tip.
  Shapes and the models of the project show what they look like. A model is drawn while it is in sight, on the same dark
  field in light and dark, and its picture is kept until the file changes
  ([ADR 0061](adr/0061-small-pictures-from-a-second-engine.md)). A window that is open shows the change when it opens
  again, or after "Look again". Until then, and when there is none, its icon stands in the
  same room, so nothing moves. When something is wrong with the file of the chosen model, the line at
  the bottom says what, in a small window the line beside the groups, and a screen reader says it too. Lights, cameras, the sky and the
  groups have icons in the colours of the tree.
  A flat scene gets only the empty thing, for groups, and a line says that the rest is for a scene in 3D. A scene that would bring the open one into itself
  is refused with the reason, also through other scenes, and the same counts when you paste. Light from a picture of the sky
  takes only a picture with six sides, because the game stops with another one, and an AI tool gets the same answer. Enter puts the thing where the middle of the view meets the ground,
  on top of what stands there, also of a roof that you look down on,
  and selects it. From the menu of a right click in the view it goes where you clicked: on top of the thing there, in
  front of a wall whose top you do not see, on the ground, or at the click itself from a straight side and in 2D. The
  field then asks "What do you want to add here?", and the hint is "Enter adds it where you clicked". A click into the
  sky meets nothing, so the window asks as usual and the thing comes where you look. The search also knows the names of other programs, such as sphere and torus. An empty scene has a
  button that opens the window.
- **Panels at the bottom** are Assets, Terminal, Console and Problems in every place. A place can have one of its own,
  such as the timeline in Animation and the mixer in Sound.
- **Create** in the assets makes a new material, effect, animation or game menu, and says in a
  few words what each one is for. **Add** puts something in the scene.
- **A full page,** such as the project settings or the profiler, fills the room between the bars. No place is marked
  while it is open, and a click on a place brings back what was there.
- **The editor settings are a window of their own.** You can move it beside the editor, and both keep
  working, so a new theme or text size shows at once in the editor. There is one settings window
  for the whole app, also with several projects open. Choosing Settings again brings it to the
  front. It has a Close button, cannot be minimized, and remembers its place. The project
  settings belong to one project, so they stay a tab in its window.
- **Each open project has its own window.** A question that needs an answer first is a dialog
  inside the window that it is about.
- **One place and one name.** A thing stands in one panel or page, and its tab, title and menu
  item have the same name. The profiler is a page and Git a place, so they are not in the
  list of panels. What an agent does is in the [Agent panel](#the-agent).
- **The MCP button** at the bottom right is the MCP logo with the number of connections and a
  status dot: green when the server runs, amber while it starts, a red cross when it has
  stopped. Without connections there is no number. Its tooltip and its label for screen readers
  say the same. No vendor's name is in the bar.
- **The MCP panel** shows what is connected now. The same tool open twice is two connections. Each
  one has its name, where it was started, what it did last and a way to end it. Below them stands
  what connections may do. Which AI tools are on this computer, and which one gets new tasks, is a
  page in the settings.
- **After a change** the status bar says whether it went into the running game or needed
  a restart ([ADR 0025](adr/0025-hot-reload.md)).
- **Background work** has a button at the bottom left. It says how much is running, and opens
  the list of work and messages. Beside it stands if your work is saved. Until a game was finished for the
  first time, each build of it says there "Building, 214 of 391. You can run the game after it.", because that takes
  minutes. When the game starts by itself after the build, it is "The game starts after it." In a narrow window the
  sentence goes and the progress stays, and with large text in a small one the words "1 running" go too. The number has
  its room from the start, so nothing moves while it grows. The list is the same in
  every window, with the name of the project in each line. So you can stop a build of another
  window, and its card then says that the build is stopped. When a window closes, its build ends
  and the list says so. A check of this computer, a new project and a scene that opens or is saved
  only come into the list after 3 seconds, because they are often done at once. So does
  a thing or a colour that first needs a file in the game. "Stop" closes the tab of a scene that opens. A save has no
  "Stop", because a file is saved whole or not at all. The game that plays has its buttons at the top,
  and does not stand in the list.
- **A yellow dot** marks what the agent changed and you have not checked yet. Its
  tooltip and its label for screen readers say the same.
- **Playing** gives the 3D view a green border. The app asks whether to keep values
  that changed while playing.
- The top bar and the status bar always stay in the window.

## From the first start to a built game

The app opens with the start screen, without an account or a network. "New project" and "Create
project" are the two decisions up to a build. Another project takes two as well: which
folder, and trust. A folder with several games asks for one of them, which makes three.

The name of a new project can be any text, such as "My Game". Below the field stands which folder the app makes
from it. When the name has no letter and no digit, a field for the name of the folder comes below it.

**The start screen** has two pages, Projects and Setup. When there is no room for their names, only the icons
stand there, with a tooltip.

- The list has the project that you opened last on top, and it is chosen, so Enter opens it. The
  search field has the focus. A project that is open says so, or shows how far its build is. The search looks at
  the name and the folder, here and in the menu of the projects. Most projects are in `WrensmithProjects`, so that
  name finds nothing by itself.
- A missing project stays in the list and says whether its folder is gone or its disk is not
  connected. "…" has "Remove from the list", which touches no file of the project.
- File > Open recent, the menu of the Dock and the jump list of Windows have the same projects. The Dock and the jump
  list also have "New project…" and "Open project…", which come to the front and do the same as in the File menu. When
  a question is open at that moment, it stays in front of the page for a new project and keeps the keyboard. Both have
  the words of a new language at once. There is one dialog for a folder at a time, and one for a file, such as Git in
  the editor settings: when you ask again, the open one comes to the front, and what you choose goes to the place
  where you asked last and that you did not leave. On Linux the dialog belongs to the desktop, which decides whether
  it comes to the front. The jump list cannot mark a missing one. It still stands there, and opening it says what is
  wrong. When you remove one from the jump list, it also leaves the list of the app, because Windows refuses a list
  that brings it back at once.
- Opening a project closes the start screen. Closing the last project window brings it back, with
  the button of the system, "Close window" or "Close project" alike. Closing the start screen ends the
  app, on all three systems. Apple leaves that choice to an app.
- When a window closed during a build, the start screen says that the build stopped and that its
  finished parts are kept.
- The house at the start of the top bar of a project shows all projects. The project stays open.
- Beside it stands the project of the window, with its badge and its name. It opens a menu with a search field, "New
  project…", "Open project…", the projects that are open now and those that were opened before, and "All projects". An
  open project comes to the front with its own window. Enter leads to another project than the one of this window, and
  the menu keeps its size while you type. A folder that is gone says so in the place of its path, so no row grows. The
  menu closes when the focus leaves it, and so does the list of background work.
- The badge of a project has the first letters of its name on a colour. The colour comes from the name of the package,
  so it stays when you give the game another name.
- A question about a project stands in its own window or in the start screen, and never in the window
  of another project.

A folder inside your home folder is written with `~` on macOS and Linux. On Windows the
whole path stands there, as in VS Code. You can type `~` on each system.

**A new project** goes into `WrensmithProjects` in your home folder, on all three systems. After you made one in
another folder, the next one goes there. A project that you only open changes nothing. "Documents" is no good place,
because iCloud and OneDrive often copy it, and a build is many gigabytes. The app makes the folder with the project.

It finds a free name by itself, so Enter is enough. What is wrong with a name or folder
stands below its own field while you type. The name is selected, so typing replaces it, and Escape
leaves the page. You trust what you just made, so no question follows.

**Opening** looks at the folder first, without running anything. After 0.4 seconds a dialog says so, and
Cancel stops it.

| The folder | What the app offers |
| --- | --- |
| Is a member of a workspace | To open the whole workspace |
| Has several games | A choice of one |
| Has another version of Bevy | The guide of Bevy, or an update of the app |
| Is gone, cannot be read, or has a mistake in its `Cargo.toml` | To look again, or to choose another folder |

**Trust** shows what the project can start, as rows that open. The focus starts on Cancel, so Enter
agrees to nothing. The buttons that agree take no click in the first second, because a double click on a
row of the list would agree unread. Firefox waits as long. What can start a program stands first, long
lists come in pages, and a Bevy that is not the released one is named. When a file cannot be read, "Trust and build" is off and the question names the
file. An adapter of more than 1 MB counts as one, because nobody could look at all of it. "Open without trust" opens the window and runs nothing, also no Git. When the settings of Git
change later, the build goes on and the app uses no Git until you agree.

**When the answer does not count any more,** the window of the project says so and everything of the
project stops: the build, the game and the 3D view. That happens when another folder is in its place,
what Cargo starts has changed, or the answer was taken back. The app looks when you come back to the window,
before a scene opens or a build starts, and every two seconds while a build or a game runs. The question
agrees to nothing. "Look at the new folder" leads to the question about trust, and Escape leaves the
window with nothing running. Its page then says why.

When another folder is in the place, the question also names each scene of the old one that is not saved, with "Save a
copy elsewhere…" below it. The focus starts there, and the question scrolls so far that the button is in sight, also with large text in a small window. A text that you still typed in a field is in the copy. What you do not
save stays in the recovery data, and comes back when you open your own folder. It also does after the folder moved, on a disk that tells one folder from
another for good. Where it does not, as on many USB sticks, the question asks for a copy instead. The question after any other reason names the scenes too, when their work could not be kept, and only then one comes when you stop trusting the project yourself. While the disk is still busy with that work, nothing is asked. Whoever closes the project or the app then waits up to two seconds, and it closes as soon as the work is kept. After that the question comes. When that
data could not be written, or nobody knows whether it was, no key and no other way out closes the question. Then only a
copy or "Close without saving" does. While a copy is on its way to a disk that gives no answer, you can choose another
place. Nothing of this reads or changes the new folder, unless you choose a
place in it yourself.

A folder that moved while it was open is the same project at its new place. When you open it there, the old window closes
with its work kept, and the new one has that work. Only work that could not be kept holds the old window open, with the
same rows.

A folder that is away, for example because its disk is not connected, asks nothing. The bar at the bottom
says it, a build and a game end, and nothing starts. When the folder is back, the app builds again and
shows the scene. A game does not start again by itself.

**Running the game** is the main button once it is built. The app builds what changed, starts the game
as `cargo run` does, in a window of its own, and shows "Stop the game". What the game writes is in the
details. A saved scene, model or picture shows in it at once, and nothing in the app says so. After a crash its last words stand on the page. When Cargo itself fails, the page tells that as a
failed build, and a project with several programs hears about `default-run`. The game ends with the window of its project
and with the app. This is apart from Play, which will run the game inside the editor and takes the place of this button.

**The build** shows its step, the number of parts and the part of now. It never shows a time that is
left, because Cargo tells none. "Stop the build" is always there, and "Go on building" uses the
finished parts. Closing the window stops the build as well, without a question, because nothing gets
lost. When it ends while you work in another app, a notice of the system says so.

A page scrolls to what gets the focus with the keyboard, with the bar of GPUI Kit that does it.

**Setup** names each tool, what it is for, and a command to copy or a page to read. It looks again
when you come back to the window. When a tool is missing for a build, the project says so in its own
window, and the build starts when the tool is there. When your shell did not tell all its variables, a tool that is
not found can still be there. Then both say so, and to try it in the terminal first. The way to get the tool stays in
sight, because it can be missing too. A shell that takes
longer than 3 seconds is named in a message.

When the tools take longer than 3 seconds to answer, Setup and the card of the build name the ones that they still
wait for, and why that can be. "Stop looking" on Setup ends the wait and keeps what was found. A tool without an
answer says "Not checked" then, and the next build looks again. A build that waited in another window says that
the look was stopped. The build has its own "Stop the build". While the shell did not say yet where the tools are, both name
the shell. A tool that does not start says why, with the words of the system. One that the computer held up is never
called missing. "It is here" stands only where somebody saw the tool. `xcode-select` is on every Mac, so when that one
gives no answer, the app says that it could not find out, and the way to get the tools stays in sight.

## The terminal

The panel is built in `wrensmith_terminal`. The main window does not show it yet. `--example open` shows it with your own
shell, and `--example pictures` draws every state.

- **Nothing stands around the text.** The program has the whole panel. A bar comes only when there is
  something to do: the search at the top, and at the bottom how the program ended or why it did not
  start, with a button that starts it again.
- **Colors.** The 16 colors come from the theme. Text gets the contrast of the look: 4.5 to 1, or 7 to 1
  with strong contrast. A color that a program chose moves toward white or black until it is there.
  Blocks and lines of a drawing keep their color.
- **Lines and blocks** are drawn by us, so that a table has no gaps at any size.
- **The cursor** is hollow without the focus. It stops blinking after ten seconds without a key, and
  never blinks with reduced motion.
- **Questions.** An address and a paste that runs show their full text first. `Enter` opens an address.
  For a paste it says no. The list of all addresses on the screen leads to the same question.
- **A program that does not read** is named in the bar at the bottom, once 32 MB of typed or pasted
  text wait for it and new text is lost.
- **Selecting with the keyboard** says its keys in the bar at the bottom.
- **A screen reader** reads the lines on the screen. It hears what is new when the program pauses, or
  after five seconds when it does not.
  - An answer is said however late it comes, and the same answer twice is said twice. When a program
    adds to a line, only that is said, such as "Really? [y/n]" behind the first question.
  - What the person types is left out where the program shows it, in the line in which it was typed. The
    same word in an answer is said, such as "Hello ruben". Pasted text is left out too. VS Code and Windows
    Terminal do say pasted text. Saying each key is up to the screen reader. Orca does it. NVDA only
    does it with its setting "Speak typed characters: Always", and then it also says a password. The
    guide says so.
  - Orca finds out itself what is new, so it gets no announcement while the terminal has the focus.
  - A command that `Arrow up` brings back is said, and so is what `Tab` adds. What a shell suggests in
    grey is said once the person takes it.
  - Text that the program does not show, such as a password, is never said. The terminal forgets it when
    the program answers, and at the latest five seconds after its key. Stars in its place are not said
    either. What a program does show in its answer is said, also when it is the password.
  - Without a screen reader nothing is compared, and typed text is forgotten after the same five seconds.
  - When much text comes, only its last 1,500 signs are said.

The text of a terminal can be read by a screen reader, but not walked through with its own cursor,
because GPUI has no way to answer it for our own drawing. Lines above the screen have to be scrolled to first.
Text from right to left stands in the order of the cells, and Arabic letters do not join.

## Values in the inspector

Our tool asked Bevy 0.20.1 on 2026-12-31 which values it offers to other programs. With every feature
that adds parts for a game, it found 363 components and 49 resources, with these kinds of values in them. The field follows
from the type, so the components of a game work the same way. The design has
[every kind of value](design/README.md#every-kind-of-value) on one screen, the
[rare kinds](design/README.md#rare-kinds-of-value) on another, and
[what opens](design/README.md#fields-that-open) when you click a field on a third. Our names and groups are in
[`data/bevy/parts.toml`](https://github.com/Vernum-Projecten/wrensmith/blob/main/data/bevy/parts.toml).

| Kind of value | How the inspector shows it |
| --- | --- |
| Rotation | Bevy stores x, y, z and w. The normal view is degrees around X, Y and Z. The right-click menu of the component shows the four numbers, with a check mark. Together they make 1, and we correct them when you press Enter or leave the last of the four, as one step of undo. What you typed stays as typed while the scene is open, because several sets of degrees mean the same rotation. After opening we work them out again, because the file holds only the four numbers |
| Other angles | Bevy stores radians, for example for the camera's field of view. We show degrees |
| Position | Relative to the parent, as Bevy stores it. The place in the world is shown too |
| Numbers | A field you can type in or drag, with the unit and limits when they are known. It also takes a sum, such as `90/2`. A number past its limit becomes the limit, and a line below says so. Whole numbers stay whole, and very large ids keep every digit |
| Light | With its unit: lumen for a lamp, lux for the sun, and EV for the brightness of a camera |
| Loudness | Decibels, or 0 to 1 after a click on the unit |
| Colour | A picker with a colour field, sliders and ready colours. It has opacity, the code of the colour, a pipette for the 3D view, the colours of the project and those used last. For glow, a switch allows values brighter than white |
| Curve | A line with points that you drag, the numbers of the chosen point, and ready curves to begin with |
| Columns and rows of a grid | Rows you can add and move, each with a size: fixed, a share, or as needed |
| Yes or no per direction | A check box for each direction |
| Table of numbers that moves a picture | Moved, repeat and turned |
| Special signs of a font | Switches for the common ones, and rows with a code for the others |
| Colours that flow | A bar with points that move, and a row for each point |
| On or off | A switch |
| Choice | A menu. A choice with values of its own shows them below it. Only their names are moved in, so all fields begin at the same line |
| Optional value | "Not set" and a switch. The value comes in the same row, and the switch stays in its place |
| Lists, and pairs of name and value | Rows you can add, move and remove |
| Range | Two fields, with "From" and "To" inside them |
| Part of a picture | Place and size as numbers, and a button to draw it on the picture |
| Four sides or corners | One field when they are equal, four when they differ |
| Text | A field of more lines |
| Long data, such as the tiles of a map | How much there is, and a button that opens its own tool |
| Link to a file that is gone | The old name in red, to choose another |
| Time | Seconds |
| Sizes of game menus | A number with its unit, such as pixels or percent |
| Layers | A list of names with check marks, and a way to name them |
| File | A field that takes only the right kind, with a preview. It opens a list with a search, and can make a new one |
| Link to another thing | Its name, in a list of all things with a search. A button beside it lets the next click in the 3D view choose one |
| Component without values | Only its name. Being there is what it does |
| Worked out by Bevy | Shown, and locked |
| Not readable, such as a function | Its name, and why it cannot be changed |

These rules hold for every component:

- **Colour of a shape:** a simple shape has a row "Colour" right below "Mesh". Each shape has its own.
- **Changed values:** a value that differs from its start value has a brighter name and a button
  to set it back. Neither moves or resizes a field.
- **What it does:** point at a name to read what it does, the start value and the name in Bevy.
  Bevy has its own text for most of the fields. Our plain names come first.
  A text from the code shows only its first paragraph, which is the summary in Rust, in six lines at most. Names of code
  have the font for code, and a link shows its words and leads nowhere. The rest is one right-click on the title
  away, with "Open the documentation". It leads to the search of docs.rs, because many names of types have no page under
  the name that the code gives them.
- **Seldom needed:** the values you use most are open. The others stand behind "6 more".
- **A busy view:** when the 3D view needs more than a second to say the values, the inspector shows what the file says.
  A new component stands there by its name, and a line says that its values come. What was there before stays with
  its values. For another thing it shows all names, until the view answers.
- **Room for three numbers:** the inspector starts 340 wide at a text size of 100%. Then numbers such as -156.01 fit
  beside each other and beside their name. A number with its last digit cut reads as another number. In a narrower
  inspector five signs fit, such as -12.5, before the third number goes below the others.
- **Brought along:** a component can bring others with it. A camera brings 17 or more. Those
  with values for you stand in groups below it. Those that Bevy keeps for itself share one
  closed line at the end.
- **The sky:** "Sky" in "Add something" is one step for the whole sky. It adds the sky as a thing of its own, a sun
  when the scene has none, and what each 3D camera needs to show it. A camera that comes later gets that too. Two kinds
  of cameras keep what they have: one that draws on top of another gets no sky, because that would hide the picture
  below, and one with a light from pictures keeps that light. A scene has one sky: adding another one selects the
  first, and gives the cameras what they miss. A sky in another scene that stands in this one counts too, and the app
  says so. It also says when no camera shows the sky. The component "Sky of real air" does the same as "Sky", because
  each thing that stands in the scene would put the middle of the planet there. The 3D view shows the sky as the game
  does. "Sky" in its menu "Show" hides it there, and so does the eye of the sky in the tree.
- **Large lengths** of a planet are in kilometres, and the file keeps metres. The ground of the sky is a colour that Bevy
  keeps as three numbers from 0 to 1, so its fields are R, G and B, and a screen reader says the words.
- **Whole scene:** values that belong to the whole scene, such as the background colour, show
  when you select the scene in the tree. Bevy calls them resources. They stand in the file of the scene and go with it
  ([ADR 0060](adr/0060-settings-of-a-scene.md)). The 3D view shows the background, the light from everywhere and the sharpness of shadows,
  up to 4096 points. The others would change the editor itself, such as the speed of time, so only the game has them.
- **Not listed by Bevy:** Bevy leaves 219 of its components out of its own list. The useful ones
  are in ours, such as the sound file, the bent picture of a lens and a list to choose from.
- **Not offered:** a component that does not offer its values to other programs shows as a
  name with the line of code that would change that. In Bevy itself this holds for the sky of
  real air (`Atmosphere`) and typed text (`EditableText`). `Exposure` and a few others are
  readable as a whole, without their parts. We write fields for the ones people need.
- **Needs more of Bevy:** some parts are in Bevy and not in a new game, such as the ready cameras, light with rays
  (Solari) and the endless grid. The window "Add component" shows them like the others. The 3D view is built without
  some of them, and then the window says that the part shows in the game alone. A part that needs a shape first cannot
  be added there yet: the shape for light with rays, and the one with very many triangles. DLSS of NVIDIA cannot either,
  because a game with it builds only with their SDK (#439). A group without a box comes with the menus of a game. Before
  a part is added, a question shows the line that `Cargo.toml` gets, with the feature such as `bevy_solari`. When the
  `wrensmith_loader` of the game is from an older Wrensmith, the question leads to the newer one first and writes
  nothing itself. When its line is a fork, a branch or another choice of the person, the app shows what to do.
  Undo takes back the component only, and the question says that the lines stay. One too many breaks nothing, and a
  scene on the disk or the code of the game can need it. When the game needs lines in its code too,
  the same question shows them with a button that copies them, exactly as they have to stand in `main`. Those are
  for the person, because nobody else knows where they belong.
  Single values can need more of Bevy as well, such as the soft shadow of a lamp, and ask in the same way.
- **On a camera only:** a part such as Bloom does nothing on a lamp. When the selected thing is no camera, the
  question asks which camera of the scene gets it, and leaves out those that have it. In a scene without one, a
  button adds a camera there.
- **Not now:** what the thing has already stays in the list with a mark. So does what neither the 3D view nor our list can write yet,
  and what needs a value first that the app cannot give. Below the list stands why, and a screen reader says it
  with the name. The window opens at once, also while the 3D view is busy: what the view can read stands in
  `data/bevy/not-in-view.txt`, and a test of the engine keeps that list right.
  Right behind a click in the 3D view, the window waits until the view says what was clicked on, as Delete does.
- **Not yet, for a whole group:** the menus of a game, sound and the states of a game come later. Their groups
  stand below the others, and one sentence above the list says what they wait for.
- **Several things selected** (planned for 0.3.0): the inspector shows the parts that all of them have, and says at the top how many parts
  are only in some. A value that differs says "Mixed", also to a screen reader. Typing sets it in all of them, and a drag
  moves each from where it stands. Each is one step to undo. Leaving a field that says "Mixed" without typing changes
  nothing. When one of them cannot take a value, none changes, and a line over the bottom of the inspector names it.
- **Line up** (planned for 0.3.0) stands there too. "Left", "Centre" and "Right" go along the axis that is nearest to
  left and right in the view. "Top", "Middle" and "Bottom" go along Y, also while the view turns. Only the straight views from
  the top and the bottom are different: there they go along the axis that is up in the picture. The outermost edge of all of
  them counts, and the middle between the two edges. "Even gaps" goes along the axis on which the things are furthest apart. A thing without
  a shape counts as a point. What is inside another selected thing moves with that one.
- **More than one thing:** when several things are selected, all of them get the component in one step of undo, and
  the title says how many they are. Those that have it already stay as they are. When only some can take it, such as
  the cameras among them, the app says so before it comes.
- **Used lately:** the last eight components that the person added, in any project, are the first group.
- **What it does:** each component says it in our own words, from `says` in `data/bevy/parts.toml`.
- **Needs another computer:** a part such as light with rays says before you add it that not every computer can
  show it, and what it needs. You can add it all the same, for players with another computer. For some
  parts Bevy ends the whole game on a computer without it, and the text says so.
- **Feathers is left out:** Bevy has buttons, colour pickers and lists of its own for editors
  (`bevy_feathers`), and says that they are not meant for the menus of a game. We offer the parts of
  `bevy_ui_widgets` for those. A game that uses Feathers all the same shows its parts by their names in Bevy.

## A task from start to end

1. You select something, or nothing, and write in the prompt of your AI tool what should change. You press Enter.
2. Before the first change, the app records a checkpoint.
3. You watch, play or do something else. The tool shows in its own terminal what it does, and the changes get yellow dots.
4. The changes are ready to check, with their proof: pictures, checks and files.
5. You play it. Then you accept, ask for a change in the prompt, or go back.

Proof says who measured it. "The app ran 24 tests" and "the agent says it works"
look different.

## Screens

| Screen | Main task | Main action |
| --- | --- | --- |
| Start | Get into a project | Open or create |
| New project | Choose a name, place and template | Create |
| Trust | Decide about someone else's project | Trust and build, or open without trust |
| Setup | See what is missing on this computer | Install guide per item |
| First build | Wait for the build of the game, or do something else | Stop, or go on |
| Main window | Build and play the game | Play |
| Code | Change code beside the running game | Save |
| Check the changes | Check what the agent did | Accept or go back |
| Checkpoints | See and return to an earlier state | Go back |
| MCP server | See what is connected and what it did | End a connection |
| AI tools, in the settings | Choose the AI tool for new tasks | Choose one |
| Background work | See background work and messages | Show or stop |
| A model to look at | Check a model that a tool made | Put it in the game, or throw it away |
| Project settings | Set up the game: controls, languages, saved games, add-ons | Applies at once |
| Undo history | Go to an earlier step | Click a step |
| Profiler | Find what makes the game slow | Record |
| Git | Commit changes, see the history, answer pull requests | Commit |
| Branches | Switch, make or merge a branch, from the top left | Switch |
| Get a project from Git | Copy a project to this computer | Get |
| Resources, states and systems | See what the running game holds | Open the code |
| Checks | Run tests and the rules of the game | Run all |
| Versions | Compare several results of one idea | Use this one |
| New Bevy version | Move the project step by step | Use this, or stop |
| Recovery | Get work back after a crash | Bring my changes back |
| Missing files | Repair broken references | Fix |
| Export the game | Make a finished game for others | Export |
| Editor settings | Change what counts for you in every project, such as light or dark | Applies at once |
| Update | Read what a new version changes, and install it, wait or skip it | The button in the bar opens it. The app never opens it by itself |

## Rules

- **A button that is off says why,** in its tip and to a screen reader, such as "You can run the
  game after you trust this project". A tip wraps, so a long reason stays in the window. When the
  button changes under the pointer, its open tip does too. The keyboard
  cannot reach a button that is off, so a page or a dialog says the reason too, in words of its own or
  beside the button. Clippy refuses a button that is turned off without a reason, and a field or a list
  that is turned off at all.
- **Blue is a chosen row and the part where you work, and grey is what is open besides.** Chosen rows are blue in lists,
  trees, menus, the command palette, the add window and the menu of the projects. No row has a line in front of it. In
  the bars at the sides the icon of the part with the keyboard is blue, and the other open ones are grey. The pages at
  the side of the start screen and of the settings stay grey, because there is only one list. In a contrast theme of
  Windows the blue icon has the highlight colour of the theme, and an open one a border in its text colour.
- **A menu item that is off is grey,** as in every other app. When nobody can guess the reason, the
  menus leave the item out, such as an empty side. The list with every command always shows the
  command, with the reason below it.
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
- **Colours come from the theme, and sizes follow the text size.** A fixed colour or size in
  a view is a defect, and the compiler check refuses it.
- **Sizes at 100%:** the text is 13 px, and small text beside it is 12 px. No text is smaller, except the
  keys beside an item in a menu that GPUI Kit draws, which are 11.1 px.
- **Icons at 100%:** a button with only an icon has an icon of 20 px, in a button of 28 px. An icon beside a
  word has 16 px. So has a button inside a row, such as the eye in the tree, the arrow back in the inspector
  and the x of a tab, because a row of 24 to 29 px has no room for more. Such a button is 24 px, and the one in
  a tab about 19. A button in the bar at the bottom is about 22 px, as high as one with words, and its icon
  has 20 px when it stands alone. Only the small arrows are smaller:
  those that open something, and the one of a link that leaves the app. All icons follow the text size, with
  `only_icon`, `only_icon_in_row` and `beside_words` in `pieces/icons.rs`.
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
| Task | One goal that you gave an agent in its prompt, with its result |
| Proof | What shows that a task worked |
| Scene | A saved arrangement of entities |
| Template | A thing whose copies follow its changes |
| Add-on | A Rust crate that adds something to a game |
| Play | Run the game from the editor |
| Checkpoint | A saved state of the whole project |
| AI session | One vendor CLI running in the Agent panel |
| Export | Make a finished game for others |

## Before a screen is finished

- Try it at the smallest window size and at 200% text size.
- Use it without a mouse, and with Narrator on Windows, VoiceOver on macOS and Orca on
  Linux.
- Look at it in light and dark, on Windows, macOS and Linux.
- Fill it with nothing, with one item and with ten thousand.
- Ask whether the main action is obvious within a few seconds.
