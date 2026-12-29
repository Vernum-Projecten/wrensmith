<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0012: A versioned protocol between processes

Status: accepted, 2026-12-29, on the results of spike S1 on macOS. It is decided again if the
[checks on Windows and Linux](https://github.com/Vernum-Projecten/wrensmith/issues/83) fail.

## Context

The shell, the engine and the MCP server are separate programs. ADR 0010 lets one
shell work with engines for different Bevy versions, so both sides need a stable
agreement.

## Decision

- All messages are Rust types in `wrensmith_link`, which depends on neither GPUI
  nor Bevy.
- A connection opens with a handshake that carries the protocol version, the
  engine's Bevy version and its abilities. A mismatch is explained to the user.
- Requests carry an id and get exactly one answer: a result, a typed error or a
  time limit. Events go one way.
- Commands and events use one channel. Frames use another, where only the newest
  frame waits.
- The channel is a Unix socket, or a named pipe on Windows, which only the user
  can open. A one-time token is passed when the process starts.
- Every message is checked on arrival: size, version, ids and paths.
- Recorded messages from each released version are tests.

## Consequences

- The engine can crash, restart or be replaced while the shell keeps running.
- Scene data is copied between processes, so large scenes load in parts.
- S1 on macOS used one channel for messages and shared memory with three pictures for the
  frames. Selecting, moving, changing values and keys all worked over it. The test used a
  local network port with a token and plain JSON. The private socket and the final
  encoding still have to be built and measured.
- Version 0.1.0 has the separate engine process. People edit a scene by hand in it, also when
  the game does not run or does not compile, so a small plugin inside the game is not enough.
- Jackdaw has its own protocol for the game. S1 worked with messages of our own, so Wrensmith
  uses those. The encoding is chosen by measurement when `wrensmith_link` is built.
