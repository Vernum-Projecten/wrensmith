<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

<img src="docs/design/brand/icon.svg" alt="A wren standing on an anvil" width="96">

# Wrensmith

Wrensmith is a planned open source desktop app for making 3D games in Rust with
[Bevy](https://bevy.org). It is a full game editor, with a scene tree, a 3D
view, an inspector and an asset browser, and your own AI coding tool works inside it.
Select anything and say what should change, or change it by hand. Games stay ordinary Cargo
projects that build and run without Wrensmith.

**Status: design.** This repository holds the blueprint. There is no code yet.

## The idea

1. Create or open a Bevy project.
2. Start Claude Code, Codex or Antigravity in the built-in terminal and sign in
   through that vendor's own login.
3. Give it a task. The agent edits real Rust code and the scene, builds, plays the
   game and brings back proof: pictures, test results and the changes.
4. Play the result. Point at something to ask for a change, or tune it yourself.
5. Accept it, or go back to the checkpoint before it.
6. Change code in the built-in editor beside the running game, or in any other
   editor. Models stay editable in Blender.

macOS and Linux come first, Windows after them.

## The blueprint

| Document | Answers |
| --- | --- |
| [Requirements](docs/requirements.md) | What it must do, and for whom |
| [Architecture](docs/architecture.md) | How the parts fit together |
| [Interface guide](docs/interface.md) | How it looks and behaves |
| [Screen designs](docs/design/README.md) | Pictures of every planned screen |
| [Engineering guide](docs/engineering.md) | How the code is written, tested and kept healthy |
| [Decisions](docs/adr/README.md) | Which choices were made, and why |
| [Threat model](docs/threat-model.md) | What can go wrong, and the defences |
| [Roadmap](docs/roadmap.md) | The build order, and what each step proves |
| [Reuse map](docs/reuse.md) | Existing work to build on, and its licences |
| [Research](docs/research.md) | The facts behind the choices, with sources |

## Relation to other projects

Wrensmith is its own product, built on [Bevy](https://bevy.org) and
[GPUI](https://gpui.rs). It reuses proven open source parts where the licence
allows it, and the [reuse map](docs/reuse.md) credits them. It has no affiliation
with those projects, Blender or any AI vendor.

## Taking part

Questions and ideas are welcome in
[Discussions](https://github.com/Vernum-Projecten/wrensmith/discussions). Read
[CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request.

## Made with AI

Much of Wrensmith is written by AI under a person's direction. Every issue and
pull request names the model that was used. See the [AI policy](AI_POLICY.md).

## Licence

Your choice of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Files that come
from other projects name their own licence. The planned Blender scripts may need a different licence; see
[ADR 0006](docs/adr/0006-blender-as-a-separate-process.md).
