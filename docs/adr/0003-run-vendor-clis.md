<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0003: Run the vendors' own CLIs in a terminal

Status: proposed, 2026-12-29. Spike S2 decides.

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

## Consequences

- New vendor features work on the day they ship.
- Wrensmith cannot style the conversation or read it reliably.
- A good terminal panel is real work.
- The owner decided on 2026-12-29 that this use needs no separate permission. It
  is the same as running the official CLI in the terminal of a code editor.
- That holds while Wrensmith leaves the CLI unmodified, does not bundle it and
  never handles its login. A change to any of these takes a new record.
- If a vendor objects, its CLI opens in the user's own terminal app.
