---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: ["**/*.rs"]
---

# Reliability and safety

The user's project is the thing at risk. A wrong answer that nobody notices is
worse than a visible failure.

## The user's files

- Write through the one function that writes to a temporary file, flushes and
  renames. Never write over a user's file directly.
- Never delete or overwrite something Wrensmith did not make without a checkpoint
  or an explicit user action.
- Build every path from a `ProjectPath`. Resolve symbolic links before the check
  against the project root.
- Never touch the user's Git branch, index, history, configuration or remotes.
  Checkpoints live in their own store (ADR 0007).

## Processes

- Pass arguments as a list. Never build a shell command from text.
- Every child process has an owner, a time limit or a cancel route, and a defined
  end when the app closes.
- Treat all output from other processes as untrusted: limit its size, parse it
  strictly and never run it.
- Restart a crashed engine with growing pauses and a maximum. Then stop and tell
  the user.

## Credentials

- Never read, store, forward or log a vendor credential, token or keychain item
  (ADR 0004).
- Never log terminal contents, file contents or environment variables.

## State

- "Unknown" is its own state in the type and on the screen.
- Never block the interface thread. Never hold a lock across an `await`.
- Every channel has a limit and a defined answer to being full.
- Stale results are dropped: a background task checks that its request is still
  the current one before it changes anything.

## Trust

- Nothing from a project runs before the user trusts it: no build, script, MCP
  server or AI session (PRJ-4).
- Everything an MCP client sends is checked as if a stranger sent it. Actions that
  cannot be undone stay with the user.
