<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0044: One small crate calls Windows

Status: accepted, 2026-12-30. The calls for the start of a program and for the regional format are from 2026-12-31, and those for the look of the
system from 2027-01-01. It uses the way that [ADR 0011](0011-engineering-standards.md) leaves open for a call to
the system without a safe library.

## Context

### Ctrl+C

A program in the terminal has to end when you press Ctrl+C. On Windows it can inherit from the app that
Ctrl+C is ignored. The app gets that itself when a script or a test runner starts it in a process group of
its own. Microsoft documents
[one call that ends it](https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler),
`SetConsoleCtrlHandler(NULL, FALSE)`. Windows Terminal, `node-pty` and a test of VS Code make the same call
for this reason. The [research](../research.md#the-terminal) has the places.

In Rust that call is `unsafe`, and we found no library on crates.io with a safe function for it.

### A program that is in its job from the start

A job object ends every program with the app. The usual way is to start a program stopped, put it into the job and
let it go. An app that ends in between leaves the program stopped for good. We killed a small app that started
programs all the time: 46 of 81 times one stayed, and with the call below it was none of 2,537. The
[research](../research.md#starting-other-programs) has the details. Windows can put a program into a job
[while it makes it](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute),
with `PROC_THREAD_ATTRIBUTE_JOB_LIST`, since Windows 10.

The standard library of Rust 1.101 offers that only on nightly
([`spawn_with_attributes`](https://github.com/rust-lang/rust/issues/114854)). `process-wrap` 11.1.0, `win32job` 2.1.0
and `winsafe` 0.0.29 do not offer it.

### How the person writes a day

The app also has to know the region, the clock and the calendar of the person
([ADR 0051](0051-days-and-times.md)). Windows tells them with
[`GetLocaleInfoEx`](https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getlocaleinfoex), which
is `unsafe` in Rust too. `winsafe` 0.0.29 does not have it.

And the app follows the contrast and the text size of Windows ([ADR 0055](0055-look-of-the-system.md)). Those calls
are safe in Rust, with the crate [`windows`](https://docs.rs/windows/0.62.2/windows/) of Microsoft.

### A file goes to the trash

A scene that a person deletes goes to the trash of the system ([ADR 0048](0048-scenes-in-the-app.md)). On Windows that is
[`IFileOperation`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ifileoperation), which is
`unsafe` in Rust. A disk can have no Recycle Bin, and Windows then deletes the file for good. Before each file it tells
[an object of ours](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-predeleteitem)
whether the file goes to the bin, and an error from there stops it. The crate [`trash`](https://github.com/Byron/trash-rs) has a safe function for all three systems, and
says since 5.4.2 of 2026-12-13 that nobody looks after it any more. macOS and Linux have a safe call in crates that we use
already, `objc2-foundation` and `ashpd`.

## Decision

1. **The crate `wrensmith_windows` holds these calls and nothing else.** Each module has the calls for one thing:
   `console` for Ctrl+C, `job` for a group of programs, `start` for a program in such a group, `regional` for
   the regional format, `look` for contrast and text size, and `trash` for the Recycle Bin. The safe calls are here too, so there is one place
   where we call Windows ourselves. What the crate offers is safe to call, and returns the error of Windows. It uses `windows-sys` and `windows`, and
   `windows-core` below it, which the macro for an object of ours names. Other libraries bring all three along already. On macOS and Linux it is empty.
2. **`wrensmith_process` calls `console` right before each program in a terminal.** Microsoft says that a process
   can change this at any time, and that programs which run already do not notice. So the order is right
   whatever else in the app changed it, and an app without a terminal is left as it was started.
3. **`start` gives a program exactly three files, its job and nothing else.** The files are named one by one, so it
   gets no file that another part of the app has open. `wrensmith_process` writes the command line, in safe code
   with tests that run on every system. Its rules are those of the standard library. `process-wrap` goes away.
4. **`unsafe` stays out of every other crate.** `scripts/checks/crate-borders.sh` finds the lint
   `unsafe_code` switched off elsewhere, a crate that calls Windows itself, and another user of this crate than
   `wrensmith_process`, `wrensmith_moment` for `regional`, and `wrensmith_desktop` for `look` and `trash`. `cargo deny` checks the last one too.

## What Ctrl+C changes for the rest

The mark belongs to the whole process, so it holds from the first terminal on:

- **The app:** the released one has no console, so it never hears Ctrl+C. A debug build has one. When it was
  started to ignore Ctrl+C, it ends by it after the first terminal was opened, as it does when you start it
  in the usual way. A handler of the app would stay.
- **Git, Cargo and the engine:** each gets a console without a window (`CREATE_NO_WINDOW`), in which nobody
  can press a key. The app ends them through their job, which does not use Ctrl+C. Nothing changes for them.
- **Programs that run already:** nothing changes.

## What we looked at

- **Once at the start of the app** is what Windows Terminal does. Then every debug build would lose what its
  caller asked for, also without a terminal, and the tests of `wrensmith_process` would not go through
  the same code as the app.
- **`ctrlc`** adds a handler, and programs do not inherit handlers.
- **`winsafe`** has no function for any of these calls.
- **Ending the program ourselves at Ctrl+C** would take away what many programs do with it, such as saving or
  asking first.
- **`windows-spawn` 0.1.0 and `win-custody` 0.1.7** start a program in a job, and both have a good licence. The
  first has one version since August 2026, and the second eight since October. Every program of the app would
  depend on one of them.
- **The app in a job of its own** needs no new call, because its programs would inherit the job. A browser that
  the app opens could end with the app then.

- **`SHFileOperationW`** is one call. Without a Recycle Bin it asks the person in a window of its own, and after a yes it
  reports the same as when the file is in the bin. Then the app would say something wrong. Microsoft recommends
  `IFileOperation` in its place since Windows Vista.

## Consequences

- Another call to Windows needs its own decision. It gets a module of its own here.
- When a library offers a call in a safe way, its module goes away. For `start` that is the day on which
  `spawn_with_attributes` is stable.
- A program in the terminal is not started this way, because `alacritty_terminal` starts it.
