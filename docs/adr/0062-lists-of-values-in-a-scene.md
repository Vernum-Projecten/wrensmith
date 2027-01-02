<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0062: A list of values stands in a scene as a type of our library

Status: accepted, 2027-01-02, for [#404](https://github.com/Vernum-Projecten/wrensmith/issues/404). The library reads and
writes it, and commands change its rows. No screen does that yet. Adds to point 3 of [ADR 0042](0042-scene-document.md).

## Context

Many components of Bevy and of games hold a list: the shadows of a box, the layers of a camera, the points of a way. A
`.bsn` file has no form for one. Square brackets only hold other things there, as in `Children [ … ]`. So a person could
see such a list in the inspector, and not change it.

We use Bevy 0.20.1, which has no reader for these files. The one that Bevy merged for 0.21 stands in our tests. On 2
January 2027 its `parse.rs` was the same as on Bevy's `main` at
[`2ff3ec1f6`](https://github.com/bevyengine/bevy/blob/2ff3ec1f6/crates/bevy_bsn/src/parse.rs). Bevy goes on with it, so
this can change. The facts are in [research.md](../research.md#lists-of-values-in-a-bsn-file).

## Decision

1. **A list is the type `wrensmith_loader::List` with a value for each row**, and two values that belong together are a
   `wrensmith_loader::Pair`:

   ```text
   BoxShadow(wrensmith_loader::List(ShadowStyle { … }, ShadowStyle { … }))
   Shop { prices: wrensmith_loader::List(wrensmith_loader::Pair("egg", 0.5)) }
   ```

   Bevy's reader takes that as any other type with values, and a test holds it against ours. There is no such type in
   Rust. The library knows the two names.
2. **The same form is for every type with rows in Bevy's reflection:** lists, arrays, sets and maps. A map has a pair in
   each row. A row with three values or more is a list itself. A `HashMap` and a `HashSet` are written in the order of
   their text, so a file does not change by itself. Every other type keeps its own order.
3. **The app writes only what can be read again.** That leaves out a list whose rows have ranges, letters, types in
   angle brackets or names with letters outside of ASCII, because Bevy's reader refuses the whole file for one. It also
   leaves out a list of things, and an `IndexSet`, which Bevy cannot make from a file. Such a list stays locked in the
   inspector.
4. **A file says all rows or none.** The list of a file takes the place of the whole list that was there, also over that
   of another scene. Single rows have no name that would hold when somebody adds one.
   For the same reason a list counts as one value, with its order, when two versions of a scene are joined
   ([ADR 0059](0059-joining-a-scene-and-its-file.md)).
5. **A row that does not fit is left out, and the log names its place.** An array needs all of its rows, so there the
   whole array is left out.
6. **Only our library makes a list of it.** A game without the library, or with an older one, leaves the list out and says
   so. So when the library of a game is older than the first one that reads lists, no command writes the first list of a
   scene, and the app names the newer library ([#443](https://github.com/Vernum-Projecten/wrensmith/issues/443)).
   Something that is pasted keeps its list, and the app says what the game needs. When nobody knows the version, because
   `Cargo.toml` names a branch or a folder, the list is written and the app says the same.
7. **When Bevy gets a form of its own, that one is written.** The library then reads both, and the app rewrites the lists
   in the step that moves a project to that version of Bevy.
8. **A row is added, moved or removed by a command of its own,** as one step of undo. The other rows keep their text, and
   the comments right above a row and behind it go with it. A comment with an empty line behind it stays. A list that the
   file leaves out is written first, with the rows that it has now. When another scene brings it and left a row out there,
   it is not written. The command names the value of the row that it means, and does nothing when another one stands there
   by now.

## Consequences

- `not_yet` says nothing about a list, because Bevy can read the text. Whether Bevy 0.21 can make the value is another
  question, and without our library it cannot.
- A list of things, `#Door` in a row, still is a form that only we read.
- A reader of the file sees a long name. It says where the form comes from, and a search finds it.

## Alternatives

- **`[a, b]`, as in Rust and in Jackdaw:** it is the shorter form and perhaps the one that Bevy takes. Until then Bevy's
  reader refuses the whole file for it, and it could mean something else there later.
- **A text with the list in it:** Bevy reads it, but nothing in the file tells it from a real text, and names of files and
  things in it are not found.
- **A component for each list:** it would have to know every type with a list, also those of a game.
- **Waiting for Bevy:** [#27302](https://github.com/bevyengine/bevy/issues/27302) is open, and names no form and no version.
