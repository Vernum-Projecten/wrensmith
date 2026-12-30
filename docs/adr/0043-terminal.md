<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0043: What the terminal lets a program do

Status: accepted, 2026-12-30

## Context

[ADR 0003](0003-run-vendor-clis.md) runs the tools of the vendors in a terminal of ours. What a
program writes there is foreign text: a tool can show a file of a downloaded project or a page of the
internet, and that text can hold control sequences. Terminals disagree about what such a sequence may
do. GPUI Kit has no terminal. The terminal has to keep the window fast while a build writes without a
pause, and work with a keyboard, an input method and a screen reader.

## Decision

1. **The core is `alacritty_terminal`, and every call to it goes through a guard of ours.** The guard
   is a list of what a program may do. What the core learns in a later version does nothing until we
   add it. The [threat model](../threat-model.md#what-a-program-in-the-terminal-may-do) has the list.
2. **A program never reaches the clipboard, not even to write.** Most terminals allow writing. A
   command that a program puts there runs with the next paste. You copy with the mouse, or with the
   keys for it. The owner decided this on 30 December 2026.
3. **Titles do nothing.** The app names a terminal after what the person started.
4. **An address opens only after a question** that shows the whole address and its host. Only `http`,
   `https` and `mailto` count.
5. **An answer to a program holds numbers and fixed forms only,** and never text that a program chose.
6. **A paste that runs by itself asks first.** That is one with the end of a line, unless it is certain
   that the program with the keyboard can tell pasted text from typed text. A program says so with a
   sequence, and a file that `cat` shows can hold the same one. So the sequence counts only:

   - for the group of processes that has the keyboard (`tcgetpgrp`), and until that group leaves
   - when nobody pressed Enter since that group came, so that it cannot be the output of a command. A
     shell says it before its first prompt, and an AI tool when it starts.

   Windows does not tell which program has the keyboard. There only the program that the app itself
   started counts, by the second rule. An AI tool that you start from a shell on Windows asks at each
   paste of several lines, and so does a server that wants a password before its shell comes.
7. **`wrensmith_process` opens the pseudo-terminal.** A program there has an owner and ends with the app
   like every other one, on macOS without `fork`. On Windows the core opens ConPTY, because the same
   without `unsafe` code of ours does not exist.
8. **The screen lives on a thread of its own.** The window gets a finished frame, and the next one is
   made after that one was drawn. So a program that never stops costs one frame for each picture, and
   waits when the screen cannot follow.
9. **The program gets a key before the commands of the app,** apart from the few that lead out and the
   ones of the terminal itself. `Shift+F6` always leaves.
10. **What a tool does is only guessed from its output:** busy, quiet, and a bell. The hooks of a tool say more, and belong to its
    adapter.

## What we looked at

- **The terminal of condr** (Apache-2.0) needs the core of Ghostty and with it the Zig compiler. We
  looked at how it is divided, and copied nothing.
- **`portable-pty`** starts a program by itself, so nothing would end it with the app.
- **The `Editor` of GPUI Kit** holds text that a person changes. It has no cells with a color each.
- **Pictures in the terminal** (Sixel, Kitty) are not in the core that we use.

## Consequences

- A tool that copies with OSC 52, for example over SSH, does not reach the clipboard. You
  select the text and copy it yourself.
- Text from right to left stands in the order of the cells, as in most terminals.
- Hidden text (SGR 8) is not kept, so nobody copies it by accident. A line that `alacritty_terminal`
  would show as hidden has spaces there.
- On Windows we live with what the core does: a variable is emptied and not removed, and a closed
  terminal leaves one waiting thread and its handles behind until the app ends.
- An app that was started with Ctrl+C ignored passes that on. On macOS and Linux each program in the
  terminal gets the usual answer back. On Windows that needs one call without a safe library, and is
  not built yet: whether we make a small crate for it, as [ADR 0011](0011-engineering-standards.md)
  allows, is open.
- A line of tests holds each rule: every byte stream that `proptest` makes up runs through the guard.
