<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Scenes as documents

- A document keeps every byte of its file that an edit does not touch: comments, order, space, and what nobody knows.
- Every change is a command, and undo gives the file back byte for byte. A test holds both for each new command.
- A scene and its file are joined from what both had last, by things and values (ADR 0059).
- This crate knows no type of Bevy or of a game. What needs one, the engine answers.
- `wrensmith_bsn` reads the text. A file can come from anywhere, so its limits hold before memory is taken.
