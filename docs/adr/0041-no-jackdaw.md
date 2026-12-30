<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0041: No parts of another editor in our engine

Status: accepted, 2026-12-30, by the owner. It replaces the table of crates and the fallback in
[ADR 0013](0013-own-engine.md). The rest of that record stays.

## Context

ADR 0013 allowed small crates of Jackdaw, for scene files, undo, selection, snapping, play and
terrain. Jackdaw is an editor for Bevy games too. Three things came out while the engine was built:

- **The crates serve that editor.** `jackdaw_bsn` 0.20.2 describes itself as "Internal crate for the
  jackdaw editor". It changes when Jackdaw needs it, and nobody there looks at us.
- **They decide how an editor behaves.** Undo, selection and scene files are the heart of an editor.
  With parts of another one there, its limits become ours.
- **It loses parts of a scene.** The reviews of the engine found that comments, templates and
  relationships other than `Children` do not come back when `jackdaw_bsn` writes a file.

## Decision

1. **Wrensmith depends on no crate of Jackdaw,** and of no other editor.
2. **Undo is our own,** as [ADR 0020](0020-commands-and-undo.md) describes it. Every edit has a name, an
   author and a way back, for a person and for an AI, and a crash does not lose the list. The rest of the
   app depends on how this works.
3. **Scene files follow Bevy's own reader.** It is in Bevy since October 2026
   ([#26043](https://github.com/bevyengine/bevy/pull/26043)), for version 0.21. Ours keeps every byte of a file,
   which that one does not, and is held against it in the tests ([ADR 0042](0042-scene-document.md)).
4. **Selection, handles and snapping** use what Bevy has ([ADR 0024](0024-bevy-first.md)). What is missing
   there is ours.
5. **We may still learn from Jackdaw,** as from every editor, and say so.

`jackdaw_bsn` was the one exception, for reading. It left on 2026-12-30, before Wrensmith saved its first
scene ([#148](https://github.com/Vernum-Projecten/wrensmith/issues/148)). Nothing of Jackdaw is in our
code or its dependencies.

## Consequences

- We build more ourselves. ADR 0013 called that the price of an engine of our own, and it gets higher.
- How an edit, a selection and a file work is decided in one place, and fits with checkpoints and AI.
- Running the editor of Jackdaw inside our engine is no longer the way out when the work is slow.
