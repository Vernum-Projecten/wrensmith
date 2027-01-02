<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Engineering guide

How Wrensmith is built so that it stays correct and easy to change for years.
This page explains the choices. The rules under `.claude/rules/` hold the detail
that people and AI follow while coding.

## Principles

1. **The user's work comes first.** No crash, update or AI session may lose it.
2. **Files are the truth.** A project is ordinary Rust, text scenes and Git. The
   app keeps no hidden state that a project needs.
3. **Parts fail alone.** The shell, engine, game, Blender and AI CLIs are separate
   processes. Each one can stop without taking the others down.
4. **Dependencies point one way.** Domain code knows nothing about GPUI or Bevy.
5. **Every edit is a command.** The mouse, a menu and an agent use the same one, and
   each can be undone ([ADR 0020](adr/0020-commands-and-undo.md)).
6. **Unknown is a state.** A value that could not be read is shown as unknown. It
   never becomes a zero, an empty list or a success.
7. **A rule has a check.** A lint, test or script enforces it wherever a tool can.
8. **Small and finished beats large and started.** Each change compiles, is
   tested and is usable.
9. **Lean and clean, without workarounds.** Solve a problem where it belongs. When Bevy, GPUI or
   Rust misses something, build it properly in a crate of ours or wait for it. Take out what nothing
   uses.
10. **A game holds only its own code.** We copy no helper code into the project of a person. What a
   game needs from us is a library of Wrensmith.

## Structure

```mermaid
flowchart LR
  APP["wrensmith<br/>GPUI shell"]
  TERM["wrensmith_terminal"]
  OPEN["wrensmith_ui_open"]
  ENG["wrensmith_engine<br/>Bevy"]
  MCP["wrensmith_mcp"]
  AG["wrensmith_agents"]
  CHK["wrensmith_checkpoint"]
  TASK["wrensmith_task"]
  BL["wrensmith_blender"]
  LINK["wrensmith_link"]
  LSP["wrensmith_lsp"]
  DESK["wrensmith_desktop"]
  UPD["wrensmith_update"]
  PRJ["wrensmith_project"]
  PLA["wrensmith_place"]
  PROC["wrensmith_process"]
  CON["wrensmith_windows"]
  MOM["wrensmith_moment"]
  BUILD["wrensmith_build"]
  GIT["wrensmith_git"]
  SCENE["wrensmith_scene"]
  BSN["wrensmith_bsn"]
  LOAD["wrensmith_loader"]
  GAME["wrensmith_game"]
  ROOM["wrensmith_desk"]
  APP --> TERM
  TERM --> OPEN
  APP --> AG
  APP --> TASK
  TASK --> CHK
  APP --> BL
  APP --> LSP
  APP --> DESK
  DESK --> CON
  APP --> UPD
  UPD --> PROC
  PRJ --> PLA
  DESK --> LINK
  DESK --> PRJ
  LINK --> PLA
  ENG --> LINK
  ENG --> SCENE
  APP --> ROOM
  ROOM --> LINK
  ROOM --> SCENE
  SCENE --> BSN
  ENG --> LOAD
  GAME --> ENG
  LOAD --> BSN
  SCENE --> PLA
  SCENE -->|saving| PRJ
  MCP --> LINK
  CHK --> PRJ
  PROC --> PRJ
  PROC --> CON
  APP --> MOM
  MOM --> CON
  BUILD --> PROC
  APP --> GIT
  GIT --> BUILD
  GIT --> LINK
  TERM --> PROC
  AG --> PROC
  LSP --> PROC
  BL --> PROC
  TASK --> PROC
```

An arrow that follows from two others is left out. So `wrensmith` uses `wrensmith_project` too, and the drawing
shows that only by the crates between them.

- Only `wrensmith`, `wrensmith_terminal` and the feature crates `wrensmith_ui_*` use GPUI.
  Only `wrensmith_engine`, `wrensmith_game` and `wrensmith_loader` use Bevy. The two sides never depend on each other.
- `wrensmith_place` holds the paths of a project, the mark of the folder that the person trusted, where the
  app keeps its files, and how a text of a project is safe to show. It uses none of our crates and stays
  small, because the engine becomes a part of a game. The engine, the link and the scenes use only this
  one, and the other crates take it from `wrensmith_project`.
- `wrensmith_scene` writes files only with its feature `saving`, and only the app turns that on.
- `wrensmith_project` holds the shared types: settings, the supported
  version of Bevy, trust and templates. Every file of the user is saved through its one safe
  function. It starts no program.
- `wrensmith_build` uses the user's own Rust: the check of the computer, a new Git repository
  and the build of a game. A function that runs something in a project takes a
  `TrustedProject`, which only an answer of the user gives.
- `wrensmith_checkpoint` reads and writes the files of a project by itself and starts no program, so it
  does not use `wrensmith_process`.
- `wrensmith_git` works with the repository of a project, through the Git of the computer. Nothing else
  runs Git over the files of a project, because each command needs the care of
  [ADR 0035](adr/0035-git-in-the-app.md).
- `wrensmith_loader` reads the scenes in a game, and makes values of Bevy from their text for the engine too. It
  goes into the games of other people, so it uses only `wrensmith_bsn` of our crates, and only the parts of
  Bevy for assets and scenes ([ADR 0049](adr/0049-scenes-in-games.md)).
- `wrensmith_game` is the engine inside a game, with one function, `view`. A game has it behind a feature, and never
  in the program that it gives to others ([ADR 0046](adr/0046-engine-with-the-game.md)).
- `wrensmith_scene` holds scenes, every edit of them and undo. `wrensmith_bsn` reads the text of a
  scene. A game uses that one too, so it stays small and uses none of our crates
  ([ADR 0042](adr/0042-scene-document.md)).
- `wrensmith_desk` holds the scenes that are open, in the app and on a thread of its own: commands, undo, saving,
  the watch of the files and recovery. The engine never uses it, and follows a copy
  ([ADR 0048](adr/0048-scenes-in-the-app.md)).
- `wrensmith_desktop` holds what the app needs as a program: logs, crash reports and the
  hand-over from a second start.
- `wrensmith_update` finds a new version, checks it and puts it in place
  ([ADR 0047](adr/0047-downloads-and-updates.md)).
- `wrensmith_process` starts every other program. Nothing else may, and a lint in
  `clippy.toml` checks it. A test, an example or a build script takes an exception with
  `#[expect(clippy::disallowed_types, reason = "...")]`. A tool of our own outside the
  workspace, such as `tools/bevy-values`, may start Cargo itself, because it is not part of
  the app. What it starts ends with the app. So these few go another way, because they have to stay:
  - The installer of an update on Windows, with `run_after_this` in `wrensmith_process` itself.
  - The app itself after an update on macOS and Linux, with `restart` of GPUI in `process::restart`.
  - A web page or a folder, through `wrensmith_ui_open`.
  - On Windows, the page with the downloads after starts that showed no window, with `ShellExecute` in
    `wrensmith_update`. GPUI does not run yet at that moment.
- `wrensmith_ui_open` opens a web page or a folder outside of the app, for the shell and the terminal. It is the
  one place that calls `open_url` and `reveal_path` of GPUI, which start a program on Linux. A lint in
  `clippy.toml` checks it.
- `wrensmith_windows` holds our own calls to Windows, and is the only crate with `unsafe` code. Only
  `wrensmith_process`, `wrensmith_moment` and `wrensmith_desktop` use it
  ([ADR 0044](adr/0044-one-crate-with-unsafe.md)).
- `wrensmith_moment` writes a day and a time as the person knows them, and nothing else in the app does
  ([ADR 0051](adr/0051-days-and-times.md)). It has no texts: the app puts the words around it.
- `wrensmith_test_disks` makes real disks with FAT and other kinds. Only tests use it, and it is in no app.
- `wrensmith_link` holds the messages between processes
  ([ADR 0012](adr/0012-process-protocol.md)), and the rule for who may open a pipe on Windows,
  which `wrensmith_desktop` uses too.
- A crate starts when it has its own state, lifecycle and public boundary. Until
  then the code is a module.
- Inside the shell, code is grouped by feature. A feature keeps its model,
  commands and views together. There are no global `models` or `views` folders. A feature
  that grows gets its own crate ([ADR 0031](adr/0031-interface-by-capability.md)).

`scripts/checks/crate-borders.sh` checks the direction of these dependencies in CI.

## Code

The full lint set and the reasons are in
[ADR 0011](adr/0011-engineering-standards.md). The main habits:

- **Errors are types.** Libraries use `thiserror`, keep the cause, and let the
  caller branch on a variant. The shell turns an error into a message that says
  what happened and what to do next.
- **No panics in application code.** `unwrap`, `expect`, `panic!` and unchecked
  indexing are denied outside tests.
- **Ids and paths are types.** A path inside a project is a `ProjectPath`, made by
  one function that rejects anything outside the project root.
- **States are enums.** The engine is starting, ready, building, playing or
  failed. Impossible combinations cannot be written.
- **Public items are documented.** Private items need a comment only for a reason
  the code cannot show.
- **Files stay below 1,000 lines**, and are split from 750.

## Folders

The project is large, so everyone has to find their way without a search.

- **A crate for each large part,** in `crates/`. The [architecture](architecture.md#planned-crates)
  lists them.
- **A folder for each subject** inside a crate, such as `menus/` and `window/`. The files in
  it have the names of its parts, such as `menus/item.rs` and `menus/place.rs`.
- **`mod.rs` is the front of a folder.** It says what the subject is, lists the files and says
  what the rest may use. The clippy lint `self_named_module_files` refuses the other form,
  `menus.rs` beside a folder `menus/`.
- **`lib.rs` holds no work.** It lists the subjects and what other crates may use.
- A subject that fits in one short file is one file, until it gets a second part.
- Tests of private details stand in their own file, `tests.rs`, when they are long. Tests of
  the public side stand in `tests/it/`, with a file for each subject.

## Threads and processes

- The interface thread never reads files, waits for a process or runs Git. That
  work runs as a background task whose result comes back as a message.
- The app looks for changed files itself, with `tasks::Look`: every two seconds while a window is in
  front, and at once when one comes back. The messages of the system get lost on a busy Mac without a word,
  and a disk on the network has none (`docs/research.md`). Each look has a thread of its own, so a
  disk that is away holds up nothing else.
- A task belongs to the view or service that started it, and stops with its
  owner. Work that must finish, such as a save, belongs to a service.
- Every queue has a limit. Frames use a single slot where a newer frame replaces
  an older one.
- Every wait on another process has a time limit and a cancel route.
- Child processes are stopped when the app closes. The next start finds and
  reports any that survived a crash.

## Data that lasts

- Files are written to a temporary file in the same folder, flushed, and then
  renamed over the old one.
- Every TOML file of Wrensmith has a version number, and so have recovery data and checkpoints. A newer version is refused
  with an explanation. Until 1.0.0 an older one is not read either
  ([ADR 0058](adr/0058-no-old-versions-before-stable.md)): the app starts with its defaults,
  and copies an old file of its own aside before it writes a new one.
- Unknown fields in a settings file are kept when it is written again.

## Tests

| Layer | Proves | Tool |
| --- | --- | --- |
| Unit | One rule or calculation | `cargo nextest` |
| Property | Rules that hold for any input: paths, settings, protocol, checkpoints, undo and merging of scenes | `proptest` |
| Contract | Shell and engine agree on every message | Recorded messages |
| Integration | Real Git, files and a stub CLI in a temporary folder | `cargo nextest` |
| Interface | A view reacts to actions and shows each state | GPUI's test support |
| Picture | The main screens look as approved, light and dark | `cargo run -p wrensmith --example pictures -- <folder>` on macOS and Linux, and pictures of the real app on Windows, reviewed by a person |
| Whole app | Create a project, build, play, checkpoint, restore | A scheduled run on Windows, macOS and Linux |

- Run the tests with `cargo nextest run`. It gives each test its own process. With `cargo test`
  the tests share one, and the language is one value for a whole process in `rust-i18n`, so
  tests that change it disturb the others and some fail. `cargo test -- --test-threads=1` works.
- The temporary folders of all tests stand in one folder: `/tmp/editor-tests-<your number>` on macOS and Linux, and
  `%TEMP%\editor-tests` on Windows. A test removes its own, also when it fails. One that is killed leaves it, so you can
  delete the whole folder when no test runs.
- A test that hangs is ended after five minutes and shows what it wrote. The limit is in
  `.config/nextest.toml`, and a test that waits for something has a shorter one of its own.
- The run at night sets `PROPTEST_CASES`, and that is stronger than the number that a test gives. So a random
  test with files or programs asks `time_is_over()` first in every case, and ends after two minutes.
- A bug fix starts with a test that fails.
- Tests use no network, real account, real home folder or wall clock.
- A failing test is fixed or left failing. It is never weakened to pass.
- The checks on a pull request stay under ten minutes
  ([ADR 0029](adr/0029-fast-checks.md)). Slower ones run at night.
- Real vendor CLIs are tested by hand before a release, because they need an
  account.
- Two scans look for faults and unsafe code on `main` and on every pull request:
  [CodeQL](https://docs.github.com/en/code-security/code-scanning) of GitHub, and
  [SonarQube Cloud](https://docs.sonarsource.com/sonarqube-cloud/analyzing-source-code/automatic-analysis).
  Both are set up in their own settings, so no workflow of ours starts them.
  `scripts/gh/findings.sh <pull request>` prints what they and the bots say. Read it before a merge. Repair
  it, or close it there with the reason. Code is never bent to please a scan.

## Performance

The budgets are Q-4, Q-5, Q-6, Q-10 and Q-11 in the
[requirements](requirements.md). The run at night measures Q-4 and Q-10 on Windows, macOS and Linux. It fails when
the middle one of many is over the limit, and its log has the numbers. Nothing measures Q-5, Q-6 and Q-11 by itself. A
pull request that makes one clearly worse explains why. Measure before
adding a cache.

## Official first

Do this before you build, test, measure or package something, and not only for a component.

1. Look at the complete list of the source, so you also find what you did not know to look for:

   | Source | Complete list |
   | --- | --- |
   | GPUI Kit | [`data/gpui-kit/pages.txt`](../data/gpui-kit/pages.txt), with our choice for each page, and <https://gpui-kit.com/llms.txt> |
   | Bevy | [`data/bevy/parts.toml`](../data/bevy/parts.toml), and the examples and release notes of the version we use |
   | Rust | The standard library, Cargo, rustc and Clippy in <https://doc.rust-lang.org> |
   | GitHub | <https://docs.github.com> |
   | A system | The documentation of Microsoft, Apple, freedesktop.org or GNOME |

2. Read the pages that fit, for the pinned version. Its source decides when the two differ.
3. Use what is there. When it does not fit, write the reason where the choice is made.
4. Name the pages in the pull request. The reviewer looks for something official that you missed.

Once a week, a run compares our list with that of GPUI Kit, and another looks at the next Bevy.
A new page gets a decision in `pages.txt` before the version of GPUI Kit goes up.

## Dependencies

- Look in Bevy first ([ADR 0024](adr/0024-bevy-first.md)), and then in the
  [reuse map](reuse.md), before writing something that others have
  solved.
- Each new dependency states what it does, who maintains it, its licence and what
  replacing it would cost.
- Versions are locked. `cargo deny` checks advisories, licences and sources.
- The shell uses GPUI Kit, pinned in `Cargo.toml`. A newer version comes in through its own pull request.
- Releases use published crates only. A Git dependency is allowed in a spike.
  The owner allowed one exception on 2 January 2027: [GPUI Kit from one commit](#gpui-kit-from-one-commit).
- Bevy and GPUI Kit are upgraded in their own pull requests, one at a
  time.
- A fix to a dependency goes to its project first, following that project's
  [AI rules](../AI_POLICY.md#work-for-other-projects).

### GPUI Kit from one commit

`Cargo.toml` names version 1.2.0 and takes commit `89ce3fd8b34d4e28c655976bd19fabfa6492b4d0` of the `main` of
[GPUI Kit](https://github.com/longbridge/gpui-kit) in its place. It is from 2 January 2027, 126 changes after 1.2.0. We need
`BottomDockSpan` of it (#166).

When the first release after 1.2.0 is there, one pull request goes back to it:

1. `Cargo.toml`: remove `[patch.crates-io]`, and name the new version.
2. `deny.toml`: remove the line `allow-git`.
3. `scripts/checks/notices.txt`: run `notices.py`. The three answers at the end, about `syntect` and `example.org`, stay only when
   it still finds them.
4. This part, the exception above, and the line about GPUI Kit in `.claude/rules/decisions.md`: remove them.
5. What points here: [ADR 0010](adr/0010-gpui-shell.md), [ADR 0057](adr/0057-places-at-the-left.md),
   [interface.md](interface.md) and [reuse.md](reuse.md).

## Logs and errors

- Logs use `tracing` with fields, stay on the user's computer and are limited in
  size.
- Terminal contents, file contents, environment variables and credentials are
  never logged.
- A crash leaves a report on disk. The user reads it and chooses whether to share
  it.

## The books behind this

Read on 2026-12-29. Go to the source when a rule is unclear.

| Rule here | Source |
| --- | --- |
| Return a `Result` for failures you can expect. Panic only when an assumption is broken. | [The Rust Book, 9.3](https://doc.rust-lang.org/book/ch09-03-to-panic-or-not-to-panic.html) |
| Encode states as types, so a wrong transition does not compile. | [The Rust Book, 18.3](https://doc.rust-lang.org/book/ch18-03-oo-design-patterns.html) |
| Share by sending messages. | [The Rust Book, 16.2](https://doc.rust-lang.org/book/ch16-02-message-passing.html) |
| Keep `main.rs` thin over a tested library. | [The Rust Book, 11.3](https://doc.rust-lang.org/book/ch11-03-test-organization.html) |
| Names, conversions, newtypes, private fields, `Debug` and useful errors for every public type. | [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/checklist.html) |
| Small crates, and newtypes for ids. No `clone` just to satisfy the borrow checker. | [Rust Design Patterns](https://rust-unofficial.github.io/patterns/) |
| One integration test program per crate, because each one is linked separately. | [The Cargo Book, targets](https://doc.rust-lang.org/cargo/reference/cargo-targets.html) |
| Shared versions and lints in the workspace. `Cargo.lock` in Git. | [The Cargo Book, workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html) |
| Unsafe code stays behind a private module boundary. | [The Rustonomicon](https://doc.rust-lang.org/nomicon/working-with-unsafe.html) |
| Values in an `if let` condition are dropped before `else`. | [Edition Guide, 2024](https://doc.rust-lang.org/edition-guide/rust-2024/temporary-if-let-scope.html) |
| Formatting is what `cargo fmt` makes. | [Rust Style Guide](https://doc.rust-lang.org/style-guide/) |
| Measure with a real workload before tuning. | [The Rust Performance Book](https://nnethercote.github.io/perf-book/benchmarking.html) |
| What each lint group is for. | [Clippy documentation](https://doc.rust-lang.org/clippy/lints.html) |
| How to structure GPUI state, views and features. | [GPUI Kit coding guide](https://gpui-kit.com/docs/coding-guides/) |

## When is a change done

- It meets the acceptance criteria of its issue.
- Tests cover the new behaviour and its failure cases.
- It was run on one system by hand, and on Windows, macOS and Linux when it touches the
  system or the interface.
- Empty, loading, failed and unknown states are designed.
- It works with the keyboard and in light and dark.
- Documents and decision records match it.
- The checks pass without a new exception, or the exception gives its reason.
- The AI statement is true.
