<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Architecture decision records

Each record holds one decision, its reasons and its price. An accepted record is
not rewritten. A later record replaces it and both link to each other.

- **Accepted:** the project follows it.
- **Proposed:** the preferred choice, waiting for the proof named in the record.

| Record | Decision | Status |
| --- | --- | --- |
| [0001](0001-scope.md) | A workspace around Bevy, with no new engine | Accepted |
| [0002](0002-build-on-jackdaw.md) | Build the engine process on Jackdaw | Replaced by 0013 |
| [0003](0003-run-vendor-clis.md) | Run the vendors' own CLIs in a terminal | Accepted |
| [0004](0004-no-credentials.md) | Never handle AI credentials | Accepted |
| [0005](0005-mcp-for-project-tools.md) | Offer project tools over MCP | Accepted |
| [0006](0006-blender-as-a-separate-process.md) | Keep Blender a separate program | Proposed, S5 |
| [0007](0007-git-checkpoints.md) | Store checkpoints outside the project, without Git | Accepted |
| [0008](0008-platforms-and-signing.md) | Signed releases. The order of systems is replaced by 0027 | Proposed, S4 |
| [0009](0009-licence.md) | MIT licence | Replaced by 0015 |
| [0010](0010-gpui-shell.md) | GPUI interface, with Bevy in its own process | Accepted |
| [0011](0011-engineering-standards.md) | Strict engineering standards from the first line | Accepted |
| [0012](0012-process-protocol.md) | A versioned protocol between processes | Accepted |
| [0013](0013-own-engine.md) | Our own engine process, with Jackdaw libraries as parts | Accepted |
| [0014](0014-reuse.md) | Reuse proven open source code, with its origin recorded | Accepted |
| [0015](0015-dual-licence.md) | MIT or Apache-2.0, at your choice | Accepted |
| [0016](0016-agent-first.md) | Agent first, with hands-on control beside it | Replaced by 0017 |
| [0017](0017-full-editor.md) | A full game editor with the agent inside | Accepted |
| [0018](0018-code-editor.md) | A small code editor inside Wrensmith | Accepted |
| [0019](0019-complete-product.md) | A complete editor for other people's games | Accepted |
| [0020](0020-commands-and-undo.md) | Every edit is a command | Proposed, phase 1 |
| [0021](0021-project-data.md) | Plain Bevy files, without hidden ids | Proposed, phase 1 |
| [0022](0022-game-libraries.md) | Chosen libraries for physics, controls and more | Proposed, one test each |
| [0023](0023-extending.md) | Extending without foreign code in the app | Proposed, phase 1 |
| [0024](0024-bevy-first.md) | Use what Bevy already has first | Accepted |
| [0025](0025-hot-reload.md) | Changes reach the running game as fast as they can | Proposed, S6 |
| [0026](0026-working-together.md) | Working together through Git first, live sessions later | Accepted |
| [0027](0027-three-systems.md) | Windows, macOS and Linux are equal | Accepted |
| [0028](0028-domain-and-app-id.md) | wrensmith.eu, and one app id everywhere | Accepted |
| [0029](0029-fast-checks.md) | Checks on a pull request stay under ten minutes | Accepted |
| [0030](0030-updates.md) | Updates through GitHub Releases, checked with our own key | Replaced by 0047 |
| [0031](0031-interface-by-capability.md) | The interface is grouped by capability | Accepted |
| [0032](0032-fixed-from-the-first-release.md) | Names, folders and formats that are fixed from the first release | Accepted |
| [0033](0033-open-what-you-change.md) | You open the thing that you want to change | Accepted |
| [0034](0034-2d-and-3d.md) | One project can hold 2D and 3D, and each scene is one of them | Proposed, S8 |
| [0035](0035-git-in-the-app.md) | Git is a full part of the app, and runs the Git of the computer | Accepted |
| [0036](0036-follow-bevy.md) | Keep a list of what Bevy has, and move projects along with rules | Accepted |
| [0037](0037-pictures-without-shared-memory.md) | Pictures go over a socket of their own, and messages are MessagePack | Accepted |
| [0038](0038-open-trust-and-create.md) | How a project is looked at, trusted, made and built | Accepted |
| [0039](0039-scene-files.md) | Scenes are `.bsn` files | Accepted |
| [0040](0040-directx-compiler.md) | We build the compiler for DirectX 12 ourselves, and it lies beside the engine | Accepted |
| [0041](0041-no-jackdaw.md) | No parts of another editor in our engine | Accepted |
| [0042](0042-scene-document.md) | A scene is a document that keeps every byte, and a thing has a number in memory | Accepted |
| [0043](0043-terminal.md) | What the terminal lets a program do | Accepted |
| [0044](0044-one-crate-with-unsafe.md) | One small crate calls Windows | Accepted |
| [0045](0045-many-small-releases.md) | Many small releases up to a stable 1.0.0 | Accepted |
| [0046](0046-engine-with-the-game.md) | A game shows itself in the editor, with our engine behind a feature | Accepted |
| [0047](0047-downloads-and-updates.md) | How downloads are made, and how an update takes their place | Accepted, in part replaced by 0054 |
| [0048](0048-scenes-in-the-app.md) | The app holds the open scenes, and the engine follows | Accepted |
| [0049](0049-scenes-in-games.md) | A game reads its scenes with a small library of ours, until Bevy can | Accepted |
| [0050](0050-parts-without-a-clear-licence.md) | Parts without a clear licence stay, and the page with the licences names them | Accepted |
| [0051](0051-days-and-times.md) | The system says how a day is written, and the app says in which language | Accepted |
| [0052](0052-games-for-web-and-phones.md) | Games for the browser and for phones, with the tools of each platform | Accepted |
| [0053](0053-wrensmith-on-arm.md) | Wrensmith on ARM: Apple Silicon now, Windows and Linux with 0.17.0 | Accepted |
| [0054](0054-releases-and-updates-the-github-way.md) | The app asks GitHub for new versions, and one workflow makes a release | Accepted |
| [0055](0055-look-of-the-system.md) | The look follows the system, and says where the system does not tell | Accepted |
| [0056](0056-parts-in-place-of-bevy.md) | Parts of our own for the ones that Bevy cannot read | Accepted |
| [0057](0057-places-at-the-left.md) | Each kind of work has its own place, in a bar at the left | Accepted |
| [0058](0058-no-old-versions-before-stable.md) | Before 1.0.0 nothing reads what an older version wrote | Accepted |
| [0059](0059-joining-a-scene-and-its-file.md) | A scene and its file are joined by things and values | Accepted |
| [0060](0060-settings-of-a-scene.md) | The settings of a scene stand in its file, and go with it | Accepted |
| [0061](0061-small-pictures-from-a-second-engine.md) | Small pictures of files come from a second engine | Accepted |
| [0062](0062-lists-of-values-in-a-scene.md) | A list of values stands in a scene as a type of our library | Accepted |

A new record copies the headings of an existing one and takes the next number.
