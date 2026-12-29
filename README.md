<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# Wrensmith

Wrensmith is a planned open source desktop app for making 3D games in Rust with
[Bevy](https://bevy.org). It puts the game, the scene editor, Blender models and
the AI coding tool you already use in one window. Games stay ordinary Cargo
projects that build and run without Wrensmith.

**Status: design.** This repository holds the blueprint. There is no code yet.

## The idea

1. Create or open a Bevy project.
2. Start Claude Code, Codex or Antigravity in the built-in terminal and sign in
   through that vendor's own login.
3. Ask for a change. The AI edits real Rust code and the scene, builds, plays
   the game, takes a screenshot and reads the errors.
4. Edit the same code in your own editor and the same models in Blender.
5. Go back to an earlier checkpoint when a change was wrong.

macOS and Linux come first, Windows after them.

## The blueprint

| Document | Answers |
| --- | --- |
| [Requirements](docs/requirements.md) | What it must do, and for whom |
| [Architecture](docs/architecture.md) | How the parts fit together |
| [Decisions](docs/adr/README.md) | Which choices were made, and why |
| [Threat model](docs/threat-model.md) | What can go wrong, and the defences |
| [Roadmap](docs/roadmap.md) | The build order, and what each step proves |
| [Research](docs/research.md) | The facts behind the choices, with sources |

## Relation to other projects

Wrensmith plans to build on [Jackdaw](https://github.com/jbuehler23/jackdaw), a
Bevy editor licensed MIT or Apache-2.0. It is an independent project, with no
affiliation to Bevy, Jackdaw, Blender or any AI vendor.

## Taking part

Questions and ideas are welcome in
[Discussions](https://github.com/Vernum-Projecten/wrensmith/discussions). Read
[CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request.

## Made with AI

Much of Wrensmith is written by AI under a person's direction. Every issue and
pull request names the model that was used. See the [AI policy](AI_POLICY.md).

## Licence

[MIT](LICENSE). The planned Blender scripts may need a different licence; see
[ADR 0006](docs/adr/0006-blender-as-a-separate-process.md).
