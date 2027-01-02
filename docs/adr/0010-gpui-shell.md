<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0010: Build the interface with GPUI, and run Bevy beside it

Status: accepted, 2026-12-29, on the results of spikes S1 and S2 on macOS. It is decided again
if the [checks on Windows and Linux](https://github.com/Vernum-Projecten/wrensmith/issues/83) fail.

## Context

The app has to look and feel excellent. Most of it is text: a terminal, a
project list, file differences, errors, a scene tree and an inspector. It also
needs a live 3D view drawn by Bevy.

## Options

| Option | Strong at | Weak at |
| --- | --- | --- |
| GPUI with GPUI Kit | Text, speed and polish. Proven by the Zed editor. More than 75 ready components, with docking, trees and diffs | The 3D view has to be brought in from Bevy. Young public API |
| Bevy UI with Jackdaw's panels | The 3D view is already there, and so are the panels | Jackdaw's colours are constants in its source, its source notes that `bevy_ui` cannot blur a backdrop, and a terminal has to be drawn from scratch |
| Tauri | Web design tools and ready terminal widgets | A web view per system, and the 3D view is hard to place inside it |
| egui | Quick tools, easy with Bevy | A polished, distinct look takes much custom work |
| Iced, Slint | Capable general toolkits | No clear gain over GPUI for this app |

## Decision

Two programs that look like one app:

- **The shell** is a GPUI app on GPUI Kit, for now from
  [one commit](../engineering.md#gpui-kit-from-one-commit). It draws every panel, menu and the terminal.
- **The engine** is a Bevy process of our own
  ([ADR 0013](0013-own-engine.md)). It has no window.
  It draws the 3D view, sends the frames to the shell and receives input.

The game already works this way in Jackdaw: it runs without a window and sends
frames over a local channel. S1 tests this for the
editor's 3D view.

Frames first travel through main memory, which works the same on every system
([ADR 0037](0037-pictures-without-shared-memory.md) says how).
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

## What S1 measured on macOS

Measured on 2026-12-29 on an Apple M5 Pro with 48 GB, a development build and a scene
with 12 simple creatures. Windows, Linux and a large scene still have to be measured.

| Picture | Game makes | Window draws | Input to picture, middle | Slowest 5% take more than |
| --- | --- | --- | --- | --- |
| 1280 by 800 | 60 a second | 56 a second | 12 ms | 27 ms |
| 3200 by 2000 | 59 a second | 55 a second | 16 ms | 41 ms |

- The time runs from sending the input to having the new picture in the window's hands.
  The time until the screen shows it is not in it. The slowest single one took 127 ms.
- Copying a picture out of shared memory took 0.07 ms and 0.47 ms. Main memory is fast
  enough on this computer.
- GPUI slows a window that is not in front to 30 pictures a second. The setting is
  `inactive_frame_interval`. Wrensmith turns the limit off while a game plays.
- After a crash of the game the window stayed, and the game ran again within 0.5 seconds.

## What the app needs now

Measured on 1 January 2027 on the same computer, in a release build of main 58292139 with the repair of #363. Other programs ran, with a
load of 4 to 7. The time runs from the pointer to the drawn window, so through the app and the engine. Two rounds:

| View, in pixels | Pictures a second while it moves | Middle | Slowest 5% take more than | The same while the app is busy |
| --- | --- | --- | --- | --- |
| 1538 by 776 | 115 and 113 | 11.0 and 11.7 ms | 16.0 and 16.1 ms | 93 and 92 a second, 11.3 and 11.1 ms |
| 3676 by 1952 | 112 and 113 | 17.8 and 23.3 ms | 26.9 and 27.6 ms | 85 and 89 a second, 22.4 and 22.7 ms |

- A view at rest makes no picture.
- Single pictures took much longer: up to 175 ms, and up to 347 ms while the app was busy.
- Windows and Linux have a check of their own, [#83](https://github.com/Vernum-Projecten/wrensmith/issues/83).

## What costs nothing

- A question of the app that only reads a scene or the view makes no picture, and saving makes none
  either. Until 31 December 2026 each one made three.
- Nothing in the app waits for the engine on the thread of the window. A test holds this: it does
  thousands of things in the app while the engine hangs (`tests/it/scenes/held.rs`).
- `cargo run -p wrensmith --release --example pictures -- --speed view` times the whole way from the pointer
  through the app and the engine to the drawn window. It needs the release build of the engine.

If the engine cannot run without a window or the delay is too high, the fallback
is one Bevy app with a Wrensmith theme.
