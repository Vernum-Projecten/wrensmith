<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The terminal

- The rules for interface code hold here too. Read `crates/wrensmith/CLAUDE.md` first.
- What a program writes is foreign text. It is shown, and never stored, logged or read for another purpose.
- A program in the terminal never writes to the clipboard.
- The program starts through `wrensmith_process`, so it ends with the app.
- Code of Zed's terminal is GPL, so nothing is copied from it.
