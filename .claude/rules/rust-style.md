---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: ["**/*.rs", "**/Cargo.toml"]
---

# Rust style

`docs/engineering.md` explains the approach, and ADR 0011 the lint set. This file
is the working detail.

## Before writing

- The books come first for a language question. `docs/engineering.md` lists them
  with the rule each one supports. Check public types against the Rust API
  Guidelines.

- Look for an existing type or function first. Extend it when it fits.
- Then look in `docs/reuse.md`. Copying follows ADR 0014: allowed licences only,
  with the origin and commit in the file.
- Read the documentation of the pinned version of a crate on docs.rs. Bevy and
  GPUI change often, and remembered code is usually for an older version.
- Verify a new dependency's version, licence and upkeep on crates.io on the day
  you add it, and give the reason in the pull request.

## Boundaries

- GPUI only in `wrensmith` and `wrensmith_terminal`. Bevy only in
  `wrensmith_engine`.
- Do not `clone` only to satisfy the borrow checker. Look at who should own the
  value.
- Private by default. No re-exports with `pub use`, except the public front of a
  crate where a user of the crate needs it.
- A folder for each subject, and no flat pile of files in `src/`. `docs/engineering.md` has
  the form under "Folders".
- A file is at most 1000 lines and is split from 750. The split moves code without
  changing behaviour.

## Types and errors

- Closed sets are enums. Ids, versions and project paths are their own types.
- `thiserror` in libraries. Every wrapping variant keeps its cause with
  `#[source]` or `#[from]`.
- Turning an error into `None`, a default or a log line is a decision. Do it only
  when absence is a normal case, with a `// NOTE:` that says why.
- `expect` is allowed for a case that cannot happen, with
  `#[expect(clippy::expect_used, reason = "...")]` and the proof in the reason.
- A field's default value stands in the struct's one `Default` impl. No
  `#[serde(default = "path")]`.
- No `todo!()` or `unimplemented!()`. Return a typed error or finish the code.

## Habits

- No renaming imports with `as`. `use Trait as _` is fine.
- `match` when a guard has to live across both arms. In edition 2024 an `if let`
  drops it before `else`.
- Ordered collections for anything shown, saved or compared.
- Time, randomness, environment and home folder come in as parameters.
- Comments follow `comments.md`. Run `cargo fmt` and `cargo clippy` before calling
  a change finished.
