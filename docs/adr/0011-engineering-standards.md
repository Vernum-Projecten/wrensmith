<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0011: Strict engineering standards from the first line

Status: accepted, 2026-12-29

## Context

Wrensmith has to last, much of its code is written by AI, and a small team
maintains it. Strict rules cost little at the start and a lot when added later.
The organisation's Rust tool cc-shift already proves a strict lint set in daily
use.

## Decision

- Rust, edition 2024, on a pinned stable toolchain. One Cargo workspace with one
  shared lint table.
- Lints against panics, unchecked indexing, silent casts and dropped results are
  denied everywhere.
- `clippy::all` and `clippy::pedantic` warn while you work, and CI turns every
  warning into a failure. The Rust Design Patterns book advises against
  `deny(warnings)` in the code, because a new compiler can then break the build.
- `unsafe` code is denied. An operating system call with no safe crate goes into
  its own small crate, with a decision record and a safety comment per block.
  `wrensmith_console` is the only one ([ADR 0044](0044-one-crate-with-unsafe.md)).
- Release builds check integer overflow.
- A suppression is `#[expect]` with a reason, on the smallest item.
- The shell and the engine may relax lints that fight GPUI or Bevy. Likely cases
  are `needless_pass_by_value`, `type_complexity` and `too_many_arguments` for
  Bevy systems. Each stands at the crate root with its reason.
- CI runs format, clippy, tests and documentation on Windows, macOS and Linux.
  `cargo deny` runs once and looks at the libraries of all three.
- Scripts are Bash. Python is used only inside Blender.

## Sources

The [reading list](../engineering.md#the-books-behind-this) in the engineering
guide.

## Consequences

- Clippy's documentation says pedantic lints give false alarms at times, so some
  suppressions are expected.
- AI output meets the same bar as a person's, before anyone reviews it.
- Some code is longer, because errors are handled where they occur.
- Prototypes are slower to write. Spikes are exempt, and their code is not merged
  into the app.
