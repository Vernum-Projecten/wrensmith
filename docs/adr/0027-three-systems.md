<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0027: Windows, macOS and Linux are equal

Status: accepted, 2026-12-29. Replaces the order of systems in
[ADR 0008](0008-platforms-and-signing.md). The way we package and sign macOS and Linux
stays as written there. [ADR 0053](0053-wrensmith-on-arm.md) changed point 5 on 2026-12-31.

## Context

Windows was planned after the first public release. The owner decided that it belongs
beside the others everywhere. Many game makers use it, and support that is added late
costs more, because paths, processes, menus and the terminal all work differently.

What we build on has Windows support according to its documentation: GPUI Kit, Bevy,
Blender, and the library for sharing frames. Claude Code and Codex run on Windows
without a Linux layer. For Antigravity we found no official page yet.

## Decision

1. The first public release is for Windows, macOS and Linux together.
2. CI builds and tests all three from the first crate. A change that breaks one of them
   is not merged.
3. A feature is finished when it works on all three. Development often starts on macOS,
   because that is the owner's computer.
4. Windows gets its own conventions: menus inside the window, the window buttons at the
   right, Control shortcuts, a jump list and the notification area.
5. Windows 11 on x86-64 comes first. Windows on ARM gets a version of its own with 0.17.0
   ([ADR 0053](0053-wrensmith-on-arm.md)).
6. The installer will be signed, but not yet. The owner decided on 2026-12-29 that this
   work comes much later, because there is no Windows certificate. How it works is in the
   [research](../research.md#signing-on-windows). Until then, test builds for Windows are
   unsigned and say so.

## Consequences

- Windows shows "Windows protected your PC" for an unsigned test build. The tester has to
  choose "Run anyway", and a managed company computer may refuse.
- Signing has to be arranged before the first public release, or the owner decides then
  to release without it. A signed new program can also show a warning at first.
- Someone needs a Windows computer with a graphics card for the tests that CI cannot do, and the same
  for Linux. The owner decided on 2026-12-30 to ask others for this help. It has to be done for 1.0.0,
  and no earlier release waits for it. Until then each release says that only the computers of GitHub
  tried it on Windows and Linux.
- The pseudo-terminal, private channel, file locks and long paths need Windows versions
  and tests from the start.
- Phase 1 becomes larger, and Phase 4 smaller.
