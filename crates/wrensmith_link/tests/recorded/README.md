<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Recorded messages

Each line of a `.txt` file has a name and a whole message in hexadecimal digits. The test
`recorded.rs` in `src/message/tests/` makes the same messages and compares them.

- `current.txt` holds what this version writes. A new message gets a new line.
- When a version is released, copy `current.txt` to `<version>.txt`. That file never changes
  again, and every later version has to read it.
- When a line of `current.txt` has to change, an older version may not understand it any more.
  Read the rules in `src/message/mod.rs` first.
