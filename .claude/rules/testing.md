---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: ["**/*.rs", "**/tests/**"]
---

# Testing

## Hard rules

- Never weaken, skip or delete a test to get a green run.
- A test states the behaviour in the requirement or document. It does not copy
  what the code happens to do.
- A bug fix comes with a test that failed before the fix.

## Where tests live

- Private details: a small `#[cfg(test)] mod tests` in the same file.
- The public side of a crate: one test program, `tests/it/main.rs`, with a module
  per subject.
- Name a test after the behaviour: `restore_records_current_state_first`.
- Mention the requirement id in the module doc when a test proves one.

## How

- `cargo nextest run` for tests and `cargo test --doc` for examples.
- Tests return `Result` and use `?`.
- `proptest` for paths, settings, protocol messages and checkpoints.
- Integration tests use a temporary folder as home, real Git and a stub CLI. No
  network, no real account.
- Time and randomness are passed in. No `sleep` to wait for something: wait for
  the event, with a limit.
- GPUI views are tested through actions and state with GPUI's test support.
- Bevy systems are tested in a small `App` with only the plugins they need.
- A screenshot test proves appearance. A person approves a new picture.

## What to cover

The normal case, the empty case, the failure of every outside call, cancelling
halfway, and an old or damaged file.

Fixtures hold invented names. No personal data, tokens or real project files.
