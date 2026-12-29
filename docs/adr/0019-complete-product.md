<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0019: A complete editor for other people's games

Status: accepted, 2026-12-29. Replaces the plan to build our own evolution game
beside Wrensmith.

## Context

The plan used one game of our own to decide which features matter. The owner decided
that Wrensmith is for other people who want to make games in Rust, and should offer
what they know from other engines. We make no game of our own.

Without a game of our own, nothing shows by itself that the editor works for real
projects. That proof has to come from somewhere else.

## Decision

1. Features are measured against Unreal Engine, Unity and Godot. The
   [comparison](../comparison.md) lists each area, and says what we plan and what we
   leave out.
2. Wrensmith ships a small example game. It is a template, the material for the
   tour, and the project that our tests open.
3. The proof of the public release comes from people outside the project, each with a
   game of their own.
4. An area gets its data format and its place in the interface before we build its
   tools. That keeps later tools from changing earlier code.
5. Wrensmith gets a small view for Git: changed files, scene changes as pictures,
   and commits. Branch work and merging stay with other programs.

## Consequences

- The product is large. Order matters more than before, so the
  [requirements](../requirements.md) mark what the first public release needs.
- The example game has to stay small. It shows features and has no ambitions of its own.
- We have to find testers before the public release.
