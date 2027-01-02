<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# What we know about Bevy

[ADR 0036](../../docs/adr/0036-follow-bevy.md) says why this exists.

| File | Holds | Written by |
| --- | --- | --- |
| `parts.toml` | The plain name, group and first values of every part that a person sees, on which thing it works, and the list of what Bevy keeps for itself | A person |
| `not-in-view.txt` | The parts of `parts.toml` that the 3D view is built without. The window "Add component" goes by it | A person, from what the test of the engine prints |
| `curves.toml` | How each ready curve goes, for its picture in the inspector, and our name for it | A person, from what the test `the_ready_curves_go_as_those_of_bevy` of the engine prints |
| `features.toml` | The features of Bevy that our tool is not built with, each with a reason. A game may use each of them | A person |
| `<version>.json` | Every public component, resource and asset of that version, with values and start values. `unlisted` holds what we read from the source | `save` |
| `moves/<version>.toml` | How a project comes along to that version | A person |

```sh
cd tools/bevy-values
cargo run --locked -- check                    # everything agrees, and each change has a rule
cargo run --locked -- save                     # write the file of a new version
cargo run --locked -- compare 0.20.1 0.21.0    # what changed, and what has no rule yet
```

## When a new Bevy comes out

1. Raise the version in `tools/bevy-values/Cargo.toml` and run `save`. Keep the old file, because
   the check compares each version with the one before.
2. Run `check`. Give every new part a name and a group in `parts.toml`, or put it in
   `inside_bevy`. Use every new feature in `tools/bevy-values/Cargo.toml`, or give a reason in
   `features.toml`. Run `save` again, because the file marks the parts of our list.
   "`read` is wrong" for a part that `wrensmith_loader` adds says that Bevy lists it now. Take it out of
   `crates/wrensmith_loader/src/parts/` then, and its `read` and `loader` out of `parts.toml`.
   When the engine fails in `the_parts_that_the_view_is_built_without_are_in_the_list`, put what it prints into
   `not-in-view.txt`.
3. Run `cargo run --locked --bin prove`. It starts a small game with each part. What it needs to know stands in
   `tools/bevy-values/prove.toml`, and every new part needs its place there. `--bin prove only <name in Bevy>` judges
   one part, or a few.
4. Run `compare`. Write a rule for each line until none is left. The guides of Bevy say what a
   change means. They are in the `bevy` package, in `_release-content/migration-guides`.
5. Open the scenes that we keep for tests, made with the old version, and compare the pictures.

## Names and the search

Our names are plain words, and many people know the word of Bevy. So the search of "Add component" has to look in both,
with the name of Bevy split into words. Then "bloom" finds `Bloom`, "decal" finds `ForwardDecal`, and "ambient
occlusion" finds `ScreenSpaceAmbientOcclusion`.

## Rules in `moves`

```toml
[[renamed]]          # a type with a new name
old = "bevy_render::sync_world::MainEntity"
new = "bevy_extract::sync_world::MainEntity"

[[field]]            # a value or a choice with a new name
type = "a::Lamp"
old = "power"
new = "intensity"

[[gone]]             # not there any more
type = "a::Old"
say = "What a person reads about it."

[[changed]]          # another type or meaning
type = "a::Lamp"
field = "colour"
say = "What a person reads about it."

[[start]]            # another start value
type = "a::Lamp"
field = "intensity"
say = "Lamps start weaker now."
```

A `changed` rule with `field = "brings a::B"` is about a part that it brought along, and one with
`field = "needs c"` about a feature that it needs now. A rule that settles
nothing is an error, and so is a new name that is not in the new version.
