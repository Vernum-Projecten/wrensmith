<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Roadmap

Wrensmith grows in eighteen small releases up to 1.0.0. Each one adds one thing that you can do, and
works on Windows, macOS and Linux. The order puts the largest risks first, and nothing comes before
what it needs ([ADR 0045](adr/0045-many-small-releases.md)).

[0.1.0](https://github.com/Vernum-Projecten/wrensmith/releases/tag/v0.1.0) came out on 1 January 2027, and you can
[install it](guide/install.md). 0.2.0 is being built now: first the inspector and clearer messages, then working in a
scene by hand, then adding every part of Bevy and a sky, and last the small gaps. A test version, 0.2.0-alpha.1, comes
after the work by hand, and the guide "Your first scene" comes with 0.2.0.

| Release | What you can do with it |
| --- | --- |
| 0.1.0 | Open a project and see its scenes, in an app with menus, movable panels, settings and updates |
| 0.2.0 | Build a scene by hand: place, change and undo things, and save them safely. The download for Windows has a signature |
| 0.3.0 | Play your game, change its code and use your assets, also with the official examples of Bevy |
| 0.4.0 | Never lose work, with Git and checkpoints in the app |
| 0.5.0 | Give your own AI tool a task in the editor, and check its proof |
| 0.6.0 | Use add-ons of the community, physics, controls and a character that walks, and move to a new Bevy |
| 0.7.0 | Make 2D games with pictures, tiles and frames, and start from templates |
| 0.8.0 | Use your own models from Blender, and set materials, light and sky |
| 0.9.0 | Make the menus, languages, saved games and data of a game |
| 0.10.0 | Make animation, sound and effects |
| 0.11.0 | Make large worlds with terrain, simple blocks, paths, characters that decide, and cutscenes |
| 0.12.0 | Make a finished game that others can download |
| 0.13.0 | Play your game in the browser, and share it on a website |
| 0.14.0 | Play your game on an Android phone, and get it ready for the store |
| 0.15.0 | Play your game on an iPhone or iPad, and get it ready for the store |
| 0.16.0 | Work together, with history, pull requests, merging and several agents |
| 0.17.0 | Use it on computers with ARM, and learn it with a guide and a tour |
| 1.0.0 | Trust it: everything above is tested and stays compatible |
| 1.1.0 | Take first steps with headsets (XR) |

The releases for phones depend on tests with real devices, in 0.7.0 for Android and in 0.12.0 for iPhone. When these find
faults of Bevy that we cannot avoid, such a release moves behind 1.0.0
([ADR 0052](adr/0052-games-for-web-and-phones.md)).

The bar with the places ([ADR 0057](adr/0057-places-at-the-left.md)) grows with them:

| Release | What comes into the window |
| --- | --- |
| 0.3.0 | The bar with Scene and Code. Home and the project at the top left, and the icons of the panels |
| 0.4.0 | Git as a place, and the branch at the top left |
| 0.5.0 | The agent at the right edge as the real terminal of your AI tool, with the line that says what goes along with your prompt, and the terminal at the bottom |
| 0.6.0 | Export… at the top right, for your own system |
| 0.7.0 | Animation, first for frames of pictures |
| 0.8.0 | Materials |
| 0.9.0 | Menus |
| 0.10.0 | Effects and Sound, and skeletons in Animation |
| 0.11.0 | Cutscenes in Animation |

The [milestones](https://github.com/Vernum-Projecten/wrensmith/milestones) hold the issues of each
release. Releases stand together in phases, and a phase ends when its proof is shown on all three
systems.

## Phase 0: spikes

A spike is a small test program that answers one hard question before we build on the
answer. Its code is thrown away. What we learn goes into the related decision, which is
then accepted or replaced.

| Id | Question | Passes when | Decides |
| --- | --- | --- | --- |
| S1 | Can a running Bevy game live inside a GPUI window, where you select, move and change things? | On all three systems the game shows at 60 frames per second and takes input. Selecting a character shows its values, moving it with handles works, and changing a value works at once. The delay is measured. | ADR 0010, ADR 0012 |
| S2 | Can a terminal panel in GPUI run the vendor CLIs well? | Colours, resize, paste, Unicode, input methods and links work, first in Claude Code and later in Codex and Antigravity. Another tool can be added with a text file. | ADR 0003, ADR 0010 |
| S3 | Can an agent finish a game task and prove it? | Each CLI works through goals of growing difficulty with our MCP tools. The app's own checks are compared with what the agent claims. | ADR 0005, ADR 0017 |

**Result on 29 December 2026:** all three questions are answered with yes on macOS, with Claude
Code. The [checks on Windows and Linux](https://github.com/Vernum-Projecten/wrensmith/issues/83) and [with
the other AI tools](https://github.com/Vernum-Projecten/wrensmith/issues/84) moved to phase 1, because they
need computers and accounts that were not there. The numbers are in the decision records.
Version 0.1.0 has the separate engine process
([ADR 0012](adr/0012-process-protocol.md)).

If S1 fails on another system, the fallback is one Bevy app with a Wrensmith
theme. If S2
fails, Wrensmith opens the user's own terminal app with the project prepared.

## Phase 1: the first working editor

Releases 0.1.0 to 0.5.0. Five small spikes belong here or just after it. S4 checks early that a
notarized build opens on a clean Mac (ADR 0008). S6 checks how Rust code can change while the game
runs, and how long each way takes (ADR 0025). S8 checks before the 2D view is built that a 2D
scene can be edited in our window (ADR 0034). Another one decides how the code of a game and its
add-ons reach the editor (ADR 0023). S5 checks in release 0.8.0 that saving in Blender updates the
scene (ADR 0006).

**Proof:** the example game is built in Wrensmith, with plants and moving characters. Part of it is
made by hand and part by an agent.

## Phase 2: everything a game needs

Releases 0.6.0 to 0.11.0. The libraries for controls, sound, effects, paths and saved games are
tried together first (ADR 0022), and so is the way in which languages work.

**Proof:** two people outside the project each make a small game of their own, with their own
models, and say what they missed.

## Phase 3: share and work together

Releases 0.12.0 to 0.16.0.

**Proof:** someone without Rust starts a game that was made with Wrensmith, on each system, in a
browser and on a phone. Two people work on one game, and no work is lost.

## Phase 4: the stable release

Releases 0.17.0 and 1.0.0. Signing for Windows is planned for 0.2.0, with a test on a clean computer
(S7). A user guide and a template gallery belong to it too.

**Proof:** someone outside the project goes from download to a changed, running game in under 30
minutes, excluding the first Bevy compile. Each "Must" requirement has a passing test or a written
manual check.

## Largest risks

| Risk | Response |
| --- | --- |
| The official Bevy editor arrives. | Our strength is the AI loop, Blender and the interface. Adopt Bevy's scene format and shared parts. |
| Building our own engine side takes longer than expected. | Reuse small libraries, and follow the order of the requirements. |
| Bevy releases break code. | One release line per Bevy minor version. |
| A vendor changes its CLI or terms. | Small adapters, three vendors, and a documented review before each release. |
| Agents claim success for work that is wrong. | The app measures proof itself, and a person plays before accepting. |
| Agent apps change fast. | Keep the vendor side behind small adapters. Put the effort into what is special about games. |
| A full editor is a lot of work. | Build one panel at a time, each useful in the example game, and use what Bevy already has. |
| Without a game of our own we miss what hurts. | Find testers from phase 2 on, and let them make their own games. |
| A library we chose stops following Bevy. | One boundary per area ([ADR 0022](adr/0022-game-libraries.md)), and a game opens without it. |
| New phones draw a game wrong, and only Bevy or the maker of a driver can repair it. | Real phones are tried before the plan depends on them, and 1.0.0 does not wait for phones. |
| The stores for phones change their rules each year. | The app checks the rules before a build, and offers a change to the project. |
| The project grows into an engine. | The non-goals, and the list of what is left out in the [comparison](comparison.md). |
