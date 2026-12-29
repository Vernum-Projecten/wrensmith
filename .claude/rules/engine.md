---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: ["crates/wrensmith_engine/**"]
---

# Engine code

- This is the only crate that uses Bevy. No Bevy type crosses `wrensmith_link`.
- This is our own engine (ADR 0013). A small Jackdaw crate may be a dependency,
  behind a type of our own. Its editor crates may not.
- Use published crates that all target the same Bevy minor version.
- One plugin per subject. Components hold data and systems hold behaviour.
- A system asks for only the data it needs. State its order where the order
  matters.
- React to changes with change detection or observers. Do not scan the world every
  frame.
- Every scene edit is a command with an undo, whether a person or an AI makes it.
- An invalid scene or asset is a reported error. The engine keeps running.
- Keep a workaround for an upstream problem in one place, with
  `// TODO(#n):` naming the issue that removes it.
