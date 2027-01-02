<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Menus

Everything that the menus will hold, with the [requirement](requirements.md) behind it. This
page is the plan. An item appears in the app when its feature works, and never earlier.

- macOS shows the menus at the top of the screen and draws them itself. We give it the names,
  the keys and the lines between groups, and draw nothing of our own. Windows and Linux show our
  own menus inside the window, which can also hold an icon and a count (DSK-1, DSK-2). An icon
  or a count never says something that the name leaves out.
- Each item is one action. The command palette, shortcuts, buttons and right-click menus use
  the same one (DSK-6).
- Phase 1 is the first working editor, which is release 0.1.0 to 0.5.0. The [roadmap](roadmap.md) has all phases. "Later"
  means a "Should" without a phase.
- `Mod` is Command on macOS and Control on Windows and Linux.

A feature that adds an action adds it here in the same pull request.

## Wrensmith (macOS only)

On Windows and Linux, About and Check for updates stand in Help, Settings in Edit, and Quit in File.
About is alone in its group, as [Apple asks](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar).

| Item | Shortcut | For | Phase |
| --- | --- | --- | --- |
| About Wrensmith | | Version, system and licences, to copy | 1, in the app |
| Check for updates… | | Q-3, Q-7 | 1 |
| Settings… | `Mod+,` | DSK-8 | 1 |
| Services, Hide, Hide others, Show all | System | DSK-1 | 1 |
| Quit Wrensmith | `Mod+Q` | SAV-2 | 1 |

## File

| Item | Shortcut | For | Phase |
| --- | --- | --- | --- |
| New project… | `Mod+Shift+N` | PRJ-1 | 1, in the app |
| Open project… | `Mod+O` | PRJ-2 | 1, in the app |
| Get a project from Git… | | GIT-4, GIT-10 | 1, lists in 2 |
| Open recent, with the last 10. A missing one says so | | DSK-5 | 1, in the app |
| Projects, the start screen | | FST-1 | 1, in the app |
| Show the folder | | PRJ-2 | 1, in the app |
| Stop trusting this project | | PRJ-4 | 1, in the app |
| New scene… | `Mod+N` | SCN-42 | 1, in the app |
| Open scene… | | SCN-42 | 1 |
| Save, Save as…, Save all | `Mod+S` | SCN-2, SCN-42 | 1 |
| Import files… | | AST-2 | 1 |
| Save a checkpoint | | CHK-1 | 1 |
| Checkpoints… | | CHK-2, CHK-3 | 1 |
| Project settings… | | PRJ-6 | 2 |
| Move to a new Bevy version… | | PRJ-8 | 2 |
| Export the game… | | SHP-1, SHP-4 | 2 for your own system, 3 for the others |
| Close tab, for a scene that has the focus. Else Close window | `Mod+W` | SAV-2 | 1, in the app |
| Close project | | SAV-2 | 1, in the app |

The name of the project at the top left opens a menu of its own.

| Part | Items |
| --- | --- |
| Top | Search projects, New project…, Open project…, Get a project from Git… (0.4.0) |
| Open now | The projects with a window. A choice brings that window to the front |
| Opened before | The others, the newest first. A choice opens one |
| End | All projects, and Project settings… from the release that has them |

## Edit

| Item | Shortcut | For | Phase |
| --- | --- | --- | --- |
| Undo, Redo | `Mod+Z`, `Mod+Shift+Z` | SAV-1 | 1 |
| Undo history | | SAV-6 | 2 |
| Cut, Copy, Paste | System | SCN-43 | 1 |
| Duplicate, Rename, Delete | `Mod+D`, `F2`, `Delete`. The menu bar of macOS has the last two without their keys, because a text needs those | SCN-7 | 1, in the app |
| Select all, Select none, Invert selection | `Mod+A` | SCN-21 | 1 |
| Select, Move, Turn, Scale: what the handles in the 3D view do | `Q`, `W`, `E`, `R` in the 3D view | SCN-7 | 1, in the app |
| Use the axes of the world, Use the axes of the thing | | SCN-7 | 1, in the app |
| Group, Ungroup | `Mod+G`, `Mod+Shift+G` in the 3D view and the tree | SCN-43 | 1, in the app |
| Snap, on or off, and the size of its steps. `Mod` during a drag does the opposite | | SCN-7 | 1, in the app |
| Line up, a menu with Left, Centre, Right, Top, Middle, Bottom, Even gaps and Same turn. Left is where the person sees it | | SCN-21 | 1, in the app |
| Put on the ground | `End` in the 3D view. The menu bar of macOS has it without its key | SCN-7 | 1, in the app |
| Put this camera where I look, Put this light where I look. Each is grey for other things, and both are for a point light, which shines the same in every direction | | SCN-60 | 1, in the app |
| Find, Find in the project | `Mod+F`, `Mod+Shift+F` | COD-2 | 1 |
| Go to definition, Rename name, Format | | COD-4, COD-6 | 1, later |

## Add

What you add stands where you look, and is selected. The + in the tree "In this scene" opens a window
with the same things in groups, with pictures and a search field. It offers what fits the scene. The list with the
search field is built, and the groups with pictures come in 0.3.0.

| Item | For | Phase |
| --- | --- | --- |
| Empty thing, Shape, Light, Camera | SCN-22 | 1 |
| Sky | SCN-54 | 1, in the app |
| Picture (2D scene) | SCN-46 | 1 |
| Tiles, Moving picture (2D scene) | SCN-47, SCN-48 | 2 |
| Asset from the project… | SCN-22, AST-6 | 1 |
| Add component… (to the selection) | SCN-8 | 1, in the app |
| Template, New template from the selection | SCN-11 | 2 |
| Collision shape | SCN-24 | 2 |
| Sky, fog and time of day | SCN-25 | 2 |
| New component in Rust… | SCN-34 | Later |
| Terrain, Particle effect, Sound, Cutscene | SCN-10, SCN-18, SCN-19, SCN-28 | Later |
| Menu or display of the game | SCN-20 | Later |

## Create

This menu opens from the button in the assets. It makes a file in the open folder and opens it
in its place, such as a material in Materials ([ADR 0057](adr/0057-places-at-the-left.md)).

| Item | For | Phase |
| --- | --- | --- |
| 3D scene, 2D scene | SCN-42, SCN-45 | 1 |
| Rust file | COD-1 | 1 |
| Folder | AST-1 | 1 |
| Material, Effect | SCN-17, SCN-18 | Later |
| Clip from pictures, Tiles | SCN-47, SCN-48 | 2 |
| Animation, Cutscene | SCN-15, SCN-28 | Later |
| Game menu | SCN-20 | Later |

## View

| Item | Shortcut | For | Phase |
| --- | --- | --- | --- |
| Find a command… | `Mod+Shift+P` | DSK-6 | 1, in the app |
| Each panel, on or off, such as Assets, Console and Mixer | | DSK-7 | 1, with the first panel. Mixer later |
| Left side, Right side, Bottom | | DSK-7 | 1, with the first panel |
| Place of the bottom: Below the left side and the middle, Below the middle only, Below everything | | DSK-7 | 1, in the app |
| Fill the window with this panel, Move this panel to the left side, the right side, the bottom or the middle, Hide this panel | `Shift+Escape` for the first | DSK-7 | 1, in the app |
| Places, with each place and its name, and a line above Git | | DSK-7 | 1 |
| Show names, for the bars at the left and the right. Off at first | | DSK-7 | 1, in the app |
| Save the layout…, Reset the layout, Delete the layout… | | DSK-7 | 1, with the first panel |
| Focus on the selection. Without one it shows the whole scene | `F` in the 3D view | SCN-13 | 1, in the app |
| Look in 3D, Look in 2D | | SCN-45 | 1 |
| Side of the view: in perspective, or from the top, bottom, front, back, right or left | `5`, `7`, `Mod+7`, `1`, `Mod+1`, `3`, `Mod+3` in the 3D view | SCN-13 | 1, in the app |
| Lit, Unlit, Wireframe | | SCN-14 | 1, in the app |
| Grid, Lights, Cameras, Empty things, Sky, What the camera sees | | SCN-14, SCN-50, SCN-54 | 1, in the app |
| Look through this camera, Back to my view | `Escape` in the 3D view for the second | SCN-60 | 1, in the app |
| Speed of the camera, from 0.5 to 32 m/s | | SCN-13 | 1, in the app |
| Collision shapes | | SCN-14, SCN-24 | 2 |
| Hide the selection, Show only the selection | | SCN-12 | 1 |
| Saved views | | SCN-44 | Later |
| Second view of the scene | | DSK-12 | Later |
| Larger, Smaller, Normal size | `Mod++`, `Mod+-`, `Mod+0` | DSK-15 | 1, in the app |
| As the system, Light, Dark | | DSK-4 | 1, in the app |
| Strong contrast, on or off | | Q-18 | 1, in the app |

The cog at the top right repeats these entries: Settings…, Shortcuts, the look and the strong contrast under Theme, the
three sizes under Text size, the layouts under Layout, and Check for updates…. Project settings… and AI tools… come when
their pages work.

## Only in the command palette

A text that you type in the palette never goes to an AI tool.

These commands have no menu item, because a menu with all of them would be too long. The palette
shows them with their keys. They come with the first panel.

| Command | Shortcut | For |
| --- | --- | --- |
| Go to the next or previous panel | `F6`, `Shift+F6` | DSK-7 |
| Go to the next or previous tab | macOS: `Option+Command+Right`, `Option+Command+Left`. Windows and Linux: `Ctrl+Page Down`, `Ctrl+Page Up` | DSK-7 |
| Make this panel wider or narrower | `Mod+Shift+F8`, `Mod+Shift+F7` | DSK-7 |
| Make this panel taller or shorter | `Mod+Shift+F6`, `Mod+Shift+F5` | DSK-7 |
| Use a layout, one command for each | | DSK-7 |
| Go to a place, one command for each. Planned for 0.3.0 | | DSK-7 |
| Back to where this was opened from. Planned for 0.7.0 | | DSK-7 |
| Move, turn or scale the selection by one step, for each axis | The arrows, `Page Up` and `Page Down` | SCN-7 |
| Make the selection one step larger or smaller on all sides | `Shift+Page Up`, `Shift+Page Down` | SCN-7 |
| Find in this scene | `Mod+F` in the 3D view and the tree | SCN-12 |
| Hide or show, lock or unlock what is selected | `H` and `L` in the 3D view and the tree | SCN-12 |
| Move the chosen things up, down, in or out in the tree of the scene | `Alt` with the arrows | SCN-4, SCN-7 |
| Go to the folder around this one, in the assets | macOS: `Command+Up`. Windows and Linux: `Alt+Up` | AST-1 |
| Go to the folder from before, or on to the one after it, in the assets | macOS: `Command+[`, `Command+]`. Windows and Linux: `Alt+Left`, `Alt+Right` | AST-1 |

### In the terminal

A program gets every key that is not here or in the first three lines above. `Shift+F6` always leaves
the terminal. The same commands are in its right-click menu.

| Command | macOS | Windows and Linux |
| --- | --- | --- |
| Copy, Paste, Select all | `Command+C`, `Command+V`, `Command+A` | `Ctrl+Shift+C`, `Ctrl+Shift+V`, `Ctrl+Shift+A` |
| Copy, Paste | `Ctrl+Insert`, `Shift+Insert` | The same |
| Find | `Command+F` | `Ctrl+Shift+F` |
| Next, previous | `Command+G`, `Command+Shift+G` | `Ctrl+Shift+G`, `Ctrl+Shift+H` |
| Open an address of the screen | `Command+Shift+U` | `Ctrl+Shift+U` |
| Select with the keyboard | `Command+Shift+M` | `Ctrl+Shift+M` |
| Forget the lines above | `Command+K` | `Ctrl+Shift+K` |
| A page up or down, the oldest and the newest line | `Shift+Page Up`, `Shift+Page Down`, `Shift+Home`, `Shift+End` | The same |

In the terminal these win over Find in the project, Group and Ask about this.

## Game

| Item | For | Phase |
| --- | --- | --- |
| Play from the first scene, whose name stands there. Play this scene, Play in its own window | SCN-3 | 1 |
| Pause, One step, Stop | SCN-3 | 1 |
| Play from here | SCN-3 | 1 |
| Speed of the game | SCN-3 | 1 |
| Keep the changed values, Throw them away | CTL-3 | 1 |
| Run the game, Stop the game, in a window of its own | FST-2 | 1, in the app until Play works |
| Build, Stop the build | SCN-5 | 1, in the app until Play works, because Play builds by itself |
| Use the newer library…, Go back to version 0.1.0 of the library | Q-13 | 1, in the app |
| Show your own code in the view…, for a game where a person said No to that | SCN-1 | 1 |
| Go to the next error | SCN-9 | 1 |
| Checks | TSK-10 | Later |
| Screen size, Controller | SCN-36 | Later |
| Resources, states and systems | SCN-33 | Later |
| Keys and buttons… | GAM-1 | 2 |
| Languages…, Saved games… | GAM-2, GAM-3 | Later |

The arrow beside the button Play opens a menu with the three ways to play. Play is off only when the scene
that it would start has no camera, and the view then offers to add one.

## Task

| Item | For | Phase |
| --- | --- | --- |
| New session, with a tool of the settings or another one | TSK-1 | 1 |
| Ask about this… (`Mod+K`). It fills the prompt of the tool, and you press Enter | CTL-1 | 1 |
| All tasks | TSK-2 | 1 |
| Show the proof | TSK-6 | 1 |
| Accept, Ask about this…, Go back | TSK-5 | 1 |
| Stop, which ends the access of the session to the scene at once | TSK-4 | 1 |
| Try several versions… | TSK-11 | 4 |
| AI tools… (a page of the settings), What AI may do… (at the MCP server) | AI-12, AI-14 | 1 |

## Git

Without Git on the computer, the menu has one item that opens the setup. A project without Git
has "Start using Git…".

| Item | For | Phase |
| --- | --- | --- |
| Commit…, Push…, Pull, Fetch | GIT-1 | 1 |
| Branches…, New branch…, Merge into this branch… | GIT-5 | 1 |
| History, History of the selection | GIT-7, GIT-8 | 2 |
| Who changed each line | GIT-8 | 2 |
| Stash the changes…, Bring back a stash… | GIT-9 | 2 |
| Pull requests, New pull request… | GIT-13 | 3 |
| Open on GitHub, or the server of the project | GIT-10 | 2 |

The branch at the top left opens a shorter menu: Pull, Commit, Push, New branch and the branches with a search field.
Commit… leads to the place Git, here and in that menu. Planned for 0.4.0.

## Tools

| Item | For | Phase |
| --- | --- | --- |
| Check this computer | PRJ-3 | 1, in the app |
| New terminal, your own shell in the folder of the project | DSK-17 | 1, with 0.5.0 |
| MCP server | AI-13 | 1 |
| Missing files… | AST-3 | 1 |
| Open in Blender | BLN-1 | 2 |
| Profiler | SCN-16 | 2 |
| Measure | SCN-35 | Later |
| Add-ons… | PRJ-7 | 2 |
| Clean the build files… | PRJ-9 | Later |
| Open in another code editor | PRJ-5 | Later |

## Window

| Item | For | Phase |
| --- | --- | --- |
| Minimise, Zoom (Maximise on Windows and Linux), Full screen | DSK-1 | 1 |
| Background work | DSK-10 | 1, in the app |
| The open windows | DSK-9 | Later |

## Help

| Item | For | Phase |
| --- | --- | --- |
| Guide | Q-17 | 1, in the app |
| Your first scene, the page from a new project to a saved scene | Q-17 | 1, in the app |
| Search the help… | FST-5 | Later |
| Tour with the example | FST-4 | Later |
| Shortcuts, which opens that page of the settings | DSK-8 | 1, in the app |
| Report a problem… (the list of known problems until DSK-16 works) | DSK-16 | 1 |
| Website | | 1 |
| Show the logs | Q-15 | 1 |
| Check for updates… (Windows and Linux) | Q-3, Q-7 | 1 |
| About Wrensmith (Windows and Linux) | Version, system and licences, to copy | 1, in the app |

## Keys of a part

These count only while the focus is in that part. Most of them stand in no menu, and a button does the
same. The name is that of the key context in the code.

| Part | Keys | What they do |
| --- | --- | --- |
| `Message` | `Escape` | Closes the message |
| `NewProject` | `Escape` | Goes back to the projects without making one |
| `AboutWindow` | `Escape` | Closes the About window |
| `SettingsWindow` | `Escape` | Empties the search, or closes the editor settings |
| `AlreadyOpen` | `Escape` | Closes the window that says that the app is open already |
| `SceneView && !Input` | `q` | Lets a click only select |
| `SceneView && !Input` | `w` | Shows the handles that move |
| `SceneView && !Input` | `e` | Shows the handles that turn |
| `SceneView && !Input` | `r` | Shows the handles that scale |
| `SceneView && !Input` | `f` | Brings the camera to the selection, or shows the whole scene |
| `SceneView && !Input` | `5` | Shows the scene in perspective, with depth |
| `SceneView && !Input` | `7` | Shows it from the top, without depth |
| `SceneView && !Input` | `mod-7` | The same from the bottom |
| `SceneView && !Input` | `1` | The same from the front |
| `SceneView && !Input` | `mod-1` | The same from the back |
| `SceneView && !Input` | `3` | The same from the right |
| `SceneView && !Input` | `mod-3` | The same from the left |
| `SceneView && !Input` | `alt-left` | Turns the camera to the left around what it looks at, by 15 degrees |
| `SceneView && !Input` | `alt-right` | The same to the right |
| `SceneView && !Input` | `alt-up` | The same up |
| `SceneView && !Input` | `alt-down` | The same down |
| `SceneView && !Input` | `shift-left` | Slides the camera to the left |
| `SceneView && !Input` | `shift-right` | The same to the right |
| `SceneView && !Input` | `shift-up` | The same up |
| `SceneView && !Input` | `shift-down` | The same down |
| `SceneView && !Input` | `+` | Zooms in |
| `SceneView && !Input` | `=` | The same |
| `SceneView && !Input` | `-` | Zooms out |
| `SceneView && !Input` | `add` | `+` of the number pad on Linux |
| `SceneView && !Input` | `subtract` | `-` of the number pad on Linux |
| `SceneView && !Input` | `right` | One step on the X axis with the tool: moves, turns or scales the selection |
| `SceneView && !Input` | `left` | The same step back on the X axis |
| `SceneView && !Input` | `pageup` | The same step on the Y axis |
| `SceneView && !Input` | `pagedown` | The same step back on the Y axis |
| `SceneView && !Input` | `down` | The same step on the Z axis, which comes towards you |
| `SceneView && !Input` | `up` | The same step back on the Z axis |
| `SceneView && !Input` | `shift-pageup` | Makes the selection a tenth larger on all sides, with any tool |
| `SceneView && !Input` | `shift-pagedown` | Makes it smaller again in the same way |
| `SceneView && !Input` | `end` | Puts each selected thing on what is below it |
| `SceneTree && !Input` | `mod-d` | Makes a copy behind each selected thing |
| `SceneTree && !Input` | `mod-g` | Puts what is selected into a new group |
| `SceneTree && !Input` | `mod-shift-g` | Takes the things out of the selected group, which goes |
| `SceneTree && !Input` | `mod-f` | Goes to the field that finds a thing in the tree |
| `SceneTree && !Input` | `f2` | Renames the thing that was selected last, in the tree |
| `SceneTree && !Input` | `h` | Hides what is selected while you work, or shows it again |
| `SceneTree && !Input` | `l` | Lets a click in the 3D view go past what is selected, or not any more |
| `SceneTree && !Input` | `delete` | Deletes the selected things, with what is in them |
| `SceneTree && !Input` | `backspace` | The same |
| `SceneView && !Input` | `mod-d` | Makes a copy behind each selected thing |
| `SceneView && !Input` | `mod-g` | Puts what is selected into a new group |
| `SceneView && !Input` | `mod-shift-g` | Takes the things out of the selected group, which goes |
| `SceneView && !Input` | `mod-f` | Goes to the field that finds a thing in the tree |
| `SceneView && !Input` | `f2` | Renames the thing that was selected last, in the tree |
| `SceneView && !Input` | `h` | Hides what is selected while you work, or shows it again |
| `SceneView && !Input` | `l` | Lets a click in the 3D view go past what is selected, or not any more |
| `SceneView && !Input` | `delete` | Deletes the selected things, with what is in them |
| `SceneView && !Input` | `backspace` | The same |
| `SceneView && !Input` | `Escape` | Goes back to your own view, when you look through a camera. During a drag it takes the drag back |
| `SceneList > Input` | `mod-d` | Makes a copy of the chosen scene beside it |
| `SceneList > Input` | `f2` | Lets you type another name for the chosen scene, in its row |
| `SceneTree && !Input` | `alt-up` | Moves the chosen things before the one above |
| `SceneTree && !Input` | `alt-down` | Moves them behind the one below |
| `SceneTree && !Input` | `alt-right` | Moves them into the one above |
| `SceneTree && !Input` | `alt-left` | Moves them out of the thing that they are in |
| `Assets && !Input` | `mod-up` | On macOS: goes to the folder around this one |
| `Assets && !Input` | `mod-[` | On macOS: goes to the folder from before |
| `Assets && !Input` | `mod-]` | On macOS: goes on to the folder after it |
| `Assets && !Input` | `alt-up` | On Windows and Linux: goes to the folder around this one |
| `Assets && !Input` | `alt-left` | On Windows and Linux: goes to the folder from before |
| `Assets && !Input` | `alt-right` | On Windows and Linux: goes on to the folder after it |

The arrow and page keys scroll long text beside the buttons of a message.

## Right-click menus

A right-click menu holds what fits the thing under the pointer, and never an action that
exists nowhere else (SCN-23).

macOS and Windows show their own menu, and on Linux GPUI Kit draws it. One list fills this menu and
that of the button beside the thing, so the keyboard reaches the same choices. In the tree of a scene GPUI Kit draws the menu on every system, because its `Tree`
opens it at the chosen row with `Shift+F10` too. In the 3D view `Shift+F10` opens it in the middle of the picture.
In the bars at the sides `Shift+F10` opens the menu of the system at the top of the bar.

| On | Items |
| --- | --- |
| A project in the start screen | Open, Show the folder, Remove from the list. In the app |
| A scene in the list | Open, Rename, Duplicate, Delete, Show the file |
| The bar with the places | Show names |
| The title or the tab of a panel | Fill the window with this panel, Move this panel to the left side, the right side, the bottom or the middle, Hide this panel. Where it stands already is not in the list. Also with `Shift+F10` |
| A tab of the terminal | New terminal, Rename, End |
| A thing in the scene, in the 3D view and in the tree | Cut, Copy, Paste, Duplicate, Group, Ungroup, Focus on the selection, Line up, Put on the ground, Put this camera (or light) where I look, Look through this camera, Hide or show, Lock or unlock, Rename, Delete. In the 3D view also Add something…, which puts it where you clicked. In the app. Line up, Add a component, Ask about this and Open its code are planned |
| A place without a thing in the 3D view | Paste, Add something…, which puts it where you clicked. In the app. Play from here and Reset the view are planned |
| The title of a component in the inspector | Remove. When it has to stay, a grey line says why. For a component of Bevy also Open the documentation, which opens its page on docs.rs for the Bevy of the game |
| A value in the inspector | Copy, Paste, Set back to the default, Ask about this |
| An asset | Open for a folder and a scene, New scene here, Search in this folder, Show the file. In the app. Place in the scene, Rename and Delete are planned |
| A task | Show the proof, Accept, Go back, Stop |
| The tab of a file | Fill the window with this panel, Move this panel to another side, Close tab, Close the others, Move to a second screen |
