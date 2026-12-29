<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0031: The interface is grouped by capability, and a feature can become a crate

Status: accepted, 2026-12-29

## Context

The designs show 61 screens. One crate with all of them becomes slow to build and hard to
work on with several people or agents at once. Until now only `wrensmith` and
`wrensmith_terminal` were allowed to use GPUI, so a feature could not get its own crate.

GPUI Kit's [coding guide](https://gpui-kit.com/docs/coding-guides/) groups a large app by
capability: a feature keeps its model, views, commands and dialogs together, behind one
public boundary.

## Decision

1. Inside the shell, each feature has its own module. There are no global folders for
   models, views, dialogs or commands.
2. A feature becomes a crate named `wrensmith_ui_<feature>` when it has its own state,
   lifecycle and public boundary. These crates may use GPUI Kit.
3. The shell depends on the features, and puts windows and menus together. A feature never
   depends on the shell.
4. A feature may use another one only through its public side, in one direction. What two
   features share moves below both.
5. Crates without an interface stay as they are. They know nothing about GPUI.

## Consequences

- Two agents can build two features at the same time without touching the same files.
- `scripts/checks/crate-borders.sh` lets only the shell, the terminal and `wrensmith_ui_*`
  use GPUI Kit.
- More crates cost some build time and care, so a small feature stays a module.
