<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Requirements

Release 1.0.0 needs every "Must" and every "Should". A "Must" is something that no game
can do without, and a "Should" makes the work better. The [roadmap](roadmap.md) says in which
release each subject comes. Each requirement has an id that issues and tests refer to. An id is never used
again for something else.

## Who it is for

- **The developer with an AI subscription** gives tasks to agents and wants to see
  the result in the running game.
- **The solo game maker** has an idea, directs the agent, and tunes the result by
  hand. They can read code or are willing to learn.

Both make their own game. Wrensmith makes none of its own
([ADR 0019](adr/0019-complete-product.md)). The [comparison](comparison.md) shows what
other engines offer and what is planned here.

The product is a real Rust project. Someone who never wants to see code can get
far, and will sometimes need help.

## Goals

- You can make a whole game by hand, with the tools a game editor is expected to have.
- You can hand any part of the work to an agent, which uses the same tools and shows proof.
- You can select anything and say what should change about it.
- An AI can complete the whole loop: edit, build, play, look, correct.
- A person can see and undo everything the AI did.
- Every project keeps working when Wrensmith is uninstalled.

## Non-goals

- A new game engine or renderer. Bevy does that.
- A code editor with everything RustRover, VS Code or Zed can do. The built-in one
  stays small.
- A modelling or sculpting tool. Blender does that.
- Visual scripting.
- Games for consoles, Apple TV and visionOS.
- An AI service, AI accounts or resold model access.

## Functional requirements

### Projects

| Id | Level | Requirement |
| --- | --- | --- |
| PRJ-1 | Must | Create a Bevy project from a template that builds and runs unchanged with `cargo run`. |
| PRJ-2 | Must | Open an existing Cargo project that uses a supported Bevy version. |
| PRJ-3 | Must | Check for the Rust toolchain and system libraries, and say how to install what is missing. |
| PRJ-4 | Must | Ask whether a project is trusted before running any of its code. |
| PRJ-5 | Should | Open a file and line in another code editor that the user chose. |
| PRJ-6 | Should | Change the game's name, icon, window, first scene and graphics in project settings. |
| PRJ-7 | Must | Find, add, update and remove add-ons, with their maker, licence and Bevy support shown first, and use their parts in scenes. |
| PRJ-8 | Must | Move a project to a new Bevy version in a copy: change known names in scenes and code, ask where a choice is needed, show add-ons that do not fit yet, and compare before and after. |
| PRJ-9 | Should | Show how much space the build files of a project take, and clean them. |
| PRJ-10 | Should | Choose the platforms of a game in the project settings, and see for each what is missing, what it costs and which computer can build it. |

### First use

| Id | Level | Requirement |
| --- | --- | --- |
| FST-1 | Must | Start without an account, sign-in or network connection. |
| FST-2 | Must | Go from the first start to a running example through at most three decisions. |
| FST-3 | Must | Show the progress of the first Bevy build, which takes minutes, and let the user look around meanwhile. |
| FST-4 | Should | Offer a short tour that uses the example project. |
| FST-5 | Should | Show help for Bevy and for the game's own code beside the work, also without a network. |

### Desktop

| Id | Level | Requirement |
| --- | --- | --- |
| DSK-1 | Must | Show the menus in the system bar at the top of the screen on macOS, with the standard app, Edit and Window menus. |
| DSK-2 | Must | Show the same menus in a menu bar inside the window on Windows and Linux. |
| DSK-3 | Must | Use each system's own shortcuts, and show them in the menus. |
| DSK-4 | Must | Use the system's file dialogs, and follow its light or dark setting. |
| DSK-5 | Should | List recent projects in the File menu, the macOS Dock menu and the Windows jump list. |
| DSK-6 | Must | Reach every action through a command palette. |
| DSK-7 | Must | Resize, hide, move and reset panels, and remember the layout per project and place. |
| DSK-8 | Must | Change shortcuts, theme, text size and tool locations in the settings. |
| DSK-9 | Should | Open more than one project, each in its own window. |
| DSK-10 | Must | List running and finished background work in one place, with progress and a way to stop it. |
| DSK-11 | Should | Change every shortcut, and see a conflict before it is saved. |
| DSK-12 | Should | Show several views of the scene at once, and put panels on a second screen. |
| DSK-13 | Must | Keep editor settings for the user, and project settings for the shared project and for the project on this computer. A setting of a project never decides which program starts. |
| DSK-14 | Should | Open a project from the file manager, also when the app already runs. |
| DSK-15 | Must | Change the size of the whole interface with one setting, including code, differences and the terminal. |
| DSK-16 | Must | Prepare a problem report with version, system and log, show all of it, and send nothing by itself. |
| DSK-17 | Should | Open the person's own shell in the folder of the project, in a panel at the bottom, only in a project that the person trusts. |

### Saving and recovery

| Id | Level | Requirement |
| --- | --- | --- |
| SAV-1 | Must | Undo and redo every scene edit, whoever made it. |
| SAV-2 | Must | Show unsaved changes, and ask before closing them. |
| SAV-3 | Must | Offer unsaved scene work again after a crash. |
| SAV-4 | Must | Notice files changed outside the app. Reload them, or ask when there are unsaved edits. |
| SAV-5 | Must | Never leave a half-written file, also when the computer stops during a save. |
| SAV-6 | Should | Show the undo steps as a list with their author, and go to any step. |
| SAV-7 | Must | Keep recovery data on disk while someone works, so ending the app or the computer loses at most a few seconds. |
| SAV-8 | Must | Save every open scene and code file with unsaved work before the game starts, and start nothing when one cannot be saved. |
| SAV-9 | Must | Save a code file by itself when the person goes to another window. A scene is saved only when the person says so or starts the game. |

### Tasks and proof

The agent works inside the editor ([ADR 0017](adr/0017-full-editor.md)).

| Id | Level | Requirement |
| --- | --- | --- |
| TSK-1 | Must | Give the AI tool a goal in its own prompt, with the project, scene and selection as context. The person sends it, and the app never does. |
| TSK-2 | Must | Show for each task whether it is ready to check, accepted or taken back, and "working" or "waiting for you" only when the tool says so. |
| TSK-3 | Must | Tell the user when the tool says that it waits, and when changes are ready to check. |
| TSK-4 | Must | End the access of an AI session to the scene and the game at once, at any moment. What it did stays and can be undone. |
| TSK-5 | Must | Accept a result, ask for a change in the prompt of the tool, or go back to the checkpoint before it. |
| TSK-6 | Must | Collect the proof of a task: pictures of the game, build and test results, changed files and scene changes. |
| TSK-7 | Must | Mark proof that the app measured itself apart from what the agent claims. |
| TSK-8 | Should | Compare before and after, as pictures and by playing both. |
| TSK-9 | Should | Record a short clip of the game as proof. |
| TSK-10 | Should | Let an agent play with scripted input and check rules, such as "no creature falls through the ground". |
| TSK-11 | Should | Try several versions of an idea and choose one. |
| TSK-12 | Must | Ask an agent with each proof how it was measured and what it did not check, and show both. |
| TSK-13 | Should | Run a check on the version before the change too, and show when it could not fail. |

### Hands-on control

| Id | Level | Requirement |
| --- | --- | --- |
| CTL-1 | Must | Select one or more things, or click a place where nothing stands, and the AI tool knows it with the next prompt. The user sees what goes along and can leave it out. "Ask about this" puts a short reference into the prompt of the tool and never sends it. This works in the 3D view, the scene tree, the assets, the inspector, the code and the problems, while editing and while playing. The app has no text field of its own for an AI. |
| CTL-2 | Must | Change every value of the running game in the inspector. |
| CTL-3 | Must | Keep a tuned value in the project, or throw it away. |
| CTL-4 | Must | Open the code behind a thing. |
| CTL-6 | Must | Mark what the agent changed in the scene tree, the inspector and the files, and keep or undo each change. |

### Scene and play

| Id | Level | Requirement |
| --- | --- | --- |
| SCN-1 | Must | Show the scene in a 3D viewport with an entity tree and an inspector. |
| SCN-2 | Must | Save scenes as text that a person can review in Git. |
| SCN-3 | Must | Play, pause, step and stop the game in its own process. |
| SCN-4 | Must | Survive a crash of the game. |
| SCN-5 | Must | Show compiler errors and game output. |
| SCN-6 | Must | Show live component values of the running game. |
| SCN-7 | Must | Place, move, rotate, scale, copy and delete entities with handles in the 3D view, in world or local space, with snapping. |
| SCN-8 | Must | Add, change and remove components, including the game's own. |
| SCN-9 | Must | Jump from a compiler error to the line in the code editor. |
| SCN-10 | Should | Shape and paint terrain. |
| SCN-11 | Should | Reuse a group of entities as a prefab. |
| SCN-12 | Must | Search, sort into folders, hide and lock entities in the scene tree. |
| SCN-13 | Must | Fly, orbit and focus the camera of the 3D view, and switch between perspective and straight views. |
| SCN-14 | Must | Show the view lit, unlit or as wireframe, and show or hide the grid, lights, cameras and collision shapes. |
| SCN-15 | Should | Edit animation clips on a timeline, with bones, keys and events. |
| SCN-16 | Should | Show how long each part of a frame takes. |
| SCN-17 | Should | Edit materials with a live preview. |
| SCN-18 | Should | Make particle effects, with values that change over the life of a particle. |
| SCN-19 | Should | Place sounds in the world, and set their levels in a mixer. |
| SCN-20 | Should | Lay out the menus and displays of the game itself. |
| SCN-21 | Must | Select several things, see the values they share, and change or line them up together. |
| SCN-22 | Must | Add shapes, lights, cameras and project assets from one menu with search. |
| SCN-23 | Must | Offer the actions for a thing in a right-click menu, also from the keyboard. |
| SCN-24 | Should | Edit collision shapes in the 3D view, and choose which layers collide. |
| SCN-25 | Should | Set the time of day, sky, fog and camera look together, with ready-made choices. |
| SCN-26 | Should | Show where characters can walk, and the path one takes. |
| SCN-27 | Should | Show what a character decides, and why, while the game plays. |
| SCN-28 | Should | Make cutscenes on a timeline with cameras, movement, sound and texts. |
| SCN-29 | Must | Show a changed scene, model, image, material or shader in the running game without a restart. |
| SCN-30 | Should | Replace the code of a system in the running game after a save. |
| SCN-31 | Must | Say after each change whether it is live or needed a restart. |
| SCN-32 | Should | Go back to the same place in the game after a restart. |
| SCN-33 | Should | Show every entity of the running game, also those that the code made, and find those with or without a component. Show and change its resources and states, and show its systems with their order. |
| SCN-34 | Should | Make a new component from a form that writes the Rust code. |
| SCN-35 | Should | Measure distances, and snap to the corners and surfaces of other things. |
| SCN-36 | Should | Play as a chosen screen size, and with a controller. |
| SCN-37 | Must | Show every value of a component in the inspector with a fitting field, and say so when a value cannot be shown or changed. |
| SCN-38 | Must | Show a rotation in degrees by default, and as x, y, z and w on request. |
| SCN-39 | Must | Show which values differ from their default, and set one back. |
| SCN-40 | Must | Keep values of an unknown type when a scene is opened, edited and saved, and show that they are unknown. |
| SCN-41 | Should | Repair a scene after a component got a new name in the code. |
| SCN-42 | Must | Make, open, rename, copy and delete scenes, and have several open at once. |
| SCN-43 | Must | Cut, copy and paste things within a scene and to another one, and group and ungroup them. |
| SCN-44 | Should | Save places of the camera in the 3D view, and go back to one. |
| SCN-45 | Must | Hold 2D and 3D scenes in one project, and open each in a view that fits it. |
| SCN-46 | Must | Place, move, turn, scale and order pictures in a 2D scene, with snapping to pixels. |
| SCN-47 | Should | Paint tiles on several layers, with tiles that fit their neighbours. |
| SCN-48 | Should | Cut a picture into frames or tiles, and make a clip from frames with times and events. |
| SCN-49 | Should | Give pictures and tiles a collision shape in a 2D scene. |
| SCN-50 | Should | Show what a selected camera sees in a small picture in the view. |
| SCN-51 | Must | Set the values that belong to the whole scene, such as the background and the light from everywhere. |
| SCN-52 | Must | Show which components a component brings along, and set their values. |
| SCN-53 | Must | Add a component from one window with groups and search, by our name or the name in Bevy. |
| SCN-54 | Must | Show the parts that Bevy does not list, such as a sound file and the sky of real air. |
| SCN-55 | Must | Say when a new start value of Bevy would change the look of a scene, and offer to keep the old look. |
| SCN-56 | Should | Go from one animation to another by rules, such as from walking to running, and blend them. |
| SCN-57 | Should | Join two bodies, such as a door on a hinge, and show the joint in the 3D view. |
| SCN-58 | Should | Draw a path in the view, and let things move along it. |
| SCN-59 | Must | Explain the errors of Bevy in plain words, and lead to the thing or the line that causes them. |
| SCN-60 | Should | Look through a camera of the scene, and move that camera by moving the view. |
| SCN-61 | Should | Build rooms and levels from simple blocks: draw them, move their sides, cut one out of another, and give each side a material. |

### Parts of the game

| Id | Level | Requirement |
| --- | --- | --- |
| GAM-1 | Should | Set keys and controller buttons per action and situation, and try them. |
| GAM-2 | Should | Keep the texts of the game in a table per language, and show what is missing or too long. |
| GAM-3 | Should | Choose what a saved game holds, and test older saved games. |
| GAM-4 | Should | Give a game a page where a player sets the volume, the screen and the keys, and keep what they chose. |
| GAM-5 | Should | Give a game a character that walks and a camera that follows, in 2D and 3D. |
| GAM-6 | Should | Keep data of the game, such as items and enemies, in files that the inspector edits. |
| GAM-7 | Should | Load the scenes and the shapes for collisions in a game without a window or a graphics card, such as a server. |

### Git

| Id | Level | Requirement |
| --- | --- | --- |
| GIT-1 | Must | Show changed files, commit chosen files or parts of them, and fetch, pull and push. |
| GIT-2 | Should | Show a changed scene as pictures and as a list of changed things. |
| GIT-3 | Must | Merge two versions of a scene thing by thing, and ask only where both changed the same value. |
| GIT-4 | Must | Get a project from a link, with the sign-in or SSH key that the computer already has. |
| GIT-5 | Must | Make, switch, rename, compare, merge and delete branches, without losing changes. |
| GIT-6 | Must | Run no Git command in an opened folder before the project is trusted. |
| GIT-7 | Should | Show the history with the lines of its branches, and filter it by branch, person, day, file or thing. |
| GIT-8 | Should | Show who changed a line of code or a thing in the scene, when, and with which AI tool. |
| GIT-9 | Should | Stash changes, undo a commit with a new one, and copy a commit to another branch. |
| GIT-10 | Should | Choose a project from GitHub or GitLab after signing in through their own programs. |
| GIT-11 | Should | Warn about large files before a commit, and set up Git LFS. |
| GIT-12 | Must | Solve a conflict in code with both versions and the result beside each other. |
| GIT-13 | Should | Show pull requests with their checks and changes, play one, and answer it. |

### Code

| Id | Level | Requirement |
| --- | --- | --- |
| COD-1 | Must | Open, edit and save the project's code and text files, with colours for Rust, TOML, WGSL and WESL. |
| COD-2 | Must | Search in a file and in the whole project. |
| COD-3 | Must | Show errors and warnings at the line where they are. |
| COD-4 | Must | Suggest completions, show help for a name, and go to its definition. |
| COD-5 | Must | Keep the running game visible beside the code. |
| COD-6 | Should | Rename a name everywhere, and format a file when it is saved. |

### Assets

| Id | Level | Requirement |
| --- | --- | --- |
| AST-1 | Must | Browse the project's models, images, sounds and scenes, with previews. |
| AST-2 | Must | Add files by dragging them in, and copy them into the project. |
| AST-3 | Must | Report missing and broken assets with the places that use them. |
| AST-4 | Must | Update the references when an asset is moved or renamed in the app. |
| AST-5 | Must | Search and filter assets by type and folder. |
| AST-6 | Must | Drag an asset into the 3D view or onto a field of the inspector. |
| AST-7 | Should | Set size and compression for images, and quality for sounds, per file or folder. |
| AST-8 | Must | Show the folders as a tree that folds out, and make, rename, move and delete folders and files in it. |

### Shipping a game

| Id | Level | Requirement |
| --- | --- | --- |
| SHP-1 | Must | Make a release build with its assets in one folder for the current system. |
| SHP-2 | Must | Leave all editor and AI parts out of that build. |
| SHP-3 | Must | Explain how to sign and publish the result. |
| SHP-4 | Must | Build the game for Windows, macOS and Linux through the person's own GitHub. |
| SHP-5 | Must | Put the licences of all code in the finished game, and name each asset without a known origin. |
| SHP-6 | Should | Play the game in the browser, and make a folder that runs on any web server. |
| SHP-7 | Should | Play the game on a connected Android phone, with controls for fingers and a view of its shape, and make a package for the store. |
| SHP-8 | Should | Play the game on a connected iPhone or iPad from a Mac, and make a package for the store on a Mac or through the person's own GitHub. |
| SHP-9 | Must | Never ask for a signing key or its password, never open a file with one, and leave signing and uploading to the person. |

### AI tools

| Id | Level | Requirement |
| --- | --- | --- |
| AI-1 | Must | Run the user's installed, unmodified vendor CLI in a built-in terminal. |
| AI-2 | Must | Support Claude Code, Codex CLI and Antigravity CLI through one common adapter. |
| AI-3 | Must | Leave sign-in to the vendor's own flow. Never read, store or forward credentials. |
| AI-4 | Must | Offer project tools to every CLI over the Model Context Protocol (MCP). |
| AI-5 | Must | Let the AI read the scene, change it, play the game, take screenshots and read errors. |
| AI-6 | Must | Work fully with no AI installed. |
| AI-7 | Must | Let users add any AI tool that runs in a terminal, with a small text file and without a new version of the app. |
| AI-8 | Should | Run more than one AI session, each in its own Git worktree. |
| AI-9 | Must | Show when an AI changes the scene or controls the game, and offer a stop that works at once. |
| AI-10 | Must | Ask before writing an MCP file, and show the change. |
| AI-11 | Should | Give new projects an instruction file that tells an AI the Bevy version and conventions. |
| AI-12 | Must | Treat all AI tools the same. One page in the settings shows each tool's state and chooses the one for new tasks. No fixed part of the window and no button that asks names a vendor. |
| AI-13 | Must | Show the state of the MCP server with one button in the status bar. The button also says how many connections there are. It opens the panel with the connections, and offers to start the server again or stop it. |
| AI-14 | Must | Set what AI tools may do per kind of action: look, change the scene, play. Going back to a checkpoint is always up to the user. |
| AI-15 | Should | Connect another program to the MCP server. |
| AI-16 | Must | Work with an AI model on the user's own computer, through a tool that supports one. |
| AI-17 | Must | Show each connection to the MCP server by itself: the name that the tool gives, where it was started and what it did last. The user can end one connection and keep the others. |

### Blender

| Id | Level | Requirement |
| --- | --- | --- |
| BLN-1 | Must | Open a project's `.blend` file in the installed Blender. |
| BLN-2 | Must | Export a saved `.blend` file to glTF and reload it in the scene. |
| BLN-3 | Must | Accept glTF files from any other source. |
| BLN-4 | Should | Let the AI create and change models in Blender. |
| BLN-5 | Should | Show a preview of an AI model change before it is accepted. |

### Checkpoints

| Id | Level | Requirement |
| --- | --- | --- |
| CHK-1 | Must | Record a checkpoint before an AI session starts and whenever the user asks. |
| CHK-2 | Must | Show what changed since a checkpoint. |
| CHK-3 | Must | Restore a checkpoint, after first recording the current state. |
| CHK-4 | Must | Leave the user's branch, index and commit history untouched. |

## Quality requirements

The numbers are targets. The roadmap's spikes measure them, and a target that
proves wrong is changed here with the measurement.

| Id | Requirement |
| --- | --- |
| Q-1 | Windows 11 on x86-64, macOS on Apple Silicon and Linux on x86-64 are supported from the first release. Windows 11 and Linux on ARM64 follow with 0.17.0. Macs with Intel and a Raspberry Pi are not supported. |
| Q-2 | The macOS app is signed with a Developer ID and notarized, so it opens without an unidentified developer warning. The Windows installer is signed with the publisher's name. |
| Q-3 | Every download has a published checksum, and the updater verifies a signature of each package that it installs. |
| Q-4 | The app opens to the project list within 3 seconds on an M1 Mac. |
| Q-5 | A small Rust change in the template project is playable again within 5 seconds, after the first build. |
| Q-6 | The editor stays above 60 frames per second with 5,000 simple entities on an M1 Mac. |
| Q-7 | The app sends no telemetry. The only request it makes on its own is an update check, which can be turned off. |
| Q-8 | Every action has a keyboard route, and text size is adjustable. |
| Q-9 | The interface text is English and kept in translation files. |
| Q-10 | A click or key press shows a response within 100 milliseconds, also during a build. |
| Q-11 | The shell uses less than 500 MB of memory with the template project open. The engine and game are measured apart. |
| Q-12 | A crash of the engine, game, Blender or an AI CLI leaves the shell running, and the engine restarts with the scene. |
| Q-13 | From 1.0.0 on, a project made with an older release opens in a newer one, after a backup when its format changes ([ADR 0058](adr/0058-no-old-versions-before-stable.md)). |
| Q-14 | Everything except the update check and the user's own AI CLI works offline once the crates are downloaded. |
| Q-15 | Logs stay on the computer and hold no file contents, terminal contents or credentials. |
| Q-16 | Labels and roles are available to Narrator on Windows, VoiceOver on macOS and Orca on Linux. |
| Q-17 | A user guide covers every "Must" requirement. |
| Q-18 | The app is readable in the contrast themes of Windows and with increased contrast on macOS. |
| Q-19 | A project whose scene makes the engine crash can be opened without starting that scene. |

## Checking the requirements

Every "Must" requirement has at least one test or a written manual check before
release 1.0.0. The issue that builds it names the id. A requirement
that turns out wrong is changed here in the same pull request as the code.

## The example game

Wrensmith ships one small example game with terrain, characters, plants and sound. It
is a template and the material for the tour. The tests open it, and the measurements
above use it. It shows features and is not a product of its own.
