<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0015: MIT or Apache-2.0, at your choice

Status: accepted, 2026-12-29. Replaces [ADR 0009](0009-licence.md).

## Context

Wrensmith was MIT only. It will reuse code under Apache-2.0, and it stands beside
Bevy and Rust, which offer both licences.

## Decision

Wrensmith's own code and documents are licensed under MIT or Apache-2.0, at the
choice of the person who uses them. Files say
`MIT OR Apache-2.0` in their licence line. Contributions come in under both.

What stays from ADR 0009: games made with Wrensmith belong to their makers,
template code is offered under MIT No Attribution, and Blender scripts may need
their own licence.

## Consequences

- Apache-2.0 adds a patent grant. MIT stays available for projects that cannot use
  Apache-2.0, such as those under GPL-2.0 only.
- Including Apache-2.0 code did not require this change. Mixing files is allowed
  either way.
- A file copied from an Apache-2.0 project stays under Apache-2.0 only. The choice
  does not extend to other people's work, so the app as a whole is distributed
  with Apache-2.0 parts and their notices ([ADR 0014](0014-reuse.md)).
