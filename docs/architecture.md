<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Architecture

This describes the planned design. A part that is built says so. The
[decisions](adr/README.md) hold the reasons.

## Overview

Wrensmith is a full game editor with an agent inside
([ADR 0017](adr/0017-full-editor.md)). You and the agent use the same commands on the
same files, and the app shows what the agent changed, with proof.

```mermaid
flowchart TB
  subgraph App["Wrensmith shell (GPUI)"]
    UI["Panels<br/>scene tree, inspector, code, assets, console, agent"]
    TERM["Agent terminal"]
    CHK["Checkpoints"]
    BLN["Blender bridge"]
    CTL["Local control endpoint"]
  end
  ED["Wrensmith engine (Bevy, no window)<br/>scene, 3D view, build and play"]
  CLI["Vendor CLI<br/>claude, codex or agy"]
  WMCP["Wrensmith MCP server"]
  GAME["The game<br/>own process"]
  BL["Blender<br/>own process"]
  FILES[("Project folder<br/>Rust, .bsn, .blend, .glb, Git")]
  RA["rust-analyzer<br/>own process"]
  IDE["Another code editor<br/>if you want one"]

  UI <-->|frames, input, scene data| ED
  TERM -->|starts in a pseudo-terminal| CLI
  CLI -->|stdio| WMCP
  WMCP -->|private socket| CTL
  CTL --> ED
  CTL --> CHK
  CTL --> BLN
  ED -->|builds, starts, streams| GAME
  BLN -->|starts| BL
  CLI --> FILES
  BL --> FILES
  ED --> FILES
  CHK --> FILES
  IDE --> FILES
  UI -->|language server protocol| RA
  RA --> FILES
```

The project folder is the shared truth. Every tool reads and writes ordinary
files, so any of them can be replaced.

## Parts

### Shell

The window the user sees is a GPUI app with components from GPUI Kit
([ADR 0010](adr/0010-gpui-shell.md)). It draws all panels, holds the terminal
and starts the engine. For small pictures of the files of a project it starts a second one for a while
([ADR 0061](adr/0061-small-pictures-from-a-second-engine.md)).

### Code editor

A small editor built on the one in GPUI Kit, with the user's own `rust-analyzer` for
completion and errors ([ADR 0018](adr/0018-code-editor.md)). It starts
`rust-analyzer` only in a trusted project.

### Engine

The shell talks to it through a versioned protocol
([ADR 0012](adr/0012-process-protocol.md)). It is our own Bevy
process without a window ([ADR 0013](adr/0013-own-engine.md)). It draws the 3D view and handles
selection and the tools in the view. It shows a copy of one scene and holds none: the scenes, their undo and their files
are in the app ([ADR 0048](adr/0048-scenes-in-the-app.md)). The shell sends it input and shows its frames. Only this crate
uses Bevy, so a new Bevy version has one place to land.

This is what is built. It draws scenes and follows their edits. The mouse moves the camera, selects, and moves
things with handles. The app shows scenes, and has no screens for edits or the tools of the view yet.

- **Start.** The program `wrensmith_engine` reads the invitation of the app from its standard
  input, finds what can draw, and joins. Started by hand it says so and ends.
- **Main loop.** One round takes the messages, lets every system of Bevy work, and draws when
  something changed. After a message the next round comes at once, at most 120 times a second.
  While something moves there are 60 a second. When nothing happens the pause doubles up to one
  second, and nothing is drawn.
- **Pictures.** Bevy draws into a picture of the asked size. The graphics card copies it into one
  of three buffers, and a thread of its own sends it. While no buffer is free, the engine draws
  nothing, so a slow computer gets no pile of work. A picture that lacks something, because
  Bevy still makes the programs for the graphics card, waits up to 2 seconds. After that the app
  gets it, and hears `Preparing` until the view is complete. On Windows the compiler for DirectX 12
  makes the difference ([ADR 0040](adr/0040-directx-compiler.md)). A picture that cannot be read is
  drawn again.
- **Scenes** are `.bsn` files ([ADR 0039](adr/0039-scene-files.md)). The engine opens and
  writes no scene that somebody works on. The app gives it the scene in front in pieces, and then each change with the
  version it is made for. An engine that misses a piece or has another version says so, and gets the whole scene again.
  The view makes only what is different again. From the project the engine reads what it has to show: models, pictures
  and the scenes inside that scene, all from the folder that the person trusted. Each project that opens has an
  asset source of its own, so a file of the one before never shows in it. The
  camera of the view starts where the first camera of the scene stands, flat or with depth, and
  the cameras of the scene draw nothing.
- **The values of a thing** come with two questions, and both read the types that Bevy has registered, so a part of the
  game answers as one of Bevy does. `DescribeTypes` says what a part is: its values with their kinds, choices and limits, what it
  starts with, and the help from the code. That stays the same while the engine runs, so the app asks once.
  `ReadValues` says what the values of one thing are in one version of its scene, also those that the file leaves
  out, with why each part is there. What the scene says comes from the scene. Only what it does not say
  comes from the world, after Bevy worked out what follows from the last edit. A value that no file can hold, such as
  a list, says so. Parts and values that we do not know are named in the answer, and they stay in the file.
- **Tools of the view.** The camera, the handles, the lines and the wireframe are Bevy's
  ([ADR 0024](adr/0024-bevy-first.md)). A handle moves things in the picture only, and the app
  makes one step of undo of the whole drag. The selection and the camera belong to an open scene and are not saved. After a crash the app
  sends the camera back with `CameraMove::Return`. Everything that the mouse does
  is a message too: `MoveCamera`, `ChangeView` and `Select`. `HideAndLock` names what a person hid
  or locked, which no scene has. The app hears `SelectionChanged` and `ViewChanged`, whoever did it. A view that rests draws nothing.
- **Input** becomes the events that Bevy gets from a real window. The app knows which sign a key
  has and not where it is, so the engine takes the place on an American keyboard.
- **What is wrong** with a scene or a file goes to the user as a `Problem`, and the engine goes
  on. It has an English text and a code with values, so the app can say it in another language. The log holds our own lines, without content of the project (Q-15). Of an error in a library it has the place in the code and not its words. `RUST_LOG` does
  not change that.
- **Ends.** Each end can be told apart:

| What happens | What the app hears | Exit code |
| --- | --- | --- |
| The app asks for the end | An answer, then `Left(Asked)` | 0 |
| The app is gone | Nothing. The engine ends by itself, at the latest after a second, also in the middle of its work | 1 |
| Nothing can draw | `Left(NoGraphics)` | 1 |
| A panic, a graphics card that does not open, refuses or is lost, too much memory, or files that never end | A `Problem` with the scene when it can still be sent, then `Lost` | 101 |

The app has to read the standard error of the engine all the time, or the engine stops when that
is full.

### Messages and pictures

`wrensmith_link` connects the two ([ADR 0012](adr/0012-process-protocol.md),
[ADR 0037](adr/0037-pictures-without-shared-memory.md)). Both use it.

```mermaid
sequenceDiagram
  participant A as App
  participant E as Engine
  A->>A: Open a private socket or pipe
  A->>E: Start, with address and token on its input
  E->>A: Token, protocol, Bevy, abilities
  alt They fit
    A-->>E: Welcome, with a token for pictures
    E->>A: Second connection for pictures
    A->>E: Open the project, load a scene, inputs
    E-->>A: One answer for each question
    E->>A: Pictures, only the newest waits
  else They do not
    A-->>E: Why not
    A->>A: Explain it to the user
  end
```

- **Questions** get one answer: a result, a reason why not, or a time limit in the app. A
  question can be taken back. At most 64 are open at once.
- **Inputs** get no answer. Each has a number, and a picture says which input it shows. When the
  engine is far behind, it hears that no key and no button is down any more, so none stays down for
  ever. The newest size, focus, modifiers and place of the pointer still arrive.
- **Problems** come by themselves and name the scene that has them, also when the file is a model.
  The app forgets them when the scene comes into the view again, and the engine then tells them all anew.
- **Paths** are places in the project. The one who gets a path resolves it before it touches a
  file.
- **When the engine dies,** every open question ends at once. The open scenes are in the
  app, so no edit and no step of undo goes with an engine, and no file is read again. The next engine gets the scene in
  front, and no other one. So a scene that crashes it again is known,
  and the user can leave it closed (Q-12, Q-19). When the engine could name the scene, as it does when the graphics card
  refuses it or the memory runs out, only that one is left closed, and at once. Without a word from
  the engine, one end can be chance: the system or a person can end a program at any moment. So the
  app opens the scene once more, and leaves it closed when the engine ends a second time in a row
  while it opens. Any picture shows that the engine works, and then the counting begins anew, also
  after the tab closed or the person started the 3D view again. A scene that ends the engine after
  its first picture stays closed after the third time. An hour of work in between begins that
  counting anew. When the engine says that the graphics card did not open, or that its driver refused
  a shader, no scene is blamed. The app starts the engine again after each pause, and at the end it says
  that reason. A shader that is refused each time can still be one that only one scene
  needs. So the scene that the engine worked on is then closed until a person opens it again, and the
  others open. An engine that ended before its project was open had none. When a second scene meets
  the same before any picture comes, neither is the reason, and the 3D view says that the driver is.
  A shader that is refused only after a minute of work counts for its scene, and the third time closes it.
  An engine that ran for less than an hour and reached no scene uses up one of its five starts.
  `scenes.toml` in the data folder keeps the closed scenes, so the project opens the next
  time without starting them, until a person opens one again and a picture shows it. A scene is not in
  it when the engine named a lost graphics card, a driver that built no shader, the system or its own
  mistake as the reason. Then the
  pauses begin anew for the other scenes.
- **When the engine hangs,** the app says so after 5 seconds, or after 2 minutes while the engine says that it
  works on a scene, and nothing in the app waits for it. The engine only counts as there when its main loop gets to its messages. The time that the
  computer sleeps counts for no limit.
- **When either side sends rubbish,** the connection ends and says what was wrong. A message that
  is only unknown, as from a newer version, is refused, and the connection stays.

**In the app,** each project window has one engine. It starts with the first scene that somebody
looks at, and ends with the window or with the trust in the project. The app looks at that trust again
before each scene. It asks for the scene of the tab in front only, so a crash has one suspect. A tab that nobody sees takes no pictures, and
gives back the memory of its last one. GPUI gets each picture without a copy, in the pixels that the
panel covers. While a panel changes size, the last picture fills it until the next one comes.

### Agent terminal

The crate `wrensmith_terminal` is built, and the main window does not show it yet. Its panel runs any
program in a pseudo-terminal, unchanged, and knows no tool by name
([ADR 0003](adr/0003-run-vendor-clis.md), [ADR 0043](adr/0043-terminal.md)). The core is
`alacritty_terminal`.

```mermaid
flowchart LR
  PROG["Program"] -->|bytes| OUT["Thread that reads"]
  OUT -->|16 buffers of 16 KiB| SCREEN["Thread with the screen"]
  SCREEN -->|one frame after each drawn one| PANEL["Panel"]
  PANEL -->|keys, mouse, paste, size| SCREEN
  SCREEN -->|bytes| IN["Thread that writes"]
  IN --> PROG
```

- **Speed.** The window draws a finished frame and never waits for the program. When all buffers are
  full, the program waits. A terminal that nobody sees makes no frames, and one at rest has only
  threads that sleep.
- **Memory.** At most 10,000 older lines are kept, or fewer in a very wide window, so that they take at
  most 60 MB. Marks above letters and addresses have a limit of 32 MB together.
- **States.** `State` is starting, running, ended with a code, or could not start with the reason.
  `TerminalEvent` also tells that a program is busy, went quiet or rang the bell. A terminal cannot
  know that a program waits for an answer. The hooks of a tool can, and they belong to its adapter.
- **Text stays here.** The text of a terminal is never written to a file or a log.

An adapter describes each CLI: how to find it, how to read its version, how to
register an MCP server, and how it reports that it is working, waiting or finished.
An adapter is a small text file. The program itself knows no tool by name, so the
tools we ship and the ones a user adds work the same way. It contains no login code.
The app never starts a tool from an adapter file inside a project before the user
trusts that project, because such a file names a program to run. A project keeps its
adapters in `wrensmith-adapters`, and a change in one asks again.

A model on the user's own computer comes in the same way. Ollama, for example, starts a
coding tool with a local model through one command.

| CLI | Command | Project MCP file |
| --- | --- | --- |
| Claude Code | `claude` | `.mcp.json` |
| Codex CLI | `codex` | `.codex/config.toml` |
| Antigravity CLI | `agy` | `.agents/mcp_config.json` |

Wrensmith shows the change to an MCP file before writing it, and keeps the
entries that are already there. Each vendor's own trust and approval prompts
stay in place.

### MCP server

One server, `wrensmith`, gives every CLI the same tools
([ADR 0005](adr/0005-mcp-for-project-tools.md)). Scene edits use the same commands
as the interface, so you can undo them. Planned tools:

| Tool | Does |
| --- | --- |
| `scene_read`, `scene_edit` | Read the scene, and change it with undo |
| `play`, `stop`, `screenshot` | Run the game and look at it |
| `task_update`, `proof_add` | Report progress, and hand in proof |
| `project_info` | Reports the Bevy version, crates and conventions of the project |
| `world_read` | Reads resources, states and values of the running game with the time in the game, once or for some seconds |
| `world_measure` | Measures in the running game, such as distances and the height above the ground |
| `checks_run` | Runs the tests and the rules of the game |
| `build_errors` | Returns the last compiler errors as structured data |
| `game_output` | Returns recent output of the running game |
| `checkpoint_create`, `checkpoint_list`, `checkpoint_diff` | Work with checkpoints |
| `blender_export` | Exports a `.blend` file to glTF |
| `model_preview` | Renders a model from several angles |

Restoring a checkpoint is a user action in the app. The AI can only propose it.

Each AI tool starts a small program of ours, `wrensmith-mcp`, as its own MCP server over
standard input and output. That program connects to the app through the private socket. So a
tool that is open twice has two connections. The app shows each one with the name that the tool
gives in its requests, the folder it was started in and its last request. The protocol keeps
nothing between requests, and one connection can hold several conversations, so the app never
takes a connection for a task.

The MCP button in the status bar shows this server, the connections and
what they may do. The app starts it with the project.

### Commands and undo

Every edit is a command, whoever makes it ([ADR 0020](adr/0020-commands-and-undo.md)).
The app runs them and keeps the lists for undo. Menus, shortcuts, the command
palette and the MCP tools come from the same register.

The crate `wrensmith_scene` does this for scenes, without Bevy
([ADR 0042](adr/0042-scene-document.md)). `wrensmith_desk` is built, and holds the open scenes in the app with it, on a
thread of its own ([ADR 0048](adr/0048-scenes-in-the-app.md)). Each window has one, in
`scenes/open` of the app, and a folder that takes the place of another one gets a new one. It opens a scene also while no engine
runs. `engine/showing.rs` gives the one in front to the engine, which the desk then keeps up to date. The engine
has no part in this, and the protocol has no message to open, edit or save a scene. The screens ask that crate, and an agent
will ask it the same things: `EditScene`, `MoveThings`, `Undo`, `Redo`, `GoToStep`, `SaveScene` and `AnswerFileChange`.
They look into a scene with `ListThings`, `ReadThing` and `ListSteps`. `SceneState` says how a scene stands, also when its file was written last, by whatever program.

- **A document** keeps every byte of its file, also comments and what nobody knows. An edit changes
  the text in one place.
- **A thing** has a number that stays the same through edits, undo, a crash and a file that is read
  again. It never stands in the file.
- **The names of a scene** and the values that point to them are counted once, at the first edit that asks.
  Each change brings the count along, so the work of an edit grows with what it changes, and a test holds that.
- **After each command** the screens hear which things came, moved, changed and went, and the world of Bevy comes
  along. What a system of the game does to that world never reaches the
  scene.
- **A drag in the view** moves the things in the picture only. The desk makes one command of the last state when you let go, and also when the engine ends in the middle.
- **Each open scene** has its list of steps, with names and authors. A drag is one step. The list has a limit
  for memory.
- **A crash** loses at most the edits of the last five seconds. The desk writes the others as recovery data, in the
  data folder of the user. A crash of the engine loses none.
- **A file that changed outside** becomes a step too. With unsaved edits the person chooses.
- **A file that is gone** leaves the app with the last copy, so the scene counts as not saved. Closing its tab keeps it
  open, the list of scenes still shows it, and it closes by itself when the file is back.
- **Work that only the recovery data has** stands in the list of scenes too, with "Not saved yet" or "Not on the disk",
  also before any scene is open. The list asks `wrensmith_desk::kept_scenes`, and so does every other place that tells
  about such work.
- **Recovery data belongs to one folder.** The identity of the folder and the path of the scene inside it make the name
  of the file, so the data goes along when the folder moves on its disk. Another project at the
  same path gets none of it. `Closing::copies` gives the same work to the app at once, and the question about another
  folder saves it elsewhere. One folder has one window, also after it moved (`project/moved.rs`), because two would
  write the same data. Some disks, such as those with
  FAT, do not tell one folder from another for good. There the data goes by the path, and the list and the scene say
  that it may belong to another project.
- **A desk that closes** writes what nobody saved, in the background. The next one for the same folder waits for that,
  or it would read older edits. Meanwhile the tab says "Opening the scene", and kept work is not in the list yet. When
  the disk gives no answer for two minutes, the card says so and offers "Start it again", which waits anew. Other
  folders do not wait.
- **The end of the app** closes every desk and waits for what they write, within the three seconds that it has for its
  last work. What is not written then is noted in the marker of the run, and the next start names those scenes. It says
  that the work was not kept when the disk refused it, and that it may not be kept when the disk was only too slow.
  Work that got lost when its project closed earlier is noted in the same way.

`wrensmith_bsn` reads the text below it, and uses none of our other crates, because a game loads its scenes
with it too. `wrensmith_loader` is what the game uses, until Bevy can load a `.bsn` file itself. A project gets
one line for it in its `Cargo.toml` and one that adds the plugin, and the app shows both before it writes them
([ADR 0049](adr/0049-scenes-in-games.md)). The engine makes its values with the same code, and a test holds the
things of the view against those of a game.

### Changes while the game runs

Values go straight to the running game, changed assets are loaded again, and the code of
a system can be replaced. Other code changes need a build and a restart
([ADR 0025](adr/0025-hot-reload.md)). The engine and the game build on Bevy's own handles,
cameras, picking, reflection and Remote Protocol
([ADR 0024](adr/0024-bevy-first.md)).

### Background work

Builds, imports, exports, tests and AI tasks are jobs with a name, progress, a result
and a way to stop. The shell shows them in one list. No job blocks the window.

The list is the module `work` of the app. It starts and stops nothing itself. Whoever does the work
keeps a `Running` as long as it goes on, tells it how far it is, and says how it ended. When that is
dropped, such as with the window of a project, the work stands in the list as stopped.

### Tools per area

Physics, controls, path finding, sound and the other areas each have one chosen
library behind one boundary ([ADR 0022](adr/0022-game-libraries.md)). Components from
the game's own code show in the inspector through Bevy's type information
([ADR 0023](adr/0023-extending.md)).

### Starting other programs

The crate `wrensmith_process` starts every other program: the AI tools, Cargo,
`rust-analyzer`, Blender, Git, the engine and what runs in the terminal
([ADR 0032](adr/0032-fixed-from-the-first-release.md)). It is built. The parts that use it
are not. A lint in `clippy.toml` refuses `std::process::Command` everywhere else.

- **Who decides.** An argument comes from our own source code, from the user, or it is the
  full path of a file. A file of a project has its own way in, which follows links and
  refuses what leads out of the project. A command of a project has its own type and starts
  only with a proof that holds the exact command the user saw. The compiler cannot check
  everything: it believes `UserChoice::made_by_the_user` and `Word::path`, and a text that is
  stored for as long as the app runs passes as our own. Reviewers look at those calls.
- **Environment.** At the start the app asks the login shell once, in the background and with
  a time limit of 15 seconds. When the shell only answers without the start files for a
  terminal, such as `.zshrc`, or not at all, `Programs::environment` says so and the app tells
  the user. Without an answer, programs get the app's own environment with the usual folders
  for tools. That also holds when the shell is on a disk that does not answer: after one second
  more, programs go on without it, and an answer that comes later still counts. On Windows the app reads the present values from the registry. A new one that names an unknown variable is left out.
  `Programs::refresh` asks again, and a worse answer never takes the place of a better one.
  The app calls it from a "Look again" button, and when its window comes to the front while a
  program is missing.
- **Finding.** A program is never taken from the project or the current folder, also not
  through a link. A batch file on Windows runs with `NoDefaultCurrentDirectoryInExePath`, so
  that `cmd.exe` does not look there either.
- **AppImage.** Every entry inside the image leaves the environment, in whichever variable it
  stands.
- **Ending.** On Windows a job object holds each program from its first moment, and the system ends
  the job with the app. On macOS and Linux each program leads its own session. The app collects a program
  only after everything in its session is gone, so the number of the session cannot go to
  another program. `ps` shows such a program as ended until then.
- **Starting on macOS and Linux.** `posix_spawn` starts the app as a new process, which waits for an
  order from a pipe and becomes the program. The app first tells the guard and the file about the
  process. The process says when it is there, and only then the app gives the order. When the app is gone by then, the pipe closes and nothing
  starts. So no program runs that nobody knows. The order holds the arguments and variables, because
  macOS takes `DYLD_` variables away from a signed app. The number of the process stays the same, and
  the app hears why it failed when it did. This costs the time that the app needs to load, about 10 ms
  on macOS. On Ubuntu 24.04 the release build loads in 3 ms, also from an AppImage. A start takes 6 ms there, and
  the slowest of 200 took 12 ms. 50 questions to Git in a row take 370 ms, and took 330 ms when Linux started
  programs directly (measured on 2026-12-31 on a computer of GitHub). `main` has to begin with `guard::stand_when_asked`, and `Programs::open` refuses to work in
  an app that forgot it. A start gets 30 seconds, because a guard against malware can look at the app for long. After
  that it is `StartError::NoAnswer`, and so is a start for which the computer has no memory, process or open file
  left. The app then says to try again in a moment. A full computer can hold up every start, also one of `/usr/bin/true`, for 50 seconds and more (measured on
  2027-01-01 with a guard against malware). `Programs::start_while` lets the person stop the wait before, and a program
  that had no order by then never runs. The app never copies itself with `fork`. macOS runs code of its own in such a
  copy, and ends it when another thread was just setting up a part of the system, such as a watch on
  files.
- **A moved app on macOS and Linux.** The app keeps its own file open, so it finds itself after a move.
  Linux can also start that file after it was deleted. When it was deleted on macOS, or a version stands
  there that does not know the form of the order, `StartError::AppMoved` says that the app has to be
  started again.
- **When the app is killed.** On macOS and Linux the app starts itself a second time as a
  guard, which ends the programs when the app is gone. A list on disk lets the next start find
  what was left when the guard was gone too. It shows them and ends nothing by itself. A
  process counts as ours only when its number and its start time match. When the guard is
  asked to end, as at a log out, it waits up to 5 seconds for the app to end too, and then
  gives the programs one second.
- **No waiting for each other.** A start, the guard and the disk each work without holding up
  other programs. A start waits at most one second for the guard and one for the disk. The
  guard answers each list, and it is asked again every 5 seconds while programs run. Without an
  answer within a second, `Programs::protection` says that only the next start will find the
  programs. The interface can ask that while it draws. The documentation of `Programs` names
  every call that never waits.
- **Cost.** While programs run, one list of all processes is read every 5 seconds, and it
  serves them all. A program that ended and left a child behind needs a look every 2 seconds.
  Such programs share a list of at most one second old, so together they read at most one each
  second. A list takes about 7 ms on a Mac with 490 processes. While someone waits for programs
  to end, lists are read more often. Nothing is read while nothing runs.
- **Terminal.** `Programs::start_in_terminal` starts a program in a pseudo-terminal, with the same
  checks, environment and end as any other. On macOS and Linux it opens the terminal with `rustix`, and
  asks a program to end with `SIGHUP`, as a terminal does when its window closes. On Windows
  `alacritty_terminal` opens ConPTY. An app that a script started with `&` ignores Ctrl+C, and its
  programs in a terminal do not. On macOS the app keeps the terminal open until the program ended,
  because the system drops words that nobody read within a second. The program sees `TERM=xterm-256color`, and no variable of the
  terminal that Wrensmith itself was started from. Names that begin like a terminal, such as `KITTY_`,
  go by a rule, and a short list has the others. Settings such as `KITTY_CONFIG_DIRECTORY` stay.
- **Closing a terminal on Windows.** Before Windows 11 24H2, closing waits until somebody has read all
  that the program still writes. So one thread closes and another one reads.

What it does not do:

- On macOS and Linux, a process that makes its own session is only known when it is seen
  while its parent lives. A server that puts itself in the background is not found. We know of
  nothing for this on macOS. Linux has two ways, and we chose to use neither:
  - A subreaper (`PR_SET_CHILD_SUBREAPER`) becomes the parent of what its descendants leave
    behind. The guard cannot do it for our programs, because they are children of the app. The
    app itself would then get every such process, also the browser that a tool opened, and could
    not tell which program it came from. It would have to collect them all, beside GPUI Kit,
    which collects its own. And when the app is killed they go to the next
    parent, so the guard still does not know them.
  - A control group holds everything that a program starts. An app of a user may only make one
    through `systemd`, which not every Linux has. It would also end what a tool leaves running
    on purpose for other programs, such as a browser or a build server.

  - A small subreaper of our own above each program would find them, also when the app is killed.
    It would cost one process more for each program, stand between a terminal and its program,
    and have to pass on every signal and the way the program ended. macOS would still have none.

  So all systems with a guard keep the same promise. A program that needs more gets its own
  decision.
- The list on disk can be 5 seconds old, so a process that came after it is not found when
  the app and its guard are both killed.
- A guard or a disk that does not answer holds up a start for a second at most. The program starts
  then all the same, and `Programs::protection` says so.
- On Windows, a program without a window does not hear that it is asked to end. A program in
  the terminal joins its job just after its start there. The app then looks for what it already
  started and puts that into the job too. Only something whose parent is gone by then stays outside. A
  variable cannot be left out there, so it is empty.
- On Windows, an app that is killed between the start of a program in the terminal and that moment can leave
  the program running, when it does not end by itself without its terminal. `alacritty_terminal` starts it, and has no way to name a job for that:
  not in 0.26.0, and not in its source on 2026-12-31. When it gets one, the app uses it.

### A new version of the app

`wrensmith_update` looks for a version, downloads it and tries it, each on a thread of its own
([ADR 0047](adr/0047-downloads-and-updates.md), [ADR 0054](adr/0054-releases-and-updates-the-github-way.md)). The app has one place that hears its state, and every window
draws from it: the button in the bar at the bottom, the window with the changes, and the page in the
settings.

- **Asking.** The app asks GitHub for our releases once a day, from the first window on, when `updates.check` is on. It looks once an
  hour whether a day has passed. "Check for updates…" always asks and always shows the answer.
- **Test versions.** With `updates.test_versions` on, versions such as 0.3.0-beta.1 count too
  ([ADR 0054](adr/0054-releases-and-updates-the-github-way.md#test-versions)). The app asks again when that changes. Turned off, a
  test version that was on offer or ready goes away, and the one that runs stays.
- **Telling.** A new version only puts a button in the bar. The app never opens the window by itself, and a
  check that failed by itself shows nothing.
- **Installing.** The version takes its place as the last step of the end, after the last save and after
  every other program ended. That happens when a person quits or restarts. When the system ends the app, the
  version waits for the next end, because the system gives only seconds.
- **Restarting.** The window first names each game and build that a restart ends. When the new version cannot
  take its place, the old one starts again and says so. The app that ends writes down which projects are open,
  and the next one opens them, with the trust that they had.
- **No window at all.** The app counts starts that showed no window. A start while another one is still
  opening is not counted. After two of them a message of the system offers the page with the downloads, before the app opens anything.

### Days and times

`moments` in the app writes every day and time, with `wrensmith_moment` ([ADR 0051](adr/0051-days-and-times.md)).
Until the system answered, a day has the form of no region. The app asks for the region, the clock, the
calendar and the time zone on a thread of its own: at the start, each minute, and when a window comes to the
front. At the start it first takes what needs no desktop. On GNOME only the clock can change after that. A view that reads a moment is drawn again each minute. What the About window copies keeps 2026-12-30.

### Opening, making and building a project

The [interface guide](interface.md#from-the-first-start-to-a-built-game) describes the screens. [ADR 0038](adr/0038-open-trust-and-create.md)
has the reasons.

- **Looking.** `look_at` in `wrensmith_project` says whether a folder holds a game, which package it
  is, which Bevy it uses and whether that fits. It runs nothing, and says why something does not
  fit. A game with only some crates of Bevy, a copy of Bevy from Git and a version that the files
  do not tell are answers of their own. A look ends after ten seconds, and `look_while` lets the
  app stop it. `Found::Unread` names the `Cargo.toml` of a package that could not be used when no game was found.
  `Look::late`, `TrustQuestion::late` and `TrustEnded::TookTooLong` say that only the time was over. Then
  the app calls nothing missing or broken and keeps an earlier answer. Nothing new starts before a look got to all files
  that name programs. The next look gets twice the time, and the proof keeps the time that was enough. When only the
  look at the files for AI tools was late, the project opens and a note says so (`TrustQuestion::ai_files_late`).
- **Trust.** `TrustQuestion` gathers what the prompt shows: where the project came from, build
  scripts and macros, settings that name programs, files for AI tools and adapters. `LocalCode::runs`
  says yes, no or unknown, so no screen has to guess. `TrustFile`
  remembers the answer in `trust.toml` and gives a `TrustedProject`, unless a settings file cannot be
  read. `Folder::project` of `wrensmith_process` takes that and nothing else. Git needs a
  `TrustedGit`, through `Folder::project_with_git`. That is checked shortly before each command, and Git
  gets told which repository it was, with `GIT_DIR`. In a repository of another user there is no
  `TrustedGit`, and `TrustQuestion::git_refuses` says whose it is and which command allows it. Before the
  first question the app gives `OwnFolders` the files from `files_of_git` and the variable `SUDO_UID`. When
  that fails with `FilesUnknown::NoAnswer`, the app asks again before it uses Git. Both
  proofs hold for the last ten answers about the folder. `TrustedProject::is_the_folder` is a quick look
  whether the folder is still the trusted one, is away, or is another one. A `FolderMark` lets another
  process compare an open folder in the same way. The engine gets one with `OpenProject`, and `ProjectPath`
  then opens, lists and saves each file from the compared folder. With another folder it answers
  `Refusal::NotTheTrustedFolder`, and `FolderAway` when nothing is there. It tells `Event::FolderMissing`
  as soon as one of its threads sees that. The scenes stay open with their edits. The app then asks the
  disk itself. It also looks when a window comes to the front, every two seconds while a build or a game
  runs, and right before the engine gets the folder or a scene of it. `Trusted::folder` in `wrensmith` is
  the only place that gives the engine a folder. When the folder of the game was made anew in the same
  project, as Git can do it, the mark is another one and a new engine starts.
  `TrustFile::give_id` belongs after a saved setting of the project. No screen calls it yet.
- **Recent projects** stand in `recent.toml`, at most 100. Reading the list looks at no folder of a
  project, so a network drive that does not answer holds nothing up. Each project then says by
  itself whether it is there, gone, or on a disk that is not connected.
- **New projects** come from the templates in `crates/wrensmith_project/templates`. Each has a
  `template.toml` and a folder `files`, and `every` has what all of them get. In the files,
  `{{name}}`, `{{crate}}`, `{{bevy}}`, `{{rust}}`, `{{loader}}` and `{{title}}` are filled in. The title is the
  name of the game as people read it, and is also there as a text of Rust and of TOML. The game starts in
  `src/lib.rs`, which a phone can start too, and `src/main.rs` only calls it. Each starts with the scene
  `assets/scenes/first.bsn`. The title and picture of a template are texts
  and pictures of the app, found by the name of its folder.
- **The check of the computer** looks for Rust, the linker and libraries of the system, and Git. It
  runs in a folder of the app, so no project has a say. On macOS it asks `xcode-select` first,
  because every other tool in `/usr/bin` opens a window when the tools of Apple are missing.
- **A build** runs in threads of its own. It keeps the newest progress, at most 1,000 messages and the
  last 64 KiB of Cargo's words, so nobody has to listen for it to go on. It ends as built, stopped,
  failed or not started. A failure says whether it was the code, the linker, the network, a full disk, a
  missing toolchain, linker or library, or something else.

In the app, `tools` has the one `Programs` and the files of Git, `computer` the check, `home` the
start screen, `opening` the way from a folder to a window, and `project` one open project with its
build. `projects` holds what they share: the list, and which project has which window. Reading,
looking and building run in the background. An `opening` is one at a time, and a second one waits.
A `Project` belongs to its window, so its build ends with it. `project::Project` keeps the proof of
trust, and a build asks for a new one each time.

What it does not do: it gives no time that is left, because Cargo tells none and the parts take from
milliseconds to minutes. It does not tell where a project without Git was downloaded from.

### Git

The part without a window is built, in `wrensmith_git`. The screens are not.
[ADR 0035](adr/0035-git-in-the-app.md) has the reasons.

- **`GitProgram::open`** finds the Git of the computer, once for the app. `NoGit` says what is missing and
  how to get it. `look_at` and `copy` get a project from an `Address`. The new folder is a stranger, so
  the app asks for trust as for any other one.
- **`GitProgram::repository`** takes a `TrustedGit` and gives a `Repository`, which does everything else:
  `state`, `changes`, `commit`, `branches`, `switch`, `fetch`, `pull`, `push`, `throw_away`.
- **`Watch`** hears the progress and the questions of a command, and stops it. After two seconds without a
  start it hears `News::StartsSlowly`. Show that the app waits, with a way to stop. When Git is there and
  gives no answer, `GitProgram::open` returns `NoGit::NoAnswer`. Offer to try it again, never to install Git.
  `NoGit::NotStarted` has the reason why the system did not start it. A step that writes files goes to its end, because stopping it would leave half of each side.
- **Questions.** Git and SSH start the app again to ask for a password, a passphrase or a new server
  (`GIT_ASKPASS`, `SSH_ASKPASS`). The second program sends the question through a private channel and
  prints the answer. So `main` calls `ask::answer_for_git` right after `guard::stand_when_asked`, before
  anything else. `GitProgram::open` wants the `Ready` that it gives back. The screen gets a `Question` and
  answers it. Dropping it says no. No answer is stored.
- **`GitError`** holds a `Problem`, what helps (`NextStep`) and the full words of Git without a sign-in in
  them.
- **Choosing lines.** `ChosenLines` has the ticks for the parts and lines of one file. A commit is made
  in a private copy of the index, so what somebody put into the index with another tool stays there.
- **Throwing away** has two steps. `to_throw_away` names every file that goes, for the question, and
  `throw_away` takes that answer. A file that nobody was asked about stops it.
- **Leaving** a merge, a rebase and the like is the same with `to_leave` and `leave`. `ToLeave` names the files,
  and the commits that no branch has afterwards. `Leaving::KeepWhatIsDone` is there for copied and undone
  commits and for patches: the commits that are done stay, and only the present one goes. `leave` returns
  commits that another program made in the last moment. Show them, and offer a branch for them.
- **Going on.** `State::going_on` says what Git is in the middle of, also between two of several picked
  commits (`GoingOn::MoreToCome`). `go_on` ends it or shows the next conflict, and `skip` passes over one
  commit. Ask before with `to_skip`, which names that commit and the files. When Git was ended in the middle of
  a step that its list names, and nothing came since, `go_on` makes that one first.
  - With `Problem::IsItDone` nobody knows whether the step is done. The state has that question too, as
    `unsure`. Show what the step does, its files and the commits `since` then, and give the answer of the
    person to `go_on_after`.
  - `OpenStep::waiting` has files when these changes can be the step. Show them. With the answer `StepIs::Done`
    they become its commit, with its author and message. With `StepIs::Missing` the person first makes a commit of
    them or throws them away.
  - With `Problem::HasChanges`, changes are there that belong to no step. The person makes a commit of them with
    `commit`, or throws them away. After that `go_on` asks about the step. While a step of a rebase waits for its
    commit, `commit` answers with `Problem::GoingOn`, and `go_on` makes it.
  - With `Problem::StepsAreLost` no list has a step any more. The state has it as `lost`. Show both lists, and
    `stood_there` as what the list had when the rebase began. Offer `leave` first, and `go_on_without`.
  - `WentOn::ToTheEnd` names the commits that have no copy, with the reason when a list says it. Show them,
    and offer a branch for them. Before Git ends a solved step of a rebase, the app writes the files of its commit
    into the folder of the rebase. So the end also names a step that a terminal took away in that moment. With
    `WentOn::Waits` the rebase stopped at `break` or `edit`, as the list says.
  - Only a bisect goes on in a terminal.
- **A commit beside a copied one.** Git would take it for the end of that one. So the app lets Git forget the copied
  commit for that moment, with its number and message in `wrensmith-picked` in the folder of Git. When the app is
  ended there, the next look at the state brings it back. While another Git runs, that takes up to a minute.
- **A program that commits all the time** can always come first. After three tries in a row `commit` answers with
  `Problem::OthersKeepCommitting`. Say that something commits there and has to stop first.
- **Marks of a conflict** (`<<<<<<<`) in a file give `Problem::HasMarks`. Ask, and set `marks_can_stay` after
  a yes.
- **Locks.** After `Problem::Locked`, ask `Repository::locks`. Show each file with its age. With
  `HeldBy::Nobody` offer `remove_lock`, and say that no Git on another computer may work in the folder. With
  `HeldBy::Git` or `HeldBy::NotKnown` the person waits, or ends that program. Nothing is removed without a yes.
  With `HeldBy::Git` the app only knows that a Git with that number runs, and not that it is the same one. So it
  says that the lock may still be in use.
  With `Problem::KeptElsewhere` a lock that has to stay could not go back. Show the folder that has it.
- **The end of the app.** Call `GitProgram::end` in the background when the person quits. It stops what only
  reads or talks to a server, and waits for a switch, a merge or throwing away.
- **After a crash** `State::left_behind` names a folder in the project with files that were on their way
  out. Tell the person, show the folder, and offer `put_back`. It moves files to free places only. What does
  not fit stays in the folder, and the state names it until the person deletes it. Git, a commit and the
  checkpoints pass over the folder. The app remembers its folders in `thrown-away` in its data. With
  `LeftState::NotKnown` it has no such note. Show the folder then, without the offer.
- **The proof** for both is an `InCheckpoint`. Implement it for a type that only the function
  that records a checkpoint makes. It has to say no for each file in `Checkpoints::left_out`, and to compare
  the content with `Checkpoints::file`.
- **`tidy`** belongs in the background after a fetch or a commit. Git does not clean up by itself in our
  commands.

Reading never writes to the index. Everything waits for Git, so it runs in the background, and two commands
that change a repository must not run at the same time.

### Game process

The game is the project's own Cargo binary, started as a child process. A
crash ends the game and leaves the editor running. The engine builds and
starts it, shows its frames and reads its live values.

### Blender bridge

The first form watches saved `.blend` files and exports them with Blender in
background mode. The export goes to a temporary file that replaces the old
`.glb` when it is complete. AI-driven modelling comes later through a separate
Blender add-on ([ADR 0006](adr/0006-blender-as-a-separate-process.md)).

### Tasks and proof

A task joins a goal, an AI session, the checkpoint before it and the proof after it. The person gives the goal in the
prompt of the AI tool, and the app has no text field of its own for an AI ([ADR 0057](adr/0057-places-at-the-left.md)).
The app gathers proof itself where it can: it runs the build and tests, takes the
pictures and lists the changes. A statement by the agent is kept apart from what the
app measured. Tasks are stored under `.wrensmith/`.

### Checkpoints

The part without a window is built, in `wrensmith_checkpoint`. The screens and the call before an AI
session are not. [ADR 0007](adr/0007-git-checkpoints.md) has the reasons.

A checkpoint is the state of every file of a project that belongs in it. It lies in
`checkpoints` in the data folder of the app. No program starts for it, neither Git nor one that the
project names, and the repository of the project is never written to.

- **`Stores::open`** finds the checkpoints of a project, also after its folder moved. With `Choose` it found
  some that only possibly belong to it. Show them, and answer with `Stores::choose`. `unread` names the
  stores that are damaged. One of them can be the store of a project that seems to have no checkpoint.
- **`Stores::list`** has every store, with the place of its project, the number of checkpoints and the date of
  the last one. A project without a checkpoint needs a way to it, for the case that the app does not know it
  again. Answer with `Choice::ByHand`. Say before that this project gets a copy of the checkpoints, that the
  first store stays as it is for its own project, and that the user can delete it in this list. `InUse::Unknown`
  means that its disk is away or says too little, so say that before you offer to delete it. `unread` names
  the stores that nobody can read. `StoreError::Taken` means that the list is old, so load it again.
- **`Checkpoints::record`** keeps the present state, and names earlier checkpoints that are damaged.
  `left_out` says what is not in it and why, and `would_leave_out` says that before the first one.
- **`changes_since`** lists what is new, changed, gone or moved. `file` gives the earlier contents, to show
  both sides.
- **`restore`** records the present state and then brings the earlier one back. `Restored` names what stayed
  as it is, and `given_back` where a text went that a program wrote during a crash. `NoRights` and `InUse`
  name what is in the way, and nothing has changed then.
- **`restore_without_damaged`** is the offer after `Damaged`, which names the files that the store has lost.
  `finish_without_damaged` is the same for a restore that stopped. `NoList` says that a checkpoint has lost
  its first list, so nothing of it can come back.
- **`check`** reads the whole store and returns the damaged checkpoints. Call it when nothing else happens.
  Stopping it forgets nothing that it found.
- **`unfinished`** belongs at the start, before anything reads the project. A restore that stopped in the
  middle goes on or back with `finish`. `began_in` names the folder in which it began, when that is another one
  than now. The project moved then, or got the checkpoints of another one. The question names it, and says that
  both answers replace files in this project.
- **`fetch_from_disks`** belongs after that, whenever a disk comes back, and right after a `finish` that names
  a disk in `not_connected`, because that one can be there by now. `Restored::not_connected` names
  the disks that were away when a restore looked for them, and `not_found` our folders that are nowhere in
  the project. A text that somebody wrote there comes back with this. `waits_for` lists what is still missing,
  and `stop_waiting` gives it up. Only the user may ask for that.
- **`recover`** is the offer after `DamagedNote`, from any call. The question says that a restore stopped, that
  nobody can finish it, and that the project can be a mix of two states. The answer names the texts that got
  a place in the project, and in `stays` each folder in which something is left or can be. `WhyStays` has the
  reason, such as `Closed` for one that nobody could look into or take a text out of. Offer it again when `left_out` names a folder
  of ours.
- **`GivenBack`** says where a text stands again, and `is_there` whether it still does. Without that and without
  a `checkpoint` somebody deleted or changed it in the meantime, so say that it is gone.
- **`ProjectMoved` and `Taken`** can come from every call. Another folder stands in the place of the project,
  or its checkpoints went to another one. Open the project again.
- **`clean_up`** belongs after a new checkpoint. `keep` and `release` say who still needs one.

Everything reads files, so it runs in the background. A `Work` gets the progress and can stop it, except
while the files of a restore get their names.

## The main loop

```mermaid
sequenceDiagram
  actor You
  participant CLI as Vendor CLI
  participant W as Wrensmith
  participant G as Game
  You->>W: Start an AI session
  W->>W: Record a checkpoint
  W->>CLI: Start in the terminal
  You->>CLI: "Make running cost more energy"
  CLI->>CLI: Edit Rust files
  CLI->>W: Play
  W->>W: cargo build
  alt The build fails
    W-->>CLI: Compiler errors
    CLI->>CLI: Correct the code
  else The build succeeds
    W->>G: Start
    CLI->>W: Screenshot and output
    W-->>CLI: Image and log lines
  end
  CLI-->>You: Result
  You->>W: Keep it, or restore the checkpoint
```

## Planned crates

| Crate | Holds | Depends on Bevy |
| --- | --- | --- |
| `wrensmith` | The GPUI shell: window, panels and theme | No |
| `wrensmith_engine` | The engine process | Yes |
| `wrensmith_process` | Finding, starting, watching and ending every other program | No |
| `wrensmith_windows` | Our own calls to Windows: programs in the terminal hear Ctrl+C, a program is in its job from the start, the regional format of the person, and the contrast and text size of the system. Our only `unsafe` code | No |
| `wrensmith_moment` | Days and times in the language of the app, with the region, clock and calendar of the person | No |
| `wrensmith_test_disks` | Real disks of other kinds for tests. No part of the app uses it | No |
| `wrensmith_link` | Messages and pictures between shell and engine | No |
| `wrensmith_place` | Project paths, files that are opened only in the folder that the person trusted, the folders of the app, and texts from a project that are safe to show. The engine needs it in a game too | No |
| `wrensmith_project` | Safe saving, [settings](settings.md), window places, layouts of panels, trust, recent projects and templates | No |
| `wrensmith_git` | The state, commits, branches and servers of a repository | No |
| `wrensmith_game` | The engine inside a game, so that its own components and plugins show in the view. Nothing starts a game that way yet | Yes |
| `wrensmith_loader` | The scenes of a game, as Bevy assets. A game uses it, and the engine makes its values with it | Yes |
| `wrensmith_bsn` | Reading `.bsn`, with limits and the line of each mistake. For the editor and for games | No |
| `wrensmith_scene` | Scenes as documents, commands, undo, recovery and files that changed outside | No |
| `wrensmith_desk` | The open scenes in the app: commands, undo, saving, recovery, and the copy in the engine | No |
| `wrensmith_build` | The check of the computer, a new Git repository, the build of a game and running it in its own window | No |
| `wrensmith_desktop` | Logs, crash reports, noticing a crash, and one app at a time | No |
| `wrensmith_update` | A new version of the app: what GitHub says about it, the download, one start to try it, and the swap when the app ends | No |
| `wrensmith_terminal` | The terminal: its screen, its keys and its panel | No |
| `wrensmith_ui_open` | Opening a web page or a folder outside of the app | No |
| `wrensmith_agents` | CLI adapters and MCP file edits | No |
| `wrensmith_lsp` | The connection to `rust-analyzer` | No |
| `wrensmith_task` | Tasks, their states and their proof | No |
| `wrensmith_checkpoint` | Recording a project, comparing it and bringing it back | No |
| `wrensmith_blender` | Finding, starting and exporting from Blender | No |
| `wrensmith_mcp` | The MCP server and its tools | No |

The crates without Bevy or GPUI compile fast and are tested without a window. The
[engineering guide](engineering.md) shows which crate may use which.

## Files in a project

| Path | Holds | In Git |
| --- | --- | --- |
| `src/`, `Cargo.toml` | The game. It starts in `src/lib.rs`, and `src/main.rs` calls that (planned, [ADR 0052](adr/0052-games-for-web-and-phones.md)) | Yes |
| `platforms/android`, `platforms/ios` | Settings for phones, when the game is made for them (planned) | Yes |
| `assets/*.bsn` | Scenes as text | Yes |
| `art/*.blend` | Blender sources | Yes, Git LFS advised |
| `assets/models/*.glb` | Exported models | Yes, Git LFS advised |
| `wrensmith.toml` | The id of the project and shared settings | Yes |
| `wrensmith-adapters/*.toml` | Adapters for AI tools that the project brings | Yes |
| `.wrensmith/` | Local state and build output | No |

Assets are referred to by path, as Bevy does, without id files beside them
([ADR 0021](adr/0021-project-data.md)).

## Versions

One Wrensmith release line supports one Bevy minor version. The first line
targets Bevy 0.20. The version of a project is the one in its `Cargo.lock`, or the
wish in `Cargo.toml` before the first build. It stands nowhere else, so it cannot be wrong.
Wrensmith explains a version that does not fit. A check compares our list of parts with each new Bevy, and rules move a project
along ([ADR 0036](adr/0036-follow-bevy.md)).
