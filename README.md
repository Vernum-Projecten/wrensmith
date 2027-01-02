<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

<div align="center">

<img src="docs/design/brand/icon.svg" alt="Wrensmith logo: a wren standing on an anvil" width="144">

# Wrensmith

**A game editor for Rust and Bevy, with your own AI tool working inside it.**

[![Newest release](https://img.shields.io/github/v/release/Vernum-Projecten/wrensmith?label=release&color=d67a38)](https://github.com/Vernum-Projecten/wrensmith/releases/latest)
[![CI](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/ci.yml)
[![CodeQL](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/github-code-scanning/codeql/badge.svg?branch=main)](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/github-code-scanning/codeql)
[![Quality gate](https://sonarcloud.io/api/project_badges/measure?project=Vernum-Projecten_wrensmith&metric=alert_status)](https://sonarcloud.io/summary/overall?id=Vernum-Projecten_wrensmith)
[![Security rating](https://sonarcloud.io/api/project_badges/measure?project=Vernum-Projecten_wrensmith&metric=security_rating)](https://sonarcloud.io/summary/overall?id=Vernum-Projecten_wrensmith)
[![SLSA Build Level 3, from 0.2.0 on](https://slsa.dev/images/gh-badge-level3.svg "From 0.2.0 on")](docs/guide/install.md#check-a-file)
[![Platforms: Windows, macOS and Linux](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-2a6076)](docs/adr/0027-three-systems.md)
[![Bevy 0.20](https://img.shields.io/badge/Bevy-0.20-2a6076)](https://bevy.org)
[![Licence: MIT or Apache-2.0](https://img.shields.io/badge/licence-MIT%20or%20Apache--2.0-2a6076)](#licence)

[Website](https://wrensmith.eu) |
[Documentation](https://wrensmith.eu/docs/) |
[Screens](docs/design/README.md) |
[Design in Figma](https://www.figma.com/design/PZ2LwzXq6xsdtMZSCGXV0y/Wrensmith--the-editor) |
[Roadmap](docs/roadmap.md) |
[Compared with other engines](docs/comparison.md) |
[Discussions](https://github.com/Vernum-Projecten/wrensmith/discussions)

</div>

![Design of the main window: a bar with the places at the left, the scene tree, a 3D view of an island with creatures, the inspector and the assets](docs/design/scene.jpg)

> [!IMPORTANT]
> Version 0.1.0 is out. [Install it](docs/guide/install.md) on macOS, Windows or Linux, open your Bevy game, look around
> in its scenes and play it. You cannot change a scene with it yet. Windows warns about the download, because it has no signature yet.
> The pictures on this page are drawings of the plan, and [Where it stands](#where-it-stands) says what works today.

## What it will be

Wrensmith is an open source desktop app for people who make their own games in Rust,
in 3D, in 2D or both.
It has the tools you know from other game editors. Claude Code, Codex or Antigravity can
work beside you in the same project, with your own subscription.

- **A full editor.** Build scenes by hand with handles, an inspector and an asset
  browser. Everything works without AI.
- **Select it and say it.** Click anything in the game and tell your AI tool what should change. It knows what you
  clicked.
- **Proof, and a way back.** The agent plays the game and shows pictures, tests and
  changes. You keep the result or go back to the checkpoint before it.
- **Real Rust.** Your game is an ordinary Cargo project. It builds and runs without
  Wrensmith.
- **Blender beside it.** Save a model in Blender and see it in the scene.
- **Private.** No account, no usage data, and no access to your AI password or keys.

It runs on Windows, macOS and Linux, all three from the first release. Do you have a Windows or Linux
computer with a graphics card? [Your help with trying it](https://github.com/Vernum-Projecten/wrensmith/labels/help%20wanted)
is very welcome.

## A look at the design

| | |
| --- | --- |
| ![Design of the code editor with the running game beside it](docs/design/code.jpg)<br>**Code** beside the running game | ![Design of the review screen with pictures before and after a change](docs/design/review-pictures.jpg)<br>**Review** what an agent changed |
| ![Design of the main window with four animals selected, and the values that they share](docs/design/several-things.jpg)<br>**Select** several things and change them together | ![Design of the light and sky screen with the island at sunset](docs/design/light-and-sky.jpg)<br>**Light and sky** for any time of day |
| ![Design of a 2D scene: tunnels under the ground with a red creature](docs/design/scene-2d.jpg)<br>**2D scenes** in the same project | ![Design of the terrain tool: a brush raises the ground of an island](docs/design/terrain.jpg)<br>**Terrain** as a tool in the 3D view |

See [all the screens](docs/design/README.md), or
[look around in them in Figma](https://www.figma.com/design/PZ2LwzXq6xsdtMZSCGXV0y/Wrensmith--the-editor). You can zoom in, and copy what you like.

## Where it stands

| Step | What | State |
| --- | --- | --- |
| Design | Requirements, decisions and screens | Done for the first version, and kept up to date |
| Phase 0 | Small tests of the riskiest parts, such as a Bevy game inside our window | Done |
| 0.1.0 | Open a project and see its scenes | [Out since 1 January 2027](https://github.com/Vernum-Projecten/wrensmith/releases/tag/v0.1.0) |
| 0.2.0 to 0.5.0 | Build a scene by hand, play it, keep it safe, and work with your AI tool | Partly being built |
| 0.6.0 to 0.11.0 | Everything a game needs: add-ons, physics, 2D, Blender, menus, sound, animation and large worlds | Planned |
| 0.12.0 to 0.15.0 | Finished games for Windows, macOS and Linux, and then for the browser, Android, iPhone and iPad | Planned |
| 0.16.0 and 0.17.0 | Working together, computers with ARM, and a guide | Planned |
| 1.0.0 | Stable: all of it is tested and stays compatible | Planned |

The [roadmap](docs/roadmap.md) has all eighteen releases.

What version 0.1.0 has:

- A window with the menus of each system, a light, a dark and a strong contrast theme, and one
  size for the whole interface.
- A list of your projects, and a new project from a template. An existing Bevy project opens after a
  question about trust, and nothing of it runs before you agree.
- A check of the computer that says what is missing and how to install it, on each system.
- The first build of a game, with its progress and a way to stop it, and a button that runs the
  game in a window of its own.
- The main window: panels that you can move, resize and hide, layouts that come back after a
  restart, and a command palette.
- The scenes of a game in tabs with a live 3D view. An engine of its own, on Bevy, draws them, and
  the window stays when that stops. You can move through a scene and only look at it.
- Your theme and size are kept, and windows open where they were.
- After a crash, the next start says so and offers the report. Nothing is sent.
- One running app at a time: a second start brings the first one to the front.
- New versions in the app. It looks once a day, and installs nothing before you agree.

What the code has since then, for 0.2.0:

- Changing a 3D scene by hand. You add shapes, lights and a camera, and move, turn and scale them with handles or the
  arrow keys.
- Undo, redo and save for a scene.

There is no AI tool in it yet. GitHub checks every change on Windows, macOS and Linux. The
[milestones](https://github.com/Vernum-Projecten/wrensmith/milestones) show what is being worked on.
To try the app, [install it](docs/guide/install.md). To start it from its code, follow
[CONTRIBUTING.md](CONTRIBUTING.md).

## Read more

| Document | Answers |
| --- | --- |
| [Requirements](docs/requirements.md) | What must it do, and for whom? |
| [Architecture](docs/architecture.md) | How do the parts fit together? |
| [Decisions](docs/adr/README.md) | Which choices were made, and why? |
| [Interface guide](docs/interface.md) | How does it look and behave? |
| [Engineering guide](docs/engineering.md) | How is the code written and tested? |
| [Threat model](docs/threat-model.md) | What can go wrong, and what protects you? |
| [Reuse map](docs/reuse.md) and [research](docs/research.md) | What do we build on, and what are the sources? |

## Taking part

Ideas and questions are welcome in
[Discussions](https://github.com/Vernum-Projecten/wrensmith/discussions). It helps most
to hear what you miss when you make games with Bevy today. Read
[CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request, and
[SECURITY.md](SECURITY.md) to report a security problem.
[ACCESSIBILITY.md](ACCESSIBILITY.md) says what we aim for and how to report something that
stands in your way.

## Who makes it

[Ruben Talstra](https://github.com/rubentalstra) maintains Wrensmith, and Vernum Projecten B.V. started it. It is free
and open source, and nobody sells it.

## Made with AI

AI writes much of Wrensmith under a person's direction, including the logo and the
drawings on this page. Every issue and pull request names the model that was used. See
the [AI policy](AI_POLICY.md).

## Licence

Your choice of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Files that come from
other projects name their own licence. The planned Blender scripts may need a different
one, see [ADR 0006](docs/adr/0006-blender-as-a-separate-process.md).

Wrensmith builds on [Bevy](https://bevy.org), [GPUI](https://gpui.rs) and
[GPUI Kit](https://github.com/longbridge/gpui-kit). It has no affiliation with those
projects, Blender or any AI vendor.
