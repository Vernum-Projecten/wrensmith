<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Screen designs

These pictures show how Wrensmith should look and what each screen holds. They are
drawings of the plan. [What the pictures do not show](notes.md) is for the people who build them. The island project in them is an example. Numbers, names and file contents are
examples. The MCP logo
in them belongs to the Model Context Protocol project. The logos of GitHub and GitLab belong to those companies. The [interface guide](../interface.md) has the rules, and the
[requirements](../requirements.md) say what is needed and when.

The same screens are [in Figma](https://www.figma.com/design/PZ2LwzXq6xsdtMZSCGXV0y/Wrensmith--the-editor), where you can zoom in
and copy parts. That is a copy, and the pictures here are the ones we build from.

The boards that these pictures are made from are in [scripts/design](../../scripts/design),
with the command that draws one.

An AI made the drawings and the game scene in them, see the
[AI policy](../../AI_POLICY.md).

## Start a project

### Home

Projects, what waits for you, and first steps. When this computer misses something that a build needs, a card at the top says what. Requirements: PRJ-2, FST-1, DSK-5.

![Home screen: projects, what waits for you, and first steps](home.jpg)

A project says when you opened it: "Opened 10 minutes ago", "Opened today at 14:05", "Opened yesterday" or "Opened 12 December". Its tip and a screen reader say the whole day and time.

### New project

A 3D or 2D template, a name and a folder. The name can have spaces, and the name of the folder that comes out of it stands below the field. Requirements: PRJ-1, FST-2.

![New project screen: a 3D or 2D template, the name My Game with the folder my-game below it, and the place](new-project.jpg)

A name such as "?!" makes no folder. Then a field for the name of the folder comes, with the reason below it.

![New project screen with the name ?!: an empty field for the name of the folder, the reason below it, and the button Create project is off](new-project-folder.jpg)

### Setup

What is installed and what is missing. Requirements: PRJ-3, AI-3.

![Setup screen: what is installed and what is missing](setup.jpg)

### Setup that waits for a slow tool

When a tool gives no answer for 3 seconds, a line at the bottom says which ones are still waited for, and "Stop looking" takes the place of "Check again". While the shell did not say yet where the tools are, the line names the shell. Requirements: PRJ-3.

![Setup screen that waits: the tools from Apple have no answer yet, with a line that says so and a button to stop looking](setup-waits.jpg)

### Setup after the looking was stopped

What was found stays, and a tool without an answer says "Not checked". A build that waited in another window says that the look was stopped. Requirements: PRJ-3.

![Setup screen after a stop: what was found, and tools from Apple that were not checked](setup-stopped.jpg)

### When a tool is not clear

"It is here" stands only where somebody saw the tool. When another program knows it, such as `xcode-select` of Apple, and that one gave no answer, the app says that it could not find out, and the way to get the tool stays. Requirements: PRJ-3, FST-3.

![Words of Setup when the app could not find out about a tool, when the shell takes long, and the card of a build after the look was stopped](setup-unclear.jpg)

### Trust

Decide before running someone else's code: cancel, open without trust, or trust and build. When another folder waits for the same question, its name stands below. Requirements: PRJ-4.

![Trust screen: what the project can start, with buttons to cancel, to open without trust and to trust and build](trust.jpg)

### First build

Progress of the first Bevy build, and nothing selected. Requirements: FST-3.

![First build screen: progress of the first Bevy build, and nothing selected](first-build.jpg)

### A build that waits for a slow tool

The card has the same line as Setup, above "Stop the build". Requirements: FST-3, PRJ-3.

![Build screen that waits: the card says which tool has no answer yet, with a button to stop the build](build-waits.jpg)

### Not clear whether the game is built

Cargo ended and did not say how it went, so the page says what that can be. When you chose a Cargo yourself, the page names it and has a button for the settings. Requirements: FST-3.

![Not clear screen: Cargo did not say how the build went, with buttons to build again and to show the folder](build-not-clear.jpg)

### Install on macOS

You open the download and drag the app to Applications. The app at the left and the folder at the right are real, and the rest is a picture behind them. Requirements: Q-2.

![Install window on macOS: the app, an arrow and the Applications folder](install-macos.jpg)

### Install on Windows

One page, for the person who is signed in, so Windows does not ask for an administrator. "Install" is off until the person agrees to the terms for the parts of Microsoft. An update from the app does not show this page, except when these terms changed. Requirements: Q-2.

![Install window on Windows: the logo, two choices, the terms for the parts of Microsoft with a box to agree, and the button Install](install-windows.jpg)

### Install on Linux

The window belongs to the desktop, and this is how a software store can show us. Of a `.deb` that a person downloaded, Ubuntu 24.04 and 26.04 show only what the package itself says, without our logo and pictures. Requirements: Q-3.

![The software window of a Linux desktop with the page of Wrensmith](install-linux.jpg)

## Build the game

### Scene

The bar at the left has the places, with a line above Git, and below them the panels for the bottom. Its names come as tips, and "Show names" in the right-click menu puts them below the icons. At the top left stand Home, the project and the branch, and Checkpoints beside undo. The inspector and the agent open from the bar at the right. The tree "In this scene" has the list "Scenes" behind it. One bar above the view has the tools, the axes and the steps. The eye on a row of the tree hides a thing only while you work, and players still see it. Requirements: SCN-1, SCN-7, SCN-8, SCN-12 to SCN-14, AST-1, AST-5, DSK-7.

![Scene screen: the bar with the places, the tree with an eye on the chosen row, 3D view, inspector and assets](scene.jpg)

With a click on the open panel in the bar it goes away, and the view gets the room.

![The same window with the bottom hidden: the 3D view is larger](view-large.jpg)

The bottom goes on below the left side, because the files need the width, and the inspector has the full height. "Place of the bottom" in the menu View has two other ways. The choice belongs to the layout. Requirements: DSK-7.

![The place of the bottom, in the dark and the light: the open menu View with its three entries, the window with the bottom below the left side and the middle, below the middle only and below everything, and the smallest window with the tree, the 3D view and the problems](bottom-place.jpg)

### The places with their names

The names are hidden at first. This is the light look on Linux, with the names shown. Requirements: DSK-7.

![The bars with the names below the icons: Scene, Materials, Effects, Animation, Menus, Sound, Code, and Git below a line](bar-names.jpg)

One icon in the bars is blue: the part where you work. What is open besides is grey.

![The same window four times: work in the tree and in the 3D view with Scene in blue, work in the assets with Assets in blue, and work in the inspector with Inspector in blue](blue-icon.jpg)

### The list of scenes

Every scene of the game, where the game starts, and what is not saved. Requirements: SCN-42.

![The list of scenes: each with its name, its folder or what you need to know](scenes.jpg)

![Every state of the list: no scene yet, a look that took too long with the button Look again, a scene whose file is gone, a name that is typed, and a long name](scenes-states.jpg)

A new scene, another name and deleting ask only what they have to. A scene that nothing uses gets its new name at once, and goes to the trash at once. What is wrong with a name lies over the rows below, so no row moves.

![A new scene, a name that is taken, a new name for a scene that others use, and the questions and messages for deleting one, with the Trash of a Mac and the Recycle Bin of Windows](scene-files.jpg)

When your unsaved work is in a copy elsewhere, the question says so, and only Cancel and Delete are left. When the file is gone and the system did not say that the trash has it, the message tells you to look there. "Deleted for good" comes only when Windows itself said so.

![Deleting a scene when the work is in a copy, also in the smallest window with text at 200%, and the messages for a file that is not in its place any more and for one that Windows deleted for good](scene-delete.jpg)

### The menu of the project

Change to another game, or open and make one. The badge has the same letters and colour as on the start screen. Requirements: PRJ-2, DSK-5.

![The menu of the project: a search field, the open projects, the ones opened before, and All projects](project-menu.jpg)

### The cog

Settings, the look, the text size and the layout in one menu. Each entry also stands in one of the menus. Requirements: DSK-7, DSK-8.

![The menu of the cog: settings, project settings, shortcuts, AI tools, theme, text size, layout and the check for updates](cog.jpg)

### The terminal

Your own shell in the folder of the project, the same in every place. The + opens your usual shell at once, and the arrow beside it has the others. The x ends a terminal, and the minus only hides the panel. Requirements: DSK-17.

![The terminal at the bottom, with two tabs and the menu of shells open: zsh is the usual one, and two shells with the name bash show their path](terminal.jpg)

![The button for a new terminal, and its menu on macOS and on Windows, in the dark and the light](shells.jpg)

### How large a step is

The magnet says whether moving, turning and scaling go in steps. Its list switches Snap on and off and has the sizes, and choosing a size switches it on. Requirements: SCN-7.

![How large a step is screen: the magnet is on, and its list has the steps for moving and for scaling](steps.jpg)

![Every state in the dark and the light: Snap off, Snap on, Snap on with strong contrast, and the lists for moving and for turning](steps-states.jpg)

### Search in the tree

The tree shows what has these letters in its name, and what it stands in. The number beside the scene counts all its things. Requirements: SCN-12.

![Search in the tree screen: three letters leave Kestrel 41 inside Creatures, and Forest sounds](tree-search.jpg)

### Look from a side, and the speed of the camera

The button "Perspective" has the six straight sides with their keys, and then says the name of the side. The mark with X, Y and Z shows where the axes point. A click on a letter looks from there, and on the ball without a letter from behind. A flat scene has neither the buttons nor the mark. In a narrow view the second bar becomes the button "View" below the tools, so that the tools stay on one line. A view that is lower than 210 pixels has no mark. "Wireframe" is "Wire" on its button. Requirements: SCN-13.

![The two open menus, the view from the top, a flat scene, the mark over a dark and a light scene, and the button View in a narrow view, in the dark and the light](view-states.jpg)

### Groups, the eye and the lock in the tree

Group puts what you chose into one new group, and nothing moves in the picture. A group has the sign of a folder, because it does nothing but hold others. The eye and the lock of a row count only while you work, and players have nothing of them. They stand on a chosen row and on the one below the pointer, and always when they are on. Requirements: SCN-12, SCN-43.

![The tree in the dark and the light: three things before and after Group, a closed group with a name, and rows with the eye and the lock off and on](group-states.jpg)

### The inspector, every state

A changed value has a name in the normal colour, and a button beside it that brings the start back. The room for that button is always there, so nothing moves or changes its size when a value changes, also while you type. The arrow that folds a part is at the right. Requirements: SCN-8, SCN-37, SCN-40.

![The inspector in the dark and the light: the same lamp as at the start and changed, with everything in the same place, no number, several things, what you can only see, a scene that the 3D view does not have, and the text that says what a component does](inspector-states.jpg)

A value that can be left out says "Not set" and has a switch. The switch stays in its place, and the field comes in the same row. Values inside a choice stand below it with their names moved in, and every field begins at the same line. Only what stands below makes room for them. Requirements: SCN-37 to SCN-41.

![Choices with values, ranges and values that are not set, in the dark and the light: the same part with and without its values, two choices of fog, values without a name in the code, and a range that Bevy does not take](value-states.jpg)

A right-click on the title of a component has "Remove". When it has to stay, "Remove" is grey and a line below it says why. A component of Bevy also has "Open the documentation", and one of the game has no page. Requirements: SCN-8.

![Take a component off a thing, in the dark and the light: the menu on a title, a component that another one needs, one from another scene, a locked thing, several things, the palette, and the smallest window with text at 200%](component-remove.jpg)

A list has a row for each entry, and a button below it adds one. A row with one or two values has its fields in the row. One with more shows them in short and opens below itself. Rows move by dragging, or with `Alt` and the arrows. Requirements: SCN-37.

![Lists of values in the dark and the light: shadows with an open and with closed rows, an empty list, colours that flow, a row that moves with the keyboard, and layers with numbers](list-states.jpg)

### Every kind of value

The fields of the inspector for each kind of value in Bevy, with units, optional values, lists, links and locked values. Requirements: SCN-37 to SCN-41.

![Every kind of value screen: the fields of the inspector for each kind of value in Bevy, with units, optional values, lists, links and locked values](values.jpg)

### A camera

A camera is selected, with its own values and a small picture of what it sees. Requirements: SCN-12, SCN-37, SCN-50.

![A camera screen: a camera is selected, with its own values and a small picture of what it sees](camera.jpg)

"Look through this camera" fills the view with what that camera sees, in a blue frame. Moving the view then moves the camera, and each move is one step to undo. "Back to my view" ends it and brings back the view from before. The small picture is away for that time. Requirements: SCN-60.

![Looking through a camera screen: the view shows what Game camera sees, in a blue frame, with a line that says so and the button Back to my view](camera-through.jpg)

![What a camera sees, every state in the dark and the light: the small picture, a camera that is off, one that draws on top of another, the entry in the menu Show, looking through a camera and through a locked one, and the smallest window with text at 200%, also with its short warnings](camera-states.jpg)

![What the line below the small picture says, in the dark and the light: a camera that draws on top of another one or below it, with and without a name, one that draws in a part of the window, and one that draws into an image or another window](camera-notes.jpg)

"Put this camera where I look" moves the chosen camera or light to the place of the view, as one step to undo. Edit and the palette have one entry for a camera and one for a light, and the one that does not fit is grey. A right-click shows only the one that fits. A point light has neither, because it shines the same in every direction. A flag in the tree marks the camera that the game starts with. It has its own place beside the lock and the eye, so nothing in the row moves. When two cameras would draw over each other, or none is on, there is no flag and a line over the view says why. Requirements: SCN-50, SCN-60.

![Putting a camera or a light where you look, from the right-click menu, Edit and the palette, and the flag in the tree: for one camera, for two with the same Order and when none is on](camera-place.jpg)

### Settings of the scene

Background, light from everywhere, sound, time and values of the game that belong to the whole scene. Requirements: SCN-51.

![Settings of the scene screen: background, light from everywhere, sound, time and values of the game that belong to the whole scene](scene-settings.jpg)

### Add a component

All 188 parts you can add to a thing, in groups, with the name in Bevy beside ours. Requirements: SCN-8, SCN-53.

![Add a component screen: all 188 parts you can add to a thing, in groups, with the name in Bevy beside ours](add-a-component.jpg)

### A component that needs more

The question before a part that needs a feature of Bevy, a line in the code and another graphics card. It is
screen 3.15. Requirements: SCN-8, SCN-53.

![A component that needs more screen: the question before a part that needs a feature of Bevy, a line in the code and another graphics card](add-a-component-needs-more.jpg)

### Find a component

One list while you type, also with your project and the values that the thing has. Requirements: SCN-53.

![Find a component screen: one list while you type, also with your project and the values that the thing has](find-a-component.jpg)

### Where a component belongs, every state

The window says what a component belongs on, and the question adds what is missing in the same step. The inspector marks
a component that does nothing where it stands. Requirements: SCN-8, SCN-53.

![Where a component belongs, every state screen: the line in the window, the question that adds what is missing, and the mark in the inspector](component-belongs-states.jpg)

### The sun and its shadows

The sun with the sharpness of its shadows and its size in the sky. The air of the sky belongs to the thing "Sky". Requirements: SCN-54.

![The sun and its shadows screen: the sun is selected, with its colour, strength, shadows and size](sun-and-sky.jpg)

### Fields that open

What a field shows when you click it: a colour, a file, another thing, layers, a number, a ready curve or a choice. Requirements: SCN-37.

![Fields that open screen: a colour, a file, another thing, layers, a number, a ready curve and a choice](fields-that-open.jpg)

![Pointing at another thing for a value, in the dark and the light: the line over the 3D view while the next click answers the field, the pressed button beside it, the same when another scene is in the view, the list with Nothing first, a search, and the smallest window with text at 200%](point-at.jpg)

### Choose a colour

The picker beside the base colour of a material. Requirements: SCN-17, SCN-37.

![Choose a colour screen: the picker beside the base colour of a material](choose-a-colour.jpg)

### The colour of a shape

A simple shape has its own colour, right below "Mesh". A click opens the colour field. Requirements: SCN-17, SCN-37.

![The colour of a shape screen: an orange cube is selected, with the row Colour in the inspector and the colour field open](shape-colour.jpg)

### Why you cannot see something

When a chosen thing cannot be seen and the app knows why, one line at the bottom of the inspector says it, with a button that repairs it. No value moves for it. Without a reason there is no line. The crossed eye in the tree says "Hidden here. Players still see it". Requirements: SCN-12, SCN-37.

![Why you cannot see something screen: the eye in the tree hides the group Creatures, and the last line of the inspector says so, with the button Show it](why-unseen.jpg)

Each reason has its own button. When Move, Turn or Scale is chosen, the line also says why a thing cannot be moved.

![Every line in the dark and the light, such as for a hidden group, a size of zero, a missing model, and a thing outside of the view, each with its button](unseen-states.jpg)

### Rare kinds of value

Grids, fonts, curves, layers and pairs. Requirements: SCN-37.

![Rare kinds of value screen: grids, fonts, curves, layers and pairs](rare-values.jpg)

### Code

The built-in code editor, with the running game beside it. Requirements: COD-1 to COD-6, CTL-1.

![Code screen: the built-in code editor with the button Ask about this, and the running game beside it](code.jpg)

### Play

The running game and the console. Yellow dots mark what the agent changed. The arrow beside Play is off while the game plays. Requirements: SCN-3, SCN-5, SCN-6, CTL-3, CTL-6.

![Play screen: the running game and the console, and a bar that asks to keep two changed values](play.jpg)

### Ways to play

The tip of Play names the scene that it starts. The arrow beside it also plays the open scene, or the game in its own window. Play builds by itself. Requirements: SCN-3.

![Ways to play screen: the menu beside Play, with the first scene, this scene and its own window](play-menu.jpg)

### Play without a camera

Play is off only when the scene that it would start has no camera. The view then says so and offers to add one. Requirements: SCN-3, SCN-22.

![Play without a camera screen: Play is off, and the view says that this scene has no camera, with the button Add a camera](play-no-camera.jpg)

### Animation

Skeleton, clips and timeline. Requirements: SCN-15.

![Animation screen: skeleton, clips and timeline](animation.jpg)

### Terrain

A tool of the 3D view, with brushes, ground layers and scatter. Requirements: SCN-10.

![Terrain screen: a tool of the 3D view, with brushes, ground layers and scatter](terrain.jpg)

### Build error

A compiler error, with the last working version still showing. Requirements: SCN-5, SCN-9.

![Build error screen: a compiler error, with the last working version still showing](build-error.jpg)

### 3D view does not run

A card in the place of the picture, with the reason and the way to go on. Requirements: Q-12.

![Screen of a 3D view that does not run: a card in the place of the picture, with the reason and a button to start it again](view-not-running.jpg)

### The 3D view stopped, and the scene was refused

One card says both. What you can do something about first stands first, and its button also opens the scene again. Requirements: Q-12.

![A card in the place of the picture: the 3D view does not run, with a button to start it again, and below a line the scene that cannot be opened, with the mistake in its file](view-and-scene.jpg)

### The folder of the project is away

The folder was moved, or its disk is not connected. The app asks nothing and opens the scene when the folder is back. Requirements: PRJ-4.

![A card in the place of the picture: the folder of this project is not there now, and the scene opens when it is back](view-folder-away.jpg)

### The folder of the project cannot be opened

The system does not let the app look into the folder. When it stays so, you look at the project and decide again. Requirements: PRJ-4.

![A card in the place of the picture: Wrensmith cannot look into the folder of this project, with a button to look and decide. The list of the scene and the inspector say that they fill when it can look again](view-folder-closed.jpg)

### 3D view gets ready

A card while the graphics card gets ready, which on Windows can happen at each start. Requirements: SCN-1.

![Screen of a 3D view that gets ready: a card says that the picture lacks something until the graphics card is ready](view-gets-ready.jpg)

### Your own game in the 3D view

The view runs the code of your game, so your own components and add-ons show in it. Until the first build is ready you see the scene with what Bevy brings, and you can work in it. A line at the bottom says what is missing and why. In the inspector a component of your code has the values of the file until then. Requirements: SCN-1, SCN-8.

![The first build screen: the island with a line that says that your own code comes after the build, and components of the game without fields in the inspector](view-before-build.jpg)

When the code has an error, the last picture stays. When the game stops or does not answer, the scene goes on without it, and nothing of your work is lost. A line that asks nothing of you is grey, and one that does is yellow.

![Your own game in the 3D view, every state in the dark and the light: the first build, the finished game, an error in the code, a game that stopped, one that does not answer, a project without trust, a component of the game before and after the build, a thing that the game moves, and a game that needs one more line](game-view-states.jpg)

A game that somebody has already gets the offer once. One question has the change in both files and the plugins that draw. Nothing changes before a yes.

![Your own code in the editor, in the dark and the light: the offer with both files, a game whose start was not found, the components of the game in Add component, before a build and with an error, a picture that the game cannot show, and two versions in one game](own-code-states.jpg)

After "No" the question does not come again by itself. "Show your own code in the view…" in the menu Game opens it. In a small window its middle scrolls, and the buttons stay in sight.

![The smallest window with text at 200%, in the dark and the light: the offer at its start and further down, a list of shadows with closed rows and with an open one, and the entry in the menu Game](own-code-small.jpg)

## Make things for the game

### Material

Material values with a live preview, in the place Materials. The row below the tabs leads back to the thing that you came from. Requirements: SCN-17.

![Material screen: material values with a live preview](material.jpg)

### Effects

Particle effects and their curves. Requirements: SCN-18.

![Effects screen: particle effects and their curves](effects.jpg)

### Sound

Sounds in the world and a mixer. Requirements: SCN-19.

![Sound screen: sounds in the world and a mixer](sound.jpg)

### Game menus

Menus and displays inside the game. Requirements: SCN-20.

![Game menus screen: menus and displays inside the game](game-menus.jpg)

### Import

A model that changed in Blender. Requirements: BLN-2, BLN-5.

![Import screen: a model that changed in Blender](import.jpg)

## Work with an agent

### Agent

The real terminal of your AI tool, here Claude Code with a question. The line above it says what goes along with your prompt. Yellow dots and the bar over the view say what it changed. The text is an example. Requirements: TSK-1 to TSK-4, CTL-1, AI-1, AI-9.

![Agent screen: the terminal of Claude Code beside the scene, with the line With your prompt: Kestrel 41 in island.bsn](agent.jpg)

### The agent in Code

The lines that you chose go along with the prompt. Requirements: CTL-1, COD-1.

![The agent beside the code: three chosen lines, and the line With your prompt: energy.rs, lines 29 to 31](agent-code.jpg)

### Another tool

Every tool works in the same way, with a tab for each session. The text is an example. Requirements: AI-2, AI-8, AI-12.

![The terminal of Codex in the same panel](agent-other-tool.jpg)

### The agent large

For a long talk. At the right stands what really changed, as Wrensmith measured it. Requirements: CTL-6, TSK-7.

![The Agent panel over the whole window, with the view and the changes at the right](agent-large.jpg)

### Review

The changed code, what was measured, and what was not checked. Requirements: TSK-5 to TSK-8, CTL-6.

![Review screen: the changed code, what was measured, and what was not checked](review.jpg)

### Review in pictures

The game before and after, and the changed value. Requirements: TSK-5 to TSK-8, CTL-6.

![Review in pictures screen: the game before and after, and the changed value](review-pictures.jpg)

### Checkpoints

Earlier states, and going back. Requirements: CHK-1 to CHK-4.

![Checkpoints screen: earlier states, and going back](checkpoints.jpg)

## Everywhere

### An icon for each kind

Each kind of file, folder, code and thing has one icon, the same in every list. Kinds beside each other differ by their shape. Each family has its colour, and the shape says the rest:

- Amber: folders. Yellow: lights.
- Cyan: camera, sky, water, picture and film.
- Green: terrain, plants, sound and tests.
- Blue: scenes and models.
- Orange, soft and a bit brown: Rust files, Cargo and the parts from your own code.
- Violet: material, shader, particles, animation and skeleton.
- Grey: shapes, empty things, texts, settings and unknown files.

Inside code an icon has the colour that the word has in the text. Functions, macros and systems are blue. Structs, enums, other types, components and resources are cyan. Traits, the choices of an enum and tests are green. Constants are orange, fields violet and modules amber. Variables and keywords are grey.

In strong contrast all have the colour of the text.

A thing with nothing in it and nothing below it has the dashed square. One that only holds other things has the folder.

Below each name stands the icon of Lucide, and "ours" stands for a drawing of our own. All boards take them from `scripts/design/icons-kinds.html`, one line for each kind. Issue #510.

![Every kind with its icon at 16 px and larger, in the dark, the light and in strong contrast, and a list of files](kinds.jpg)

![Suggestions while you type, what a file has, a list of Rust files and parts from your code, in the dark and the light](code-kinds.jpg)

### Find

Search the scene, assets and commands. Requirements: DSK-6.

![Find screen: search the scene, assets and commands](find.jpg)

### Export the game

Choose the system, the name and the folder. Your own system is made on this computer, and the others by your GitHub. "How to sign it" opens the guide, because signing is up to you. Requirements: SHP-1 to SHP-4, SHP-9.

![Export the game screen: this computer makes the game for macOS, and your GitHub makes it for Windows and Linux](build-game.jpg)

Without GitHub you can still export the game for your own system.

![Export the game screen without GitHub: the cards of Windows and Linux say to connect GitHub first](build-game-no-github.jpg)

### The export runs

The steps, which you can hide. Requirements: SHP-1, DSK-10.

![The export runs screen: a bar and four steps, with buttons to stop and to hide](building.jpg)

### The game is exported

Show the folder, and read how to give it to a friend. Requirements: SHP-1, SHP-3.

![The game is exported screen: all steps are done, with a link about giving it to a friend and the button Show the folder](build-done.jpg)

### Editor settings

Theme, contrast, text size, language, the direction of up and down in the 3D view, and privacy. Requirements: DSK-8, Q-7, SCN-13.

![Editor settings screen: theme, contrast, text size, language, a switch that inverts up and down in the 3D view, and privacy](settings.jpg)

![The same page in the light look on Windows, with up and down inverted](settings-light.jpg)

### Strong contrast

The project window with strong contrast, dark and light. The open tab has a line below it. Requirements: Q-18.

![Project window with strong contrast on black](strong-contrast-dark.jpg)

![Project window with strong contrast on white](strong-contrast-light.jpg)

### A contrast theme of Windows

The app uses the eight colours that the person chose in Windows, here those of "Aquatic". Light and dark are no choice then, and the settings say so. Requirements: Q-18.

![Project window in the contrast theme Aquatic of Windows](contrast-theme-windows.jpg)

![Editor settings in a contrast theme of Windows, with the themes switched off](settings-contrast-theme.jpg)

### A desktop that does not tell its contrast

KDE tells no app which contrast it has, so the settings say that the person can choose it here. Requirements: Q-18.

![Editor settings on a desktop that does not tell its contrast](settings-contrast-unknown.jpg)

### Settings that you changed

A setting that you changed says so and can be put back. When the app cannot read a value in your settings file, it shows the text of the file at that setting and says what it uses in its place. Requirements: DSK-8, DSK-13.

![Editor settings with a theme that you chose, and a text size that the app cannot read](settings-changed.jpg)

### Programs

The programs that Wrensmith starts for you, with where each one was found. You can choose another file, and the shell for new terminals. A project can never change them. Requirements: DSK-8, DSK-13, DSK-17.

![Programs in the editor settings: Git was found by itself, the file chosen for Cargo is gone, and new terminals have the shell of the system](settings-programs.jpg)

### AI tools

The AI tools on this computer, and the one for new tasks. Requirements: AI-2, AI-7, AI-12, AI-16.

![AI tools screen: the AI tools on this computer, and the one for new tasks](ai-tools.jpg)

### Windows

The menus inside the window and the window buttons at the right. Requirements: DSK-2, DSK-3, Q-1.

![Windows screen: the menus inside the window and the window buttons at the right](windows.jpg)

### Linux light

The light theme, with the menus inside the window. Requirements: DSK-2, DSK-4.

![Linux light screen: the light theme, with the menus inside the window](linux-light.jpg)

### The smallest window

What stays when the window is 800 by 500 pixels. The last places go behind the three dots, and Perspective, Lit, Show and the speed behind the button "View". Requirements: DSK-7.

![The smallest window screen: what stays when the window is 800 by 500 pixels](small-window.jpg)

### Large text

The editor in the smallest window with its text at 200%. One button at the top takes the place of the bars at the sides. Its menu has the places, and below a line the panels with a mark at each open one. The button has a dot when something is not saved. The tools show only their icons on two lines, and the button "View" below them has the rest of the view. The mark of the axes has no room there. Requirements: DSK-7, DSK-15.

![Large text screen: the smallest window with text at 200%, and the open menu with the places](large-text.jpg)

### Large text, every state

The same window with the menu closed, with the menu further down at the panels, and with a scene that is not saved yet. Requirements: DSK-7, DSK-15.

![Large text, every state screen: the closed menu, the panels further down in the menu, and a scene that is not saved yet, in the dark and the light](large-text-states.jpg)

### The Wrensmith menu on macOS

About stands first and alone, with "Check for updates…" below it. Requirements: DSK-1, Q-7.

![The Wrensmith menu screen on macOS: About, Check for updates, Settings and the items of the system](app-menu.jpg)

### About Wrensmith

One window of our own on every system, with the title bar of that system. "Copy" takes the text without names or folders, and with the day as 2027-01-12 in every language. "Check for updates" opens the answer in the window that you work in.

![About screen on macOS: the logo, the versions, the system, the graphics card and links](about.jpg)

![About screen on Windows: the same window with the title bar of Windows](about-windows.jpg)

## Set up the game

### Project settings

Name, window, icon and files. Requirements: PRJ-6.

![Project settings screen: name, window, icon and files](project-settings.jpg)

### Controls

Actions with their keys and buttons. Requirements: GAM-1.

![Controls screen: actions with their keys and buttons](controls.jpg)

### Languages

The texts of the game in every language. Requirements: GAM-2.

![Languages screen: the texts of the game in every language](languages.jpg)

### Saved games

What is saved, and trying older saved games. Requirements: GAM-3.

![Saved games screen: what is saved, and trying older saved games](saved-games.jpg)

### Add-ons

Crates with their licence and Bevy support. Requirements: PRJ-7.

![Add-ons screen: crates with their licence and Bevy support](add-ons.jpg)

## Shape the world

### Physics

Collision shapes, and what collides with what. Requirements: SCN-24.

![Physics screen: collision shapes, and what collides with what](physics.jpg)

### Light and sky

Time of day, sun, fog and camera look. Requirements: SCN-25.

![Light and sky screen: time of day, sun, fog and camera look](light-and-sky.jpg)

### Paths

Where characters can walk, and one path. Requirements: SCN-26.

![Paths screen: where characters can walk, and one path](paths.jpg)

### Behaviour

What a character decides, and why. Requirements: SCN-27.

![Behaviour screen: what a character decides, and why](behaviour.jpg)

### Cutscene

Shots, movement, light, music and texts on a timeline. Requirements: SCN-28.

![Cutscene screen: shots, movement, light, music and texts on a timeline](cutscene.jpg)

## Work faster

### Add

Groups at the left, and pictures of what you can add. Enter adds the chosen thing where you look. Typing turns the same window into a list. Requirements: SCN-22.

![Add screen: groups at the left, and pictures of what you can add](add.jpg)

### Add something from the project

The files of the project are a group of their own, with a picture of each model. The search finds them too, below the heading "From this project". Requirements: SCN-22.

![The pictures of your own files: the group From this project, with models, an effect, sounds and a menu](add-project-pictures.jpg)

![Add from the project screen: a typed word leaves two models and a scene](add-from-project.jpg)

### Everything you can add

Every group of the window with its things, from lights to menus. Requirements: SCN-22.

![Everything you can add screen: every group of the window with its things, from lights to menus](add-everything.jpg)

### A sky with one click

"Sky" makes the whole sky: a thing of its own, a sun when the scene has none, and what each 3D camera needs. One undo takes it back. The 3D view shows it as the game does, and "Sky" in the menu "Show" hides it there. Requirements: SCN-22, SCN-54.

![A sky with one click screen: the island below a blue sky, with Sky selected in the tree and the open menu Show](sky.jpg)

The row stands under "Lights" until the window has the group "Terrain and sky". The question comes only when Cargo.toml has to change. Requirements: SCN-22, SCN-54.

![Every step in the dark and the light: the row Sky in the window Add something, the question with the lines of Cargo.toml, and Sky in the menu Show](sky-steps.jpg)

### Folders in the assets

Folders that fold out, a file dragged to another folder, and the menu of a folder. Requirements: AST-4, AST-5, AST-8.

![Folders in the assets screen: folders that fold out, a file dragged to another folder, and the menu of a folder](asset-folders.jpg)

"List" shows the same files with their kind, size and day. The line at the bottom says how many scenes use the chosen file. A click on a title sorts by it. The choice stays until you take the other one.

![The assets as a list screen: the files of a folder with their kind, size and day of the last change](asset-list.jpg)

"View" in the bar has the three views: pictures, a list and compact. Compact shows a small icon and the name, in as many columns as fit, from left to right, and scrolls down as the pictures do. Nothing in the bar moves when the view changes, and the chosen file stays in sight. Issue #513.

![Three views of the same folder, in the dark and the light: pictures, a list and compact](asset-views.jpg)

The same menu has the size of the pictures, and the order with its direction: "A to Z" or "Z to A" for the name and the kind, "Smallest first" or "Largest first" for the size, and "Newest first" or "Oldest first" for the day of the last change. The three sizes are grey while a list or the compact view is chosen. The menu is the same in every window, and scrolls in the smallest one.

![Small, medium and large pictures, the menu "View" with text at 200%, and the whole menu with the order, in the dark and the light](asset-view-sizes.jpg)

The line about a look that did not finish lies over the bottom, and everything that was found can be used. In a small window with large text the panel is a list without the tree, because pictures have no room. The first row goes up one folder, "View" has the types and the order, and one button lets the panel fill the window. Requirements: AST-1, AST-5, AST-8.

![The assets, every state in the dark and the light: the first look, a project without files, nothing found, too many files, a look that took too long, matches with their folders, a folder that may not be read, and the smallest window with text at 200%, also with the search and the types beside it](asset-states.jpg)

### Bring files in

Files that you drag from outside are copied into the folder below the pointer. What a model needs and has beside it comes along. Requirements: AST-2.

![Files from outside over the assets screen: the pictures have a blue frame, and a label says that 3 files are copied to creatures](bring-in.jpg)

Nothing is written over without a question, and a file that is replaced goes to the trash first. A file is there whole or not at all, also after "Stop" and on a full disk. Bevy reads no .fbx and no .obj, so the app says how Blender makes a .glb of them.

![Bring files in, every state in the dark and the light: a name that is taken, a model in .fbx and one in .obj, a .gltf without its files, a large copy, a full disk, and a model that is very large or very small](bring-in-states.jpg)

### Move, delete and make files

A file that scenes use asks before it goes, and names them. A file that only your code names asks too, with the line in the code. A file that nothing uses goes at once. Wrensmith never changes your code, so after a move it says which line still has the old name. When a move could not change every scene, you choose what happens. Requirements: AST-4, AST-8.

![Move, delete and make files, every state in the dark and the light: deleting a file and a folder that scenes use, a file that nothing uses, a move that did not reach every scene, an undo that left a file alone, the menu Create, a new folder that gets its name, and a file that the code names, before a delete and after a move](asset-change-states.jpg)

### Add while you search

As soon as you type, the same window shows one list with what fits, below its headings. Escape, or an empty search field, brings the groups back. Requirements: SCN-22.

![Add while you search screen: two letters leave shapes, a camera and files of the project](add-search.jpg)

### Add something in the smallest window

With little room the groups stand in one button above the pictures, and four pictures still fit in a row. The arrow keys
move in the pictures. Up from the first row goes to the button, and Enter opens it. From a right click in the 3D view the
words say that the thing comes to that place. Requirements: SCN-22, DSK-7.

![Add something in the smallest window with text at 200%: the pictures of a group, the open button with the groups, the list while you type, and the words after a right click](add-small.jpg)

### Create

What you can make in the assets, with a few words for each. Requirements: AST-1, SCN-15, SCN-17, SCN-18, SCN-20.

![Create screen: what you can make in the assets, with a few words for each](create.jpg)

### Right-click menu

Actions for the thing under the pointer, in the tree as in the 3D view. Requirements: SCN-23, SCN-43.

![Right-click menu screen: the actions for a creature in the tree, from Cut to Delete](right-click.jpg)

### Several things

Four things selected, with the values that they share. A change goes to all of them. Parts that only some of them have are counted at the top, so nobody thinks that they are lost. Requirements: SCN-21.

![Several things screen: four things selected, with their shared values](several-things.jpg)

A value that differs says "Mixed" in grey, and X, Y and Z do so each by itself. A switch has a line in its middle, and a colour shows two halves. Nothing moves when the value becomes the same. While you drag a number, it shows how far all of them go. When one of them cannot take a value, nothing changes and the line at the bottom names it.

![Values of several things, every state in the dark and the light: each kind of value mixed and the same, a drag, things without a part in common, a thing that cannot take the value, and the smallest window with text at 200%](mixed-states.jpg)

### Line up several things

"Left" is left as you look at the scene, along the nearest axis. While the pointer or the focus is on a button, a line in the view shows where the edges or the middles will be. Each button is one step to undo. Requirements: SCN-21.

![Line up screen: the pointer is on Left, its tip says what happens, and a line in the view shows where the left edges will be](line-up.jpg)

"Left", "Right", "Top" and "Bottom" use the outermost edge of all of them. "Centre" is the middle between left and right, and "Middle" the one between top and bottom. "Even gaps" leaves the outer two where they are and needs three things. A flat scene has no "On the ground", and no other button moves for that. "Same turn" takes the turn of the last one that you chose. The menu Edit and a right-click have "Line up" too, beside "Put on the ground".

![Line up, every state in the dark and the light: three things before and after each button, the menus, two things in a flat scene, the tip of Same turn, a thing that cannot move, and the smallest window with text at 200%](line-up-states.jpg)

### Template

Changing a template that copies follow. Requirements: SCN-11.

![Template screen: changing a template that copies follow](template.jpg)

### Undo history

Every step with its author. Requirements: SAV-1, SAV-6.

![Undo history screen: every step with its author](undo-history.jpg)

## Look after the project

### MCP server

What is connected to the MCP server, what each connection did last, and what they may do. Requirements: AI-13 to AI-15, AI-17.

![MCP server screen: two connections with what they did last, and what they may do](mcp-server.jpg)

### Profiler

What makes the game slow. Requirements: SCN-16.

![Profiler screen: what makes the game slow](profiler.jpg)

### Activity

Background work and messages. An AI tool that says that it waits has a line with "Show", and you answer in its terminal. Requirements: DSK-10, TSK-3.

![Activity screen: background work and messages](activity.jpg)

#### Background work, every state

The list is the same in every window, so each line of a build names its project. Work that stops says "Stopping…" and has no button any more. What ended has the reason and one button that helps.

![The list with two builds and an update that run, and with a failed, a stopped and a finished build below them](work-states.jpg)

#### Scenes that take long

A scene that takes longer than 3 seconds to open or to save has a line too. Opening can be stopped. Saving cannot, because a file is saved whole or not at all. "Show" leads to the tab with the reason.

![The list with a scene that opens and one that is saved, and below them scenes that were stopped, not opened, open, saved and not saved](work-scenes.jpg)

#### Background work in light

![The same list in the light look](work-light.jpg)

#### Background work with nothing in it yet

![The list while nothing runs: what comes here, in one sentence](work-empty.jpg)

#### Background work that failed and was not seen yet

The button at the bottom left says it until somebody opens the list.

![The status bar says that one failed, and the list is closed](work-failed.jpg)

#### Background work with text at 200%

![The list in a small window with large text: it scrolls, and the heading stays](work-large.jpg)

## When something is different

### Empty project

An empty world, with three ways to start. Requirements: SCN-22, AST-2.

![Empty project screen: an empty world, with three ways to start](empty-project.jpg)

### Recovery

Getting work back after a crash. Requirements: SAV-3.

![Recovery screen: getting work back after a crash](recovery.jpg)

### Missing files

Files that moved, and how to repair them. Requirements: AST-3.

![Missing files screen: files that moved, and how to repair them](missing-files.jpg)

### Game stopped

The game crashed and the editor is still there. Requirements: SCN-4, SCN-32.

![Game stopped screen: the game crashed and the editor is still there](game-stopped.jpg)

### Changed elsewhere

Another program changed the file of a scene, and you have work in it that is not saved. A bar over the bottom of the view asks what should stay, and you can go on working until you choose. "Keep both" comes first and joins the two in one step, and Undo takes that back. When something has to be chosen, "Compare…" comes first, and "Keep both" stands only in its window. A tight window has only "Compare…", and its window has the rest. Undo also brings your work back after "Use the file". Requirements: SAV-4.

![Changed elsewhere screen: a bar over the bottom of the view with the buttons Compare, Keep both, Use the file and Save over the file](changed-elsewhere.jpg)

![Every state of the bar in the dark and the light: the changes do not touch each other, both changed the same thing, a tight window with only one button, and large text](changed-elsewhere-states.jpg)

### Compare your work with the file

"Compare…" shows what you changed and what changed in the file. When both changed the same thing, or one side deleted it, you choose for each thing. A line names up to three things, and from four on it ends with "and 1 more" or a higher number. It also says which value changed, where the app knows it. A line under a number marks what differs from before. "Keep both" waits until everything is chosen. In a small window "Cancel" goes, because the x does the same, and both sides of a choice stay beside each other. Requirements: SAV-4.

![Compare screen: your changes beside the changes in the file, which do not touch each other](compare.jpg)

![Choose screen: two places for Kestrel 41, and a rock that one side changed and the other deleted](compare-choose.jpg)

![The same window when it is narrow, and the smallest window with text at 200%, where the whole first choice is in sight](compare-states.jpg)

![Both changed the colour of a lantern, shown as a square beside its number, and one side deleted a barn in which the other moved a rock: nothing chosen in the dark, both chosen in the light, and the smallest window with text at 200%](compare-more.jpg)

### A scene whose file is gone

Another program moved or deleted the file of an open scene. The app has the last copy, keeps the picture, and writes the file again when you want that. Requirements: SAV-2, SAV-4.

![A bar over the bottom of the picture: island.bsn is not on the disk any more and Wrensmith still has it, with a button to save it again](scene-gone.jpg)

![Every state in the dark and the light: the file is gone, the scene is being saved, could not be saved with the reason, another program broke the file, the rows in the list of scenes, a narrow tab with large text, and the message at the next start about work that was not kept](scene-gone-states.jpg)

### Two scenes inside each other, every state

The line over the view names both scenes, and its button takes the one out that leads there. It is one step to undo. In
the smallest window with text at 200% the whole sentence and the name of the button stay in sight. Every line over the
view has this form there. Requirements: SCN-11.

![Two scenes inside each other, every state screen: the line over the view, a narrow view, the smallest window with text at 200%, and the list of problems](scenes-in-a-circle-states.jpg)

### Another folder in the place of a project

Somebody moved the project that you have open, and another folder has its name now. The app stops as soon as it sees that. Each scene with work that is not saved has a button that saves a copy elsewhere, and Wrensmith also keeps the work for when you open your own folder again. When a build or a game ran, the window says that they can have used the new folder until then. Looking at the new folder asks for trust first. Requirements: PRJ-4, SAV-2.

![A question that says that the folder is not the one you trusted, with two scenes that are not saved](folder-replaced.jpg)

When a scene has its copy, its row says where. When the work could not be kept, no key closes the question, and only a copy or "Close without saving" does. A project that only moved has one window: the old one stays open when some of its work could not go along.

In a small window the question opens at the first scene, with its whole button in sight, and goes on to the next one after each copy.

![Every state in the dark and the light: a copy that is there and one on its way, a copy of every scene, work that could not be kept, a project that moved, and the smallest window with text at 200%](folder-replaced-states.jpg)

### Wrensmith asks about a project again

The trust can end for other reasons, for example because the project starts other programs now or it was away and its disk says too little to know it again. The same window then says the reason. Everything has stopped before it comes. Requirements: PRJ-4.

![A question that says why Wrensmith asks about this project again, with buttons to close the project or to look and decide](ask-again.jpg)

### What Git starts in this project changed

You trusted the project before, and since then the settings of its repository name other programs. The app uses no Git there until you agree, and everything else works. A setting that leads out of the repository says that the app does not show what can start from there. Requirements: PRJ-4.

![A question that asks if Wrensmith may use Git in this project, with a setting that names a program and one that leads out of the repository](git-allow.jpg)

### The look at Git did not finish in time

A busy computer or a slow disk can need more time than the look at the settings of Git has. Nothing is broken then, so the app names no file and asks for no repair. It uses no Git in the project until a look has finished, and you can look again. Requirements: PRJ-4.

![A question that says that Wrensmith could not check Git here yet, with the buttons to cancel and to look again](git-late.jpg)

### A folder that does not open

The app looks into a folder before it opens it. When it cannot finish, it says why and what helps, and never that a game is not there. There can be too much in the folder, this computer can be too busy, or another program can have a file open for a moment. Requirements: PRJ-2, PRJ-4.

![The small window in the dark and the light with three reasons: too much in the folder, a look that took too long, and a file that could not be read, each with Close and a button that helps](folder-not-opened.jpg)

### The game page when a look was not finished

The project is open and everything else works. The app uses no Git until it has looked at what Git would start, and "Look at Git" looks again. About the files for AI tools it only tells you, because you start the tool yourself. Requirements: PRJ-4.

![The page of a game with two notes: the look at Git is not finished, with the button Look at Git, and the look at the files for AI tools is not finished](look-not-finished.jpg)

### Lines that the app adds to a project

A game needs a line in two files to load your scenes. The app shows both before it writes anything, and you can copy them, say no, or undo it later. The same question comes for every line that the app adds to your code. Requirements: GAM-7.

![A question that shows one new line in Cargo.toml and one in src/main.rs](add-lines.jpg)

### The newer library of a game

A game loads its scenes with our library, and `Cargo.toml` names the version of it. When a game comes from an older Wrensmith, the page of the game says so, and Problems names it too. "Not now" changes nothing, and the page does not ask again for the same version. The version numbers are examples. Requirements: Q-13.

![The page of a game from an older Wrensmith: a note with See the change and Not now, and the same words in the problems](library-older.jpg)

You see the line before and after. Nothing is written before you choose "Change the line".

![A question that shows the line of the library in Cargo.toml with the old and the new version](library-question.jpg)

When the file changed while you looked, nothing is written, and you see the line as it is now.

![The same question with a red line that says that Cargo.toml has changed and nothing was written](library-changed.jpg)

After that, a button goes back to the version from before.

![The page says that the game has the new version now, with a button to go back to the old one](library-given.jpg)

A game from a newer Wrensmith is left alone.

![The page says that a newer Wrensmith fits this game, with a button to check for updates](library-newer.jpg)

![Every state of the note and the question in the dark and the light, also narrow](library-states.jpg)

### Unsaved work

One window names every scene with unsaved work, before its tab, its project or the app closes. Such a tab has a dot before its name. Requirements: SAV-2.

![Unsaved work screen: two scenes with their folders, and buttons to close without saving, to cancel, or to save and close](unsaved.jpg)

The window closes only when every scene is saved. Otherwise it stays and says why below that scene. "Save a copy elsewhere…" stands there too, and opens the window of the system for choosing a place.

![Every state in the dark and the light: a save failed, it saves, newer work, another program changed the file, the file is gone, the app quits, and the tabs with a dot](unsaved-states.jpg)

A new colour, a first cube or a new component can still wait for its file when the disk is busy. The question names it, saving waits for it, and nothing closes without it. When it does not work, the reason stands in the question, and the question stays open. It also names a field whose text is no value. The question never closes by itself. When everything came and nothing is unsaved, it says so, and only Cancel and Close are left. Messages in the corner wait until the question is gone.

![Closing while a change is still on its way, in the dark and the light: it waits for its file, the file is still not there after Save, the change did not work, only something new is unsaved, a field with a word in place of a number, the smallest window with text at 200%, and the question when there is nothing to save any more](closing-waits.jpg)

Two scenes never go into one file. While you choose a place or a copy is being saved, the buttons that cannot work are off, and their tip says why.

After the copy nothing can get lost, so the red button goes, and the window waits until you choose Close. When nothing is unsaved and only a game runs, the question is about that alone.

![A copy is written and everything is safe, a second scene that may not go into the same file, the copy failed too, the buttons that are off with their reason, and the questions before a game stops: to close, to quit and to restart](safe-to-close.jpg)

### Update

A new version of the app, and what changed since yours. The green button at the bottom opens it, and is there only when there is a new version. Requirements: Q-7.

![Update screen: a new version, with the changes of each version since yours, and buttons to install it, to wait or to skip it](update.jpg)

A test version says so in the line below its name. It comes only when you switched that on in the settings.

![Update screen for a test version: 0.3.0-rc.1, a test version of 0.3.0 that can have more faults](update-test-version.jpg)

Notes that are very long end with "There is more to read about these versions on the website." and the link "All releases". While the pointer rests on a link in the notes, its tip shows the address.

The button and the window show the download. You can go on working, and stop it. "Stop" stands at the start, so that a double click on "Install update" does not hit it.

![Update screen while it downloads: 31 of 48 MB, with a button to stop](update-loading.jpg)

Before the restart, the window names what is unsaved or still running.

![Update screen when it is ready: a scene is not saved and an agent still works, with buttons to skip this version, to wait or to save and restart](update-ready.jpg)

The app replaces itself only when it came in a form of ours. Somebody with our `.deb` downloads the new one and opens it.

![Update screen for the .deb: a sentence that says to download the new one and open it, with buttons to skip this version, to wait or to download](update-deb.jpg)

Every other copy is updated where it came from, such as in a package manager. The line at the top then leaves out the size of the download.

![Update screen for a copy that was installed in another way: a sentence that says to update it there, a link to all releases, and buttons to skip this version or to wait](update-elsewhere.jpg)

"Check for updates…" always gives an answer, also when there is nothing new.

![Update screen without a new version: you have the newest version, checked just now, with a link to all releases](update-newest.jpg)

While the window stays open, it says how old the answer is: "Wrensmith 0.2.0. Checked 5 minutes ago.", and after an hour "Checked today at 14:05." The look of each day waits until the window is closed.

After the download the app checks the new version and starts it once. Nobody knows how long that takes, so the bar only moves.

![Update screen while the app gets the new version ready: it starts once to see whether it works here](update-preparing.jpg)

A version that is ready goes in when you quit, or at once when you restart.

![Update screen when nothing runs: it is installed when you quit Wrensmith, with buttons to skip this version, to close or to restart now](update-on-quit.jpg)

macOS does not tell the app whether Quit in the Dock or the end of a session ends it, so nothing goes in then. There the window also says "After Quit in the Dock it waits for the next time."

A game or a build that a restart ends has its name there. Below it stands "Without a restart, the update is installed when you quit Wrensmith."

![Update screen when the game runs: one thing is still running, with buttons to skip this version, to wait or to end it and restart](update-running.jpg)

"Later" is quiet for a day. A version that is ready still goes in when you quit. "Skip this version" removes it, and nothing goes in.

When something goes wrong, your Wrensmith works as before, and the window says so first.

![Update screen after a problem: the disk is full, with buttons to close or to try again](update-failed.jpg)

Every other problem looks the same, with these words:

| What happened | What the window says |
|---|---|
| No answer | The server did not answer. Check your connection to the internet, and try again. |
| GitHub answers something else | Wrensmith could not read what GitHub answered. Try again later, or look at the website. |
| Too many questions from one network | GitHub answers no more questions from your network for now. Try again in an hour. |
| No right to change the folder | You may not change the folder of Wrensmith. Ask who looks after this computer, or install it for yourself. |
| No right to write in the folder for downloads | Wrensmith may not write in the folder where it keeps the download: (the path) Make sure that this folder is yours, and try again. |
| A link, a file or another disk in the place of that folder | A link, a file or another disk stands in the place of the folder where Wrensmith keeps the download: (the path) Move it away, and try again. |
| On Windows a link leads that folder out of the profile | The folder for downloads leads to a place where other users of this computer can change files: (the path) Move it back into your own folder, or download the new version from the website. The button Download opens the page with the versions. |
| Still in the disk image, on macOS | Move Wrensmith to Applications first, and then update. |
| A folder where nothing can be replaced | Wrensmith cannot replace itself in this folder. Install it in a folder of your own, and then update. |
| Not all of it arrived | The new version did not arrive whole. Try again. |
| It does not start here | Wrensmith 0.3.0 does not start on this computer, so it was not installed. You can skip it and wait for the next one. |
| Windows installs something else | Windows installs something else at this moment. Try again when that is done. |
| Unpacking took too long | This computer took too long to unpack the new version. Try again when it has less to do. |
| It did not take its place | Wrensmith 0.3.0 did not take its place, so the old version started again. Try again. |
| Anything else | Something went wrong. The log says more. |

The path of a folder has a line of its own, in letters of one width.

After "does not start", "Skip this version" is the main button. After "anything else" there is a button for the log. When only the check failed, the heading is "Wrensmith could not look for a new version", and the button at the bottom does not tell it.

A file that is not from us can mean that somebody attacks you, so the words lead to the page that says how to tell us.

![Update screen after a file that is not from us: it was not installed, with a link to tell us](update-not-from-us.jpg)

### Updates in the settings

Which version you have, whether the app looks for a new one by itself, and when it last did. "Also get test versions" is off until you switch it on. The tip of "Check now" says the whole day and time. Requirements: Q-7.

![Updates page of the settings: the version with a button to update, a switch for new versions, one for test versions, and the last check with a button to check now](settings-updates.jpg)

### Unfinished restore

The app stopped while it went back to a checkpoint, so it asks before the project opens. Requirements: CHK-3.

![Unfinished restore screen: 14 of 20 files are done, with buttons to finish it or to go back](unfinished-restore.jpg)

When the restore began in another folder, the screen names it, and no answer is the main button.

![Unfinished restore screen for a restore that began in another folder: a warning that both answers replace files in this project](unfinished-restore-elsewhere.jpg)

When the note about a restore is damaged, nobody can finish it, and the app goes on without it. What can belong
to another project or to you stays where it is, and the app says where.

![Screen after a restore that nobody can finish: something is still in a folder, with buttons to show the folder, to close and to show the checkpoints](restore-left.jpg)

## Go deeper

### World

Resources, states and systems of the running game. Requirements: SCN-33.

![World screen: resources, states and systems of the running game](world.jpg)

### Add component

Making a new component in Rust from a form. Requirements: SCN-8, SCN-34.

![Add component screen: making a new component in Rust from a form](add-component.jpg)

### Checks

Tests in the code, and rules that play the game. Requirements: TSK-6, TSK-10.

![Checks screen: tests in the code, and rules that play the game](checks.jpg)

### New Bevy version

Moving a project step by step. Requirements: PRJ-8, Q-13.

![New Bevy version screen: moving a project step by step](new-bevy-version.jpg)

### Choices for a new Bevy version

What needs a choice, with the old and the new look beside each other. Requirements: PRJ-8, SCN-55.

![Choices for a new Bevy version screen: what needs a choice, with the old and the new look beside each other](bevy-choices.jpg)

### Layout

A tab that is dragged, the panels and saved layouts. Requirements: DSK-7, DSK-12.

![Layout screen: a tab that is dragged, the panels and saved layouts](layout.jpg)

### Shortcuts

Every shortcut, with a conflict. Requirements: DSK-3, DSK-8, DSK-11.

![Shortcuts screen: every shortcut, with a conflict](shortcuts.jpg)

### A shortcut that is taken

When another command has the keys already, you see which one before anything is saved. Requirements: DSK-11.

![A window that asks for new keys and says that another command has them already](shortcut-taken.jpg)

### Shortcuts for commands that do not exist

When your settings file has keys for a command that the app does not know, the page says so above the list. You can look at the file or take the line out. A line for a command that exists only on macOS says so on other systems, and has no button to take it out, because the same file can be in use on a Mac. Requirements: DSK-11.

![The page Shortcuts with a warning above the list: no command has this name](shortcut-lost.jpg)

## Shape an idea together

### Connect an AI tool

The exact change to a file, before it is made. Requirements: AI-4, AI-10.

![Connect an AI tool screen: the exact change to a file, before it is made](connect-ai.jpg)

### Without an AI tool

The editor with no AI tool installed. Requirements: AI-3, AI-6.

![Without an AI tool screen: the editor with no AI tool installed](without-ai.jpg)

### Versions

Three results of one idea beside each other. Requirements: TSK-11, AI-8.

![Versions screen: three results of one idea beside each other](versions.jpg)

### A model to look at

A tool hands in a model that it made in Blender. You see it from all sides, beside the others or in the island, with the numbers that Wrensmith measured. It is in the game only when you put it there. Requirements: BLN-4, BLN-5.

![A model to look at screen: a blue animal in an empty room, its triangles, height, parts and bones, and the buttons Open in Blender, Throw away and Put it in the game](model-to-look-at.jpg)

### First steps

A tour in the real editor. Requirements: FST-4.

![First steps screen: a tour in the real editor](first-steps.jpg)

## Make a 2D game

### A 2D scene

Pictures and tiles in a flat view, in the same project as the 3D island. Requirements: SCN-45, SCN-46.

![A 2D scene screen: pictures and tiles in a flat view, in the same project as the 3D island](scene-2d.jpg)

### Paint tiles

Brushes, the tiles of a picture, and layers. Requirements: SCN-47, SCN-49.

![Paint tiles screen: brushes, the tiles of a picture, and layers](tiles.jpg)

### Animate with pictures

Frames in a row, with their time and events. Requirements: SCN-48.

![Animate with pictures screen: frames in a row, with their time and events](frames.jpg)

### Cut a picture

Turning one picture into frames or tiles. Requirements: SCN-48.

![Cut a picture screen: turning one picture into frames or tiles](cut-picture.jpg)

### Add in a 2D scene

The same window, with what fits a flat scene. Requirements: SCN-22, SCN-46.

![Add in a 2D scene screen: the same window, with what fits a flat scene](add-2d.jpg)

## Logo

A wren on an anvil, for a small bird that builds and a smith who makes things by hand.
Below 48 pixels the anvil goes and the bird grows. The files are in [brand](brand):

- `icon.svg` and `icon-small.svg` for the app icon
- `mark.svg` and `mark-light.svg` in one colour, for light and dark backgrounds
- `icon.ico` for Windows, made from the two icons above, with `icon-small.svg` below 48
  pixels
- `social-preview.jpg` for links that people share

The orange belongs to the logo. The interface keeps its neutral colours. Each system
needs its own icon format. The one for macOS is made with the first release. The name still needs a
trademark check (issue #11), and the logo belongs in that check.

![Logo sheet: the icon at several sizes, one colour versions and the ideas that were not chosen](logo.jpg)

## Work with Git

### Changes in Git

Git is a place of its own in the bar at the left, with the number of changed files. Changed files, the parts of one file, and a commit message. Requirements: GIT-1, GIT-2, GIT-9, GIT-11.

![Changes in Git screen: changed files, the parts of one file, and a commit message](git.jpg)

### A project without Git

One button to start. Requirements: GIT-1.

![The place Git in a project without Git: what it is good for, and the button Start using Git](git-none.jpg)

### History

Commits with the lines of their branches, and one commit with pictures of the scene. Requirements: GIT-2, GIT-7.

![History screen: commits with the lines of their branches, and one commit with pictures of the scene](git-history.jpg)

### Branches

The branches as a tree above the status bar, with what you can do with one. Requirements: GIT-5.

![Branches screen: the branches as a tree above the status bar, with what you can do with one](git-branches.jpg)

### Find a branch

A search through all branches, commits and tags. Requirements: GIT-5.

![Find a branch screen: a search through all branches, commits and tags](git-find.jpg)

### Get a project from Git

A link, a folder, and a check that Git can reach it. Requirements: GIT-4, GIT-6.

![Get a project from Git screen: a link, a folder, and a check that Git can reach it](git-get.jpg)

### Choose from GitHub

Your projects and those of your teams. Requirements: GIT-10.

![Choose from GitHub screen: your projects and those of your teams](git-get-github.jpg)

### Both changed the same scene

Two versions of a scene, and a choice for each value that both changed. Requirements: GIT-3.

![Both changed the same scene screen: two versions of a scene, and a choice for each value that both changed](git-merge.jpg)

### Both changed the same code

Both versions of the code with the result between them. Requirements: GIT-12.

![Both changed the same code screen: both versions of the code with the result between them](git-merge-code.jpg)

### Pull requests

A pull request with its pictures, checks and answers. Requirements: GIT-13.

![Pull requests screen: a pull request with its pictures, checks and answers](git-pull-requests.jpg)

### History of one thing

What changed in one creature, when, and by whom. Requirements: GIT-8.

![History of one thing screen: what changed in one creature, when, and by whom](git-thing.jpg)

### Who changed each line

Each line of code with its person and day. Requirements: GIT-8.

![Who changed each line screen: each line of code with its person and day](git-lines.jpg)

### The Git menu on macOS

macOS draws the menu, with our items as text. Requirements: DSK-1, GIT-1, GIT-5, GIT-7 to GIT-9, GIT-13.

![The Git menu on macOS screen: macOS draws the menu, with our items as text](git-menu.jpg)

### The Git menu on Windows and Linux

Our own menu inside the window, with icons and counts. Requirements: DSK-2, GIT-1, GIT-5, GIT-7 to GIT-9, GIT-13.

![The Git menu on Windows and Linux screen: our own menu inside the window, with icons and counts](git-menu-windows.jpg)

### Stop while commits are moved

What nothing else keeps is named before you go back. Requirements: GIT-5.

![Stop screen: two commits that no branch, tag or server keeps, with a button to keep them in a new branch](git-stop.jpg)

### A lock that Git left behind

Git was ended in the middle. The app says so, and removes the lock only after your yes. Requirements: GIT-1.

![Git lock screen: the file, its age and a button to remove it](git-lock.jpg)
