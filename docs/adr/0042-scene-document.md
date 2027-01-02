<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0042: A scene is a document that keeps every byte, and a thing has a number in memory

Status: accepted, 2026-12-30, on tests against the reader that Bevy merged. It fills in
[ADR 0020](0020-commands-and-undo.md) and [ADR 0039](0039-scene-files.md), and takes the way that
[ADR 0041](0041-no-jackdaw.md) left open for reading.

## Context

The editor changes files that people also write by hand and compare in Git. So a save may change
only what the edit was about. Undo, an agent, the 3D view and a file that changes outside all have to
mean the same thing when they name one. And a game has to read these files without the editor.

Bevy merged a reader for `.bsn` on 15 October 2026
([#26043](https://github.com/bevyengine/bevy/pull/26043)), and has no loader and no writer yet. We
read its code and ran it. It is made for a game that loads its own files:

- It drops comments and does not say where something stood, so a file cannot be written back.
- It lacks what the macro `bsn!` of 0.20.1 and our requirements have: comments, templates (`@`),
  types with `<...>`, negative numbers, and `#Door` as a value.
- It calls itself for each bracket without a limit, so a file can use up the stack.
- It panics at `\x` before a letter such as `é`, and passes over what is left at the end.

## Decision

1. **Reading has a crate of its own, `wrensmith_bsn`.** It uses none of our crates, no Bevy, and only
   `thiserror` and `unicode-ident`. It gives a tree that points into the text, or calls a `Sink` while it
   reads. It does not call itself, so the limits of ADR 0039 fit in a small stack. A mistake has a
   line, a column and a kind.
2. **The language is the one of Bevy.** It is what the merged reader and the macro have together,
   without Rust code. The merged reader stands in our tests, copied under
   [ADR 0014](0014-reuse.md), as the judge: for random scenes and random signs, both have to read the
   same, or the difference has a name in `NotYet`. `not_yet` tells the user which lines Bevy 0.21 would
   refuse. The 46 scenes from [#24233](https://github.com/bevyengine/bevy/pull/24233) are held too.
3. **What only Jackdaw had is refused with its own reason:** `#"Main Camera"`, `[1, 2]`, `map[...]`,
   `{ 0: 1 }` and `-inf`. Bevy has no way to write a list of values in a scene.
   [ADR 0062](0062-lists-of-values-in-a-scene.md) has the form that we use for one.
4. **`wrensmith_scene` holds the document.** Every byte belongs to one thing, one part or the space
   between two. An edit puts another text in one place, so the rest cannot change. A part or a value
   that nobody knows is a text like all others.
5. **A thing has a number in memory, `ThingId`, and none in the file.** ADR 0021 wants no hidden ids in
   files, and Bevy has no lasting id for a thing in a scene. A name does not do, because two things can
   have the same and a rename would lose it. So:

   | What happens | The number |
   | --- | --- |
   | An edit, a move, a rename | Stays |
   | Undo and redo of a removal | Comes back |
   | A copy or a paste | Is new, and no number is used twice |
   | A crash | Stands in the recovery data |
   | The file changed outside | A thing that is still there keeps it. We look for equal contents first, then for the name, then for the kinds of its parts, near its old place before everywhere |
   | The app opens the file another time | Is new. Nothing that is kept for long may hold a number. It holds the names on the way to the thing |

   Two things that are equal in every way keep their order.
6. **An edit is a command of `wrensmith_scene`,** with a name from a fixed list, an author, its things and
   what undo needs. A command with several edits counts whole or not at all. A gesture has a number, and
   its commands become one step. One call of an agent is one command.
7. **Each open scene has its own undo list.** The owner decided this on 30 December 2026. Undo in one
   scene never changes another file. Edits outside a scene, such as the settings of the project, get a
   list of their own and never go into this one. Point 7 of ADR 0020 says the same. The list holds 10,000
   steps and 64 MiB, and forgets the oldest.
8. **Everything else follows the list of changes.** Each command, undo and reload returns which things
   came and moved, which parts changed and which things went. The 3D view applies those, in that order. The document
   stands in the app, in `wrensmith_desk`, which alone reads and writes the file. The engine has a copy that hears the
   same changes with their contents ([ADR 0048](0048-scenes-in-the-app.md)).
9. **A file that another program changed** is read again as a step by `AnotherProgram`, when nothing is
   unsaved. So undo works over it. With unsaved edits the app gets the steps that are in the way, and
   the person chooses, also when the file is no scene and no text any more. A save looks at the file just
   before it replaces it, and stops when the contents are not what we last read or wrote. What a save on its
   way writes counts as ours, also after a crash. A file that went away and comes back, as with another
   branch in Git, is taken without a question when nobody edited the scene in between. When undo takes the
   step of the other program out of the scene and the file still has it, the file counts as changed, and the
   person chooses again before a save. When the person had made the same change, the file brings no step.
   Undo of that change and a save then put the older value into the file without a question, because it is
   the edit of the person, and redo has it. Both changes can also stay
   ([ADR 0059](0059-joining-a-scene-and-its-file.md)).
10. **Recovery data** holds the document with its numbers, the whole list and what the file had. It lies in
    the data folder of the user ([ADR 0032](0032-fixed-from-the-first-release.md)), with a version and
    a checksum. Every step is tried when it opens. Steps that do not fit are dropped, the scene stays,
    and the user hears it.

### What we do with each change of Bevy

Read on 30 December 2026. `main` of Bevy was `dcba42879`, and 0.21 had no date.

| Change | State | What it does | We |
| --- | --- | --- | --- |
| [#26043](https://github.com/bevyengine/bevy/pull/26043) | Merged | The reader for files | Follow its language, and hold our reader against it |
| [#27278](https://github.com/bevyengine/bevy/pull/27278) | Open | Negative numbers, `1e5`, names such as `true_north`, and no endless numbers | Do the same now |
| [#27279](https://github.com/bevyengine/bevy/pull/27279) | Open | No panic at a broken `\x` | Have an error with its line |
| [#27280](https://github.com/bevyengine/bevy/pull/27280) | Open | An error for what is left over at the end | Do the same. Several things with `--` at the top are allowed, as in `bsn_list!` |
| [#27283](https://github.com/bevyengine/bevy/pull/27283) | Open | Other scenes inside scenes, when a scene is spawned | Wait. It does not change the text. A loader has to know it |
| [#26391](https://github.com/bevyengine/bevy/pull/26391) | Open, unfinished | A formatter for the macros. It drops comments | Take nothing. We keep the form that the person chose |
| [#26750](https://github.com/bevyengine/bevy/pull/26750) | Open | Values inside an optional field of a template | Wait. It changes what a text means and not how it is read |
| [#24233](https://github.com/bevyengine/bevy/pull/24233) | Open | Random tests for the macros | Use its 46 scenes |
| [#25054](https://github.com/bevyengine/bevy/pull/25054) | Merged | `Mesh::<Cube>` in the macro | Read both forms as the same type |
| [#26179](https://github.com/bevyengine/bevy/pull/26179) | Merged | Explains names behind `#` | Follow it: a name with a space stands in `Name("...")` |
| [#23639](https://github.com/bevyengine/bevy/pull/23639) | Closed | A writer | Have our own. Its maker closed it because #26043 took the place of the parser below it, and wants to come back when the loader is there |
| [#23648](https://github.com/bevyengine/bevy/pull/23648) | Closed | A list of assets in `.bsn` | Take nothing. It was closed with the writer |

### How a game loads a scene

A loader ([#151](https://github.com/Vernum-Projecten/wrensmith/issues/151)) uses `wrensmith_bsn` and
nothing else of ours. It calls `read(text)`, or `read_into` with its own `Sink`, and goes over the things.
Each has parts (`PartKind`: a name, a component, a template, another scene) and lists of related things.
It looks up the type in the registry of Bevy, and turns the values into that type. A mistake has the
line for the log. When Bevy has its loader, the project changes one line, and the files stay.

## Reasons not to take other ways

- **The code of Bevy's reader as ours:** all four points in the context need a change in nearly every
  function. What would be left is the list of signs. As the judge it stays exactly as Bevy has it, so a new version
  shows at once what changed.
- **A tree of `rowan` or `tree-sitter`:** both keep every byte. They hold a node for each sign, and an
  edit would still need everything in `wrensmith_scene`. `tree-sitter` is written in C.
- **A number in the file,** as a comment or a component: it stands in every comparison in Git, people
  copy it with the thing, and ADR 0021 says no.
- **A picture of the scene before each edit:** simple, and 16 MiB for each step.

## Consequences

- Opening and saving a file without an edit changes nothing in it. Old forms stay as they are written.
- A scene can hold things that Bevy 0.21 refuses, as long as `not_yet` is not empty. Most of them
  are in the macro already.
- A thing that was renamed, moved and changed at once outside the app can come back as a new one. The
  selection then loses it. The scene itself is right.
- A value such as `Link(#Door)` finds its thing by the name behind `#`, in the whole file. So a rename, a copy
  or a paste keeps it on the same thing. A person always gets the name that was asked for: when a value would
  then point to another thing, the name stands in `Name("Door")` and the word behind `#` stays. Two edits are
  refused with a reason: taking away a name that a value needs, and changing one that two things have
  while a value points to it, because nobody can say which of the two is meant.
- A template can have the values `size` and `@size`. A way to a value names the second with its `@`.
- An edit writes the line ends that the file has, also for what comes from the clipboard.
- The crate knows no types. It checks that a value can be read, and the engine checks that it fits. When a
  value is changed inside one that the file leaves out, the crate asks for the outer value through
  `Types`, because only the engine knows its type. So `translation.y` works on a thing whose file has
  only `Transform`, and the file gets `translation: glam::Vec3 { y: 2.0 }`. Bevy's macro changes only the values
  with a name that stand there, so `x` stays as the type or another scene has it. It makes a choice and values
  without names anew, so those are written whole. A component that only another scene or another component
  brings along is added in the same way, with the one value. When the engine does not know the type either, the edit is refused
  (`EditError::ValueNotWritten`). The app holds the document, so it asks the engine for these values before the
  command. When no engine runs, the refusal says that the 3D view has to run for this.
- Values from play that you keep (point 6 of ADR 0020) are not in this list yet. The list for edits outside a
  scene, also for changed code and asset files (point 5), is not built.
