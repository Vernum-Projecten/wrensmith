<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0038: How a project is looked at, trusted, made and built

Status: accepted, 2026-12-30

## Context

A project that you download can run programs as soon as a tool looks at it. Cargo reads
`.cargo/config.toml`, `rustup` reads `rust-toolchain.toml`, `rust-analyzer` starts Cargo by itself,
and Git runs hooks and filters. Even `cargo metadata` can start a program that the project names.
The app has to say what is in a folder before anyone trusts it (PRJ-4, GIT-6).

[ADR 0032](0032-fixed-from-the-first-release.md) says that trust belongs to an id and a full
folder. It left open what happens when the files change afterwards.

## Decision

### Looking

1. Before trust the app only reads files. It reads `Cargo.toml` and `Cargo.lock` with `toml_edit`,
   the parser that Cargo uses, and Git's settings with `gix-config`. No program starts.
2. Nothing outside the folder is read through a link or a path that the project names. The
   settings files that Cargo and `rustup` find in the folders above are the exception, because
   those tools read them too.
3. A folder that belongs to a workspace higher up is opened from there. The app offers it.

### Trust

4. **Trust is a type.** `TrustedProject` is the proof, and only the file with your answers makes
   one. `wrensmith_process` runs a program in a project only with that proof, so forgetting to ask
   does not compile.
5. **The answer lies outside the project,** in `trust.toml` in the data folder. A copy, a clone, a
   moved folder and another project in the same place are asked about again. When you trust a
   project without an id, the app writes one into its `wrensmith.toml`.
6. **What asks again after a change:**

   | What changed | What the app does | Why |
   | --- | --- | --- |
   | Settings of Cargo, `rustup` or `rust-analyzer` that decide which programs start, also in a folder above | Asks again | They start something that is no code of the game, rarely change, and take seconds to read |
   | An adapter for an AI tool | Asks again | It names a program to start |
   | The code, its build scripts and macros | Nothing | They change all day, and can do nothing that the game itself cannot do |
   | A file for an AI tool | Reports a new one that can start programs, without a question | The tools write these files while they work, and ask themselves |
   | Settings and hooks of Git | Nothing | They never come with a pull. They come with a copied folder, and a copy is asked about |

   A question that comes too often is answered without reading. So the app asks only where the
   answer says something new.
7. A setting of Cargo that we do not know counts as one that can start a program. A later Cargo can
   add one, and then it shows.
8. The app looks at these settings again just before each build.
9. Adapters of a project lie in the folder `wrensmith-adapters`, one TOML file each. They do not lie
   in `.wrensmith`, which Git ignores and which you can delete.

### New projects

10. A template is a folder with a description and files. A new folder is a new template, without a
    change in the code. The first two are an empty 3D game and an empty 2D game, as ordinary Bevy
    code. Templates with scenes follow when the scene format is chosen.
11. A project is written into a hidden folder beside its place and then gets its name. So there is
    a whole project or none.
12. A name follows `cargo new`, and has to work on all three systems.
13. The version of Bevy stands in one place in our code. The templates and the check of an opened
    project both take it from there. A new project gets no `Cargo.lock`, so its first build takes
    the newest versions that fit. The run at night builds every template and finds one that broke.
14. What a template puts in your project is yours. It is under CC0-1.0, MIT or Apache-2.0, at your
    choice, so it asks nothing of your game.

### Building

15. `wrensmith_build` is a crate of its own. It runs programs, and `wrensmith_project` must not
    know the crate that starts them.
16. The compiler's messages come from the JSON that Cargo promises. No message says how many parts
    there are, so that number comes from Cargo's progress bar. If a later Cargo draws it in another
    way, the app shows the finished parts without a total.
17. The app installs nothing. It tells `rustup` not to download a missing toolchain, and shows the
    official page or command.

## Consequences

- Code that you pull into a trusted project runs without a new question, as in other editors.
- The check of a downloaded project sees its own build scripts and macros. Those of the crates it
  downloads are not looked at, and the question has to say so.
- A project in the middle of a merge conflict in `wrensmith.toml` is asked about again, because its
  id cannot be read.
- Changing a harmless setting of Cargo that we do not know asks once more.
- `gix-config` brings about 25 small crates of the same project along.

## Sources

Read on 2026-12-30:
[Cargo configuration](https://doc.rust-lang.org/cargo/reference/config.html),
[Cargo for other tools](https://doc.rust-lang.org/cargo/reference/external-tools.html),
[toolchain files of rustup](https://rust-lang.github.io/rustup/overrides.html),
[settings of rust-analyzer](https://rust-analyzer.github.io/book/configuration.html),
[setup of Bevy](https://bevy.org/learn/quick-start/getting-started/setup/). The
[research](../research.md#opening-making-and-building-a-project) has the rest.
