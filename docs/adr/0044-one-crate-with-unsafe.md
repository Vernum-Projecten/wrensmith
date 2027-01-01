<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0044: One small crate calls Windows

Status: accepted, 2026-12-30. The call for the regional format is from 2026-12-31. It uses the way that [ADR 0011](0011-engineering-standards.md) leaves open
for a call to the system without a safe library. The tests in CI on Windows have to confirm that it is
enough.

## Context

A program in the terminal has to end when you press Ctrl+C. On Windows it can inherit from the app that
Ctrl+C is ignored. The app gets that itself when a script or a test runner starts it in a process group of
its own. Microsoft documents
[one call that ends it](https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler),
`SetConsoleCtrlHandler(NULL, FALSE)`. Windows Terminal, `node-pty` and a test of VS Code make the same call
for this reason. The [research](../research.md#the-terminal) has the places.

In Rust that call is `unsafe`, and we found no library on crates.io with a safe function for it.

The app also has to know the region, the clock and the calendar of the person
([ADR 0051](0051-days-and-times.md)). Windows tells them with
[`GetLocaleInfoEx`](https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getlocaleinfoex), which
is `unsafe` in Rust too. `winsafe` 0.0.29 does not have it.

## Decision

1. **The crate `wrensmith_console` holds these calls and nothing else.** Each function is safe to call, and
   returns the error of Windows. The crate uses `windows-sys`, which other libraries bring along already. On macOS
   and Linux it is empty.
2. **`wrensmith_process` asks for Ctrl+C right before each program in a terminal.** Microsoft says that a process
   can change this at any time, and that programs which run already do not notice. So the order is right
   whatever else in the app changed it, and an app without a terminal is left as it was started.
3. **`unsafe` stays out of every other crate.** `scripts/checks/crate-borders.sh` finds the lint
   `unsafe_code` switched off elsewhere, a crate that calls Windows itself, and a third user of this crate.
   `cargo deny` checks the last one too.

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
- **`winsafe`** has no function for this call.
- **Ending the program ourselves at Ctrl+C** would take away what many programs do with it, such as saving or
  asking first.

## Consequences

- Another call without a safe library needs its own decision, in this record.
- When a library offers the calls in a safe way, this crate goes away.
