<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0009: MIT licence

Status: replaced by [ADR 0015](0015-dual-licence.md), 2026-12-29.

## Context

Wrensmith is meant for anyone to use and change. Bevy and Jackdaw are available
under MIT or Apache-2.0.

## Decision

Wrensmith's own code and documents are MIT. Games made with it belong entirely
to their makers. Template code is offered under MIT No Attribution, so a new
game carries no obligation to Wrensmith.

## Consequences

- Others may sell or close their own versions.
- MIT has no explicit patent grant, unlike Apache-2.0.
- Notices of dependencies ship with every release.
- Blender scripts are the expected exception. See
  [ADR 0006](0006-blender-as-a-separate-process.md).
