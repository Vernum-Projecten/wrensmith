<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Engine code

- Bevy is used here and in `wrensmith_loader`, which goes into the games of people and so uses only `wrensmith_bsn`.
  No Bevy type crosses `wrensmith_link`.
- This is our own engine (ADR 0013), with no part of another editor in it (ADR 0041). Undo is our own,
  and scene files go through `wrensmith_scene`.
- Use published crates that all target the same Bevy minor version.
- One plugin per subject. Components hold data and systems hold behaviour.
- A system asks for only the data it needs. State its order where the order
  matters.
- React to changes with change detection or observers. Do not scan the world every
  frame.
- Every scene edit is a command with an undo, whether a person or an AI makes it.
- An invalid scene or asset is a reported error. The engine keeps running.
- No workarounds. When a problem of Bevy itself cannot be solved on our side, handle it in one place, with
  `// TODO(#n):` naming the issue that removes it.
