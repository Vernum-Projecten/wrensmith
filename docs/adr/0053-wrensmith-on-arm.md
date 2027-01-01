<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0053: Wrensmith on ARM: Apple Silicon now, Windows and Linux with 0.17.0

Status: accepted, 2026-12-31, by the owner. Nothing was built or run for Windows or Linux on ARM yet. Replaces point 5 of
[ADR 0027](0027-three-systems.md).

## Context

The first release is for macOS on Apple Silicon, and for Windows and Linux on x86-64. The owner asked for ARM.

Rust supports both systems on ARM in its highest tier. By reading our `Cargo.lock`, nothing stops a build. GitHub has computers for both, which are free for
a public repository. Blender, Claude Code and Codex exist for Windows on ARM. For Linux on ARM, Blender has no download.

The obstacle is the picture. On Snapdragon computers Bevy 0.20.1 loses solid things or stops the graphics card
([bevy#24777](https://redirect.github.com/bevyengine/bevy/issues/24777)). Our version for x86-64 runs there through the emulation of Windows, with the same
graphics driver, so it probably has the fault too. The [research](../research.md#wrensmith-on-arm) has the sources.

## Decision

1. **On macOS, Wrensmith supports Apple Silicon only.**
2. **Our engine switches two parts of Bevy off on Qualcomm graphics:** GPU preprocessing and indirect drawing. GPU clustering, the third part that has to be off
   there, is off on every computer for [another reason](../research.md#why-gpu-clustering-is-off). The two go away when Bevy or the driver is repaired. It comes with 0.1.0, because the version for x86-64 runs there too
   ([#341](https://github.com/Vernum-Projecten/wrensmith/issues/341)).
3. **Both systems are built and tested on ARM at night and before a release,** from 0.7.0
   ([#342](https://github.com/Vernum-Projecten/wrensmith/issues/342)). A pull request does it only when it touches
   packaging or code for one system.
4. **Windows on ARM gets a version of its own with 0.17.0,** with a signature as the other one has. Its tests run on the ARM computers of GitHub. When nobody has
   tried it on a real computer by then, the download says so. **Linux on ARM follows it.**
5. **The names of the packages are fixed:** `-windows-arm64.msi`, `-linux-aarch64.AppImage` and `_arm64.deb` behind the version. Both installers for Windows have one
   UpgradeCode, so one takes the place of the other.
6. **A copy for x86-64 on an ARM computer offers the ARM version.** Without this it would ask for x86-64 for ever.
7. **A Raspberry Pi and similar small computers are not supported.**

## Consequences

- The computers of GitHub have no such graphics card, so they cannot show the fault of point 2. A person with a Snapdragon computer can help us, and nothing waits for it.
- Without those parts of Bevy the processor has more to do for each picture on that hardware.
- Our compiler for DirectX 12 needs a second build, with the installer for ARM ([ADR 0040](0040-directx-compiler.md)).
- One night adds about 10 jobs, and about 70 minutes of computers when they are as fast as the present ones.

## Alternatives

- **Both in every pull request.** It costs no money, and gives two more systems that can fail and make people wait.
- **Leave Windows on ARM to the emulation.** The app would work. The compiler of a game would be translated too when it is the one for x86-64.
- **Linux on ARM first.** It is easier to build, and it has no Blender.
