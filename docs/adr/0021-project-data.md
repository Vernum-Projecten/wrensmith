<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0021: Plain Bevy files, without hidden ids

Status: proposed, 2026-12-29. Decided when moving and renaming assets works in
phase 1.

## Context

Unity keeps a `.meta` file with an id beside every asset. That survives a rename, and
adds files that only the editor understands. Bevy refers to an asset by its path. A
Wrensmith project has to keep working with `cargo run` and without Wrensmith.

## Decision

1. Assets are referred to by path, as Bevy does. No id files of ours stand beside them.
   Bevy's own `.meta` files are allowed ([ADR 0032](0032-fixed-from-the-first-release.md)).
2. When you move or rename a file in the app, it updates scenes, templates and
   settings (AST-4). It lists places in Rust code that use the path, and changes them
   after you agree.
3. `.wrensmith/` keeps a fingerprint of each asset. With it the app recognises a file
   that was moved outside the app, and offers to repair the path.
4. A template is a scene file. A copy stores the path of its template and the values
   that differ. The template says which values a copy may change.
5. Settings that the game needs live in ordinary files that the game reads itself.
   `wrensmith.toml` holds what only the editor needs.
6. Every file we own is text with a version number and a stable order, so Git shows
   small differences.

## Consequences

- Deleting `.wrensmith/` loses nothing that matters.
- A file that was both moved and changed outside the app has to be pointed out by hand.
- How much of points 4 and 5 Bevy's own scene format covers is still to be tested. The format
  is `.bsn`, and what reads it today does not apply templates ([ADR 0038](0038-scene-files.md)).
