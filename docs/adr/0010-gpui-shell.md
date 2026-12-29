<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0010: Build the interface with GPUI, and run Bevy beside it

Status: proposed, 2026-12-29. Spikes S1 and S2 decide.

## Context

The app has to look and feel excellent. Most of it is text: a terminal, a
project list, file differences, errors, a scene tree and an inspector. It also
needs a live 3D view drawn by Bevy.

## Options

| Option | Strong at | Weak at |
| --- | --- | --- |
| GPUI with GPUI Kit | Text, speed and polish. Proven by the Zed editor on macOS and Linux. More than 60 ready components, with docking, trees and diffs | The 3D view has to be brought in from Bevy. Young public API |
| Bevy UI with Jackdaw's panels | The 3D view is already there, and so are the panels | Jackdaw's colours are constants in its source, its source notes that `bevy_ui` cannot blur a backdrop, and a terminal has to be drawn from scratch |
| Tauri | Web design tools and ready terminal widgets | A web view per system, and the 3D view is hard to place inside it |
| egui | Quick tools, easy with Bevy | A polished, distinct look takes much custom work |
| Iced, Slint | Capable general toolkits | No clear gain over GPUI for this app |

## Decision

Two programs that look like one app:

- **The shell** is a GPUI app on GPUI Kit 1.2.0. It draws every panel, menu and the terminal.
- **The engine** is a Bevy process of our own
  ([ADR 0013](0013-own-engine.md)). It has no window.
  It draws the 3D view, sends the frames to the shell and receives input.

The game already works this way in Jackdaw: it runs without a window and sends
frames over a local channel. S1 tests this for the
editor's 3D view.

Frames first travel through main memory, which works the same on every system.
Sharing them on the graphics card comes later if measurements ask for it. GPUI
0.3.0 accepts such shared frames on macOS only.

## Consequences

- Wrensmith gets its own look, and a crash in the engine leaves the shell and
  the AI terminal running.
- The shell does not depend on a Bevy version. One shell can start the engine
  that matches a project.
- The scene tree and inspector are built again in GPUI, using data from the
  engine. This is the largest extra cost.
- Sending frames costs time. A 3200 by 2000 view at 60 frames per second is
  about 1.5 GB each second. S1 measures the delay.
- GPUI and GPUI Kit are under Apache-2.0, which fits beside MIT code. Zed's own
  terminal code is GPL and is not copied.

If the engine cannot run without a window or the delay is too high, the fallback
is one Bevy app with a Wrensmith theme.
