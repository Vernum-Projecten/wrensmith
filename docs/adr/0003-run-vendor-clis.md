<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0003: Run the vendors' own CLIs in a terminal

Status: accepted, 2026-12-29, on the results of spike S2 on macOS. It is decided again if the
checks on [Windows and Linux](https://github.com/Vernum-Projecten/wrensmith/issues/83) or with [the other tools](https://github.com/Vernum-Projecten/wrensmith/issues/84) fail.

## Context

Users want to use the Claude, ChatGPT or Google plan they already pay for,
through a route each vendor allows. Vendors restrict third-party use of plan
credentials. See the [research](../research.md#ai-vendors).

## Options

1. **Write an agent on the model APIs.** Needs API keys with separate billing,
   and repeats what the CLIs do well.
2. **Drive the CLIs over the Agent Client Protocol.** Allows a richer interface.
   The rules for plan logins differ per vendor and are unclear for some.
3. **Run the unmodified CLI in a terminal.** The user sees the vendor's own
   interface, login and approval prompts.

## Decision

Option 3. The user installs the CLI from the vendor. Wrensmith finds it and
starts it without changing, bundling or restricting it. The first three are
Claude Code, Codex CLI and Antigravity CLI. Claude Code comes first in the tests. Users
can add any other terminal tool with a text file, also one with a model on their own
computer. The owner decided this on 2026-12-29. Gemini CLI is left out because
consumer accounts moved to Antigravity CLI.

## What S2 found on macOS

Tested on 2026-12-29 with Claude Code 2.1.358 in a GPUI window. Codex, Antigravity, a
local model, Windows and Linux still have to be tested.

- Colours, emoji, Japanese, input methods, links, paste, scrolling and a new window size
  work. Two small tasks ran from start to end, with a permission question in between.
- The terminal core is `alacritty_terminal`. It is plain Rust and runs programs on all
  three systems by itself. Ghostty's core needs a second compiler. It was not built for
  this test, and stays the alternative if we need pictures inside the terminal.
- Claude Code's documented hooks report ready, working, waiting and finished. Wrensmith
  passes them for one session and leaves the user's own settings alone. A tool without
  hooks only shows running or ended.
- Each tool is one text file. No tool's name is needed in the program for this.
- Claude Code asks once per project whether you trust the folder. That question stays.
  It protects the user, and turning it off would mean writing in the file where Claude
  Code also keeps account details ([ADR 0004](0004-no-credentials.md)). Wrensmith says
  beforehand that the question comes.

## Consequences

- New vendor features work on the day they ship.
- Wrensmith cannot style the conversation or read it reliably.
- A good terminal panel is real work.
- The owner decided on 2026-12-29 that this use needs no separate permission. It
  is the same as running the official CLI in the terminal of a code editor.
- That holds while Wrensmith leaves the CLI unmodified, does not bundle it and
  never handles its login. A change to any of these takes a new record.
- If a vendor objects, its CLI opens in the user's own terminal app.
