<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# What Wrensmith is

Wrensmith is an open source desktop app for people who make their own games, in 3D, in 2D or
both. The games
are written in Rust with the [Bevy](https://bevy.org) engine.

It has what you know from other game editors: a 3D view, a list of everything in the scene,
an inspector for values, an asset browser and a play button. An AI tool that you already
use can work in the same project, with the same tools as you.

> **Version 0.1.0 is out.** [Install it](guide/install.md), look around in the scenes of your project and play your
> game. Changing a scene comes in 0.2.0. These pages also describe the plan. Where something was tested, the page says so.

## Who it is for

- You have an idea for a game and want to see it move soon.
- You know Rust, or want to learn it while you make something.
- You want to own your files, and to be able to stop using the editor at any time.

You need no AI to use it. Everything can be done by hand.

## What it is made of

| Part | What it does |
| --- | --- |
| The app | The windows, panels and menus |
| Your game | A normal Bevy project, running in its own process inside the 3D view |
| Your AI tool | Runs in a terminal in the app, with your own account |
| Our MCP server | Gives the AI tool safe ways to look, play, measure and change |
| Checkpoints | Bring the whole project back to an earlier moment |

If your game crashes, the app stays open.

## Read on

- [Your first scene](guide/first-scene.md)
- [How you will work with it](guide/how-you-work.md)
- [Using your own AI tool](guide/your-ai-tool.md)
- [Questions and answers](guide/questions.md)
- [Settings, and where the app keeps its files](settings.md)
- [What comes when](roadmap.md)
