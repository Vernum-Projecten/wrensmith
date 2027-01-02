<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Reuse map

What already exists for each part of Wrensmith, checked on 2026-12-29.
[ADR 0014](adr/0014-reuse.md) has the rules for copying. "Read" means that only
the documentation and structure were looked at. What is copied stands under "Copied".

## Best starting points

Bevy itself comes first, see the list in [ADR 0024](adr/0024-bevy-first.md). This table
holds what Bevy does not have.

| Part | Start from | Licence | Why |
| --- | --- | --- | --- |
| Terminal panel | [condr](https://github.com/condrdev/condr) `6c9b379`: `condr-gui/src/terminal_element`, `condr-core/src/terminal`, `condr-ghostty-vt` | Apache-2.0 | GPUI Kit 1.2 like us, on macOS, Linux and Windows. Has input methods, images, search and mouse support |
| Finding AI CLIs and their status | condr: `condr-core/src/agent` | Apache-2.0 | One file per CLI, with Claude Code and Codex. Finds them without running them |
| Tasks, proof and changes | bunshn and [hutan](https://github.com/robertt3kuk/hutan) `e0648e9` | Apache-2.0 | Threads with approvals, changes per turn and recorded evidence |
| Menus | [sheprd](https://github.com/sheprd-labs/sheprd) `56da49d8`: `sheprd-gpui/src/menus` | Apache-2.0 | System menus and a menu bar inside the window |
| Bevy without a window, on the GPU of GPUI | [gpui_interop](https://github.com/bite-gpui/gpui_interop) `bb85925`: `examples/interop_bevy` | Apache-2.0 | Shows Bevy 0.20 inside GPUI, with measurements |
| Installers, signing, notarization | [herdr-app](https://github.com/herdrdev/herdr-app) `51704c8`: `scripts/mac-sign`, `scripts/mac-dmg`, `scripts/install-linux` | Apache-2.0 | A working release route for macOS and Linux |
| Code editor | [GPUI Kit](https://github.com/longbridge/gpui-kit) `22f7e12`: `examples/editor` | Apache-2.0 | Shows how to connect completion, errors and hover help. `rust-analyzer` runs as its own process |
| Components, docking, diffs, themes | [GPUI Kit](https://github.com/longbridge/gpui-kit) | Apache-2.0 | The base of the shell, for now from [one commit](engineering.md#gpui-kit-from-one-commit) |
| Scene files | Bevy's own reader for `.bsn` ([#26043](https://github.com/bevyengine/bevy/pull/26043)), see [ADR 0041](adr/0041-no-jackdaw.md) | MIT or Apache-2.0 | Our `wrensmith_bsn` is held against it ([ADR 0042](adr/0042-scene-document.md)). The engine uses it through `wrensmith_scene` |

## Worth reading for ideas

| Project | Licence | For |
| --- | --- | --- |
| [hutan](https://github.com/robertt3kuk/hutan) | Apache-2.0 | Showing what an AI did, and approvals. macOS only |
| [gentle-shell-gpui](https://github.com/Gentleman-Programming/gentle-shell-gpui) | MIT | A workspace with agents, files, Git and previews |
| [Pomelo](https://github.com/HaiwenZhang/Pomelo-Desktop) | Apache-2.0 | A 3D view with orbit, picking and display settings in GPUI Kit. It uses a changed GPUI |
| [Jackdaw](https://github.com/jbuehler23/jackdaw) | MIT or Apache-2.0 | How another editor for Bevy solves handles, brushes and play mode. Only for ideas ([ADR 0041](adr/0041-no-jackdaw.md)) |
| [Renzora](https://github.com/renzora/engine) `a5f4e40c` | MIT or Apache-2.0 | How another editor made with Bevy plays a scene and shares a game. Only for ideas |
| [GPUI Kit showcase](https://gpui-kit.com/apps/) | Varies | More apps to look at |

## Not to copy

| Project | Licence |
| --- | --- |
| Zed's own crates outside GPUI | Mostly GPL-3.0 |
| [FundaCAD](https://github.com/Paraxdev/FundaCAD), a CAD app in GPUI | AGPL-3.0 |
| [farcaster](https://github.com/behzade/farcaster), an agent workspace | GPL-3.0 |
| [bevy-gpui](https://github.com/r4ai/bevy-gpui), Bevy in GPUI | No licence found |

## Copied

| What | From | Licence | Where, and what changed |
| --- | --- | --- | --- |
| The reader for `.bsn` | [Bevy](https://github.com/bevyengine/bevy) `81f4402854f2e427bcf88b110123ba84e07c5457`, `crates/bevy_bsn` | MIT or Apache-2.0 | `crates/wrensmith_bsn/tests/it/bevy_bsn`, only in tests. Paths to modules, the form and two notes. It goes when Bevy 0.21 has the crate |
| 46 scenes | [#24233](https://github.com/bevyengine/bevy/pull/24233) of Bevy at `1eee5d4630f2e1d50380f00c32e15b39b779529b` | MIT or Apache-2.0 | `crates/wrensmith_bsn/tests/scenes`, unchanged |
| The grid on the ground | [Bevy](https://github.com/bevyengine/bevy) 0.20.1, `crates/bevy_dev_tools/src/infinite_grid.wesl` | MIT or Apache-2.0 | `crates/wrensmith_engine/src/show/grid.wesl`. It is a material, its lines follow the height of the camera, and a view from the side gets an upright grid |

## Looked at for scenes

Read on 2026-12-30.

| Part | Used | Not used, and why |
| --- | --- | --- |
| Reading `.bsn` | Our own, held against the reader of Bevy | The reader of Bevy itself drops comments and places, and has no limits ([ADR 0042](adr/0042-scene-document.md)) |
| Letters of a name | `unicode-ident`, which `syn` and so the macro `bsn!` use | |
| A tree that keeps every byte | Our own | [`rowan`](https://docs.rs/rowan) 0.17 and `tree-sitter` 0.27 hold a node for each sign, and the edits would still be ours |
| Undo | Our own (ADR 0041) | [`undo`](https://docs.rs/undo/0.52.0/undo/) 0.52, of March 2025, has a list, merging and a limit for the number of steps. It has no author, no list of what changed and no limit for memory, and those are the work |
| Recovery data | `rmp-serde` and `sha2`, which we had | |

## Looked at for opening and building a project

Read on 2026-12-30. No code was copied.

| Part | Used | Not used, and why |
| --- | --- | --- |
| `Cargo.toml` | `toml_edit`, which we had | `cargo_toml` 1.0 refuses the whole file for one value that it does not know. We need a few fields, also from a project for a later Cargo |
| `Cargo.lock` | `toml_edit` and `semver` | `cargo-lock` 11 also refuses what it does not know. We need three fields of a few packages |
| Members of a workspace | `glob`, for the same patterns as Cargo | `cargo metadata` can start a program that the project names |
| Settings of Git | `gix-config` | `git config` is Git, which may not run before trust |
| The owner of a repository | On Windows `gix-sec`, which follows the rules of Git. On macOS and Linux the standard library and `nix` | `gix-sec` there reads `SUDO_UID` for every user, and Git only for the administrator. `windows-permissions` 0.2.4 and `windows-acl` 0.3.0 had their last release in 2021 |
| Messages of a build | `cargo_metadata`, which the Cargo Book names | |
| Finding Visual Studio | `vswhere`, from Microsoft | `find-msvc-tools` of the Rust project starts `vswhere` itself, and only `wrensmith_process` may |
| Rules for names | The lists of `cargo new`, written again | `cargo-util-schemas` has only the check of the signs. The lists stand inside Cargo itself |
| Templates in the app | `include_bytes!` and a build script of 50 lines | `include_dir` 0.7.4 had its last release in June 2024, and does not notice a new file on the stable compiler |
| The start of a game | The examples of Bevy 0.20.1, for the form of the code | `bevy_new_2d` and `bevy_new_3d` are whole games with menus and sounds, and need `cargo generate` |

## Looked at for checkpoints

Read on 2026-12-30. No code was copied.

| Part | Used | Not used, and why |
| --- | --- | --- |
| The store | Plain files and the standard library, which shares the room of a copy on APFS, Btrfs and XFS | A Git store, as [bunshn](https://github.com/Bunshn/bunshn) and Cline have it. ADR 0007 has the reasons and the times |
| | | `gix` 0.91 and `rustic_core` 0.15. ADR 0007 says what each would save. `rustic_core` keeps a changed model in far less room |
| | | `redb` 5.0.1 and SQLite: one file for everything, which nobody can read without them, and large models do not belong in them |
| Rules of `.gitignore` | `ignore`, from ripgrep | `git check-ignore` is Git. A test compares both |
| Finding the files | Our own walk | The one of `ignore` does not say what it leaves out, and we need that with the reason |
| Exchanging two files, and a name that is never replaced | `rustix` on macOS and Linux, `winsafe` on Windows, both in `Cargo.lock` before | [`renamore`](https://crates.io/crates/renamore) 0.3.2 does only the second, and had its last release in July 2023. `atomicwrites` 0.4.4 has no exchange either |
| Attributes of files | Nothing, and ADR 0007 says so | [`xattr`](https://crates.io/crates/xattr) 1.7.0 reads and writes them on macOS and Linux. Each file would need another question to the system |
| Reading a changed file | The rule of Git for its index, with our own list | `gix-index` reads the index of the user, which says nothing about files that Git does not track |

## Looked at for Git in the app

Read on 2026-12-30. No code was copied.

| Part | Used | Not used, and why |
| --- | --- | --- |
| Everything in a repository | The installed Git, 2.34 or newer | `gix` 0.91.0 cannot push. `git2` 0.22.0 holds libgit2, which is GPL-2.0 with a linking exception, runs no hooks by itself and has no Git LFS |
| The state and the changes | The formats that Git promises to keep: `status --porcelain=v2 -z`, `diff-index` with patches, `for-each-ref --format` | `gix-status` would be a second opinion about filters, ends of lines and ignored files |
| Questions for a password | `GIT_ASKPASS`, `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE` | A terminal of our own around Git. It would have to guess questions from text |
| A hook that failed | `GIT_TRACE2_EVENT`, which names it with its code | The words of Git, which do not say it |
| Rules for the name of a branch | The list of `git check-ref-format`, written again | Starting Git for each letter that somebody types. A random test holds ours against the real one |

## What this changes

- **Terminal:** condr uses Ghostty's terminal core, which needs the Zig compiler to
  build. `alacritty_terminal` is the plain Rust choice, and spike S2 chose it. The terminal is
  built on it (ADR 0043), and holds no code of condr.
- **3D view:** `gpui_interop` shares frames on the graphics card on Linux and
  Windows and has no macOS support yet. It needs a changed GPUI. GPUI itself
  accepts shared frames on macOS. S1 starts with copying through memory, which
  works everywhere, and measures whether more is needed.
- **AI status:** condr adds a small hook to a CLI so that it reports what it does.
  Wrensmith asks first, as for MCP files (AI-10).
