<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0012: A versioned protocol between processes

Status: accepted, 2026-12-29, on the results of spike S1 on macOS. It is decided again if the
[checks on Windows and Linux](https://github.com/Vernum-Projecten/wrensmith/issues/83) fail.
[ADR 0037](0037-pictures-without-shared-memory.md) has the way for pictures, the encoding and the
numbers. `wrensmith_link` is built, and the engine and the app that use it are not.

## Context

The shell, the engine and the MCP server are separate programs. ADR 0010 lets one
shell work with engines for different Bevy versions, so both sides need a stable
agreement.

## Decision

- All messages are Rust types in `wrensmith_link`, which depends on neither GPUI
  nor Bevy.
- A connection opens with a handshake that carries the protocol version, the
  engine's Bevy version and its abilities. A mismatch is explained to the user.
- The app listens and the engine connects. The engine names its protocol, which has one number. When
  the app has another one, both say that they do not fit together. The abilities are the questions
  that the engine can answer. A new question needs no new number, and a change of a message does.
  The rules are in the code, in `message/mod.rs`. Two versions that understand each other come with 1.0.0
  ([ADR 0058](0058-no-old-versions-before-stable.md)). 0.1.0 is the one version that cannot read the greeting of
  a later one, and a later one cannot read its.
- Requests carry an id and get exactly one answer: a result, a typed error or a
  time limit. Events go one way.
- Commands and events use one channel. Frames use another, where only the newest
  frame waits.
- The channel is a Unix socket, or a named pipe on Windows, which only the user
  can open. A one-time token is passed when the process starts, through its standard input:
  arguments and environment variables can be seen in a list of processes.
- Every message is checked on arrival: size, version, ids and paths.
- Recorded messages are tests, so none changes without the number.

## Consequences

- The engine can crash, restart or be replaced while the shell keeps running.
- Scene data is copied between processes, so large scenes load in parts.
- S1 on macOS used one channel for messages and shared memory with three pictures for the
  frames. Selecting, moving, changing values and keys all worked over it. The test used a
  local network port with a token and plain JSON. ADR 0037 replaces all three.
- Version 0.1.0 has the separate engine process. People edit a scene by hand in it, also when
  the game does not run or does not compile, so a small plugin inside the game is not enough.
- Jackdaw has its own protocol for the game. S1 worked with messages of our own, so Wrensmith
  uses those.
