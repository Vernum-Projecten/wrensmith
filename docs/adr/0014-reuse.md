<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0014: Reuse proven open source code, with its origin recorded

Status: accepted, 2026-12-29. [ADR 0024](0024-bevy-first.md) puts Bevy itself before
step 1.

## Context

Many GPUI apps already solve parts of Wrensmith: terminals, AI status, menus,
checkpoints and updates. Building all of it again wastes time and repeats known
mistakes. Copying without care breaks licences.

## Decision

Look for existing work first, in this order:

1. A published crate.
2. Code from a project under MIT, Apache-2.0, BSD, ISC or Zlib.
3. The idea only, written again from its public behaviour.

Copied code follows these rules:

- The file keeps its copyright and licence, and names the project, address and
  commit it came from. Changed files say so.
- Apache-2.0 files stay under Apache-2.0 only, also in this repository. Their licence
  text and notices ship with the app.
- Check the origin of the part you take. A permissive project can contain code
  from somewhere else.
- Code under GPL, AGPL, EUPL or no licence is never copied, and is not opened
  while writing the same part. This includes most of Zed.
- Icons, fonts, names, logos and screenshots are separate from the code licence.
- Copied code meets the same standards and gets tests. Take the part that is
  needed.

[The reuse map](../reuse.md) lists what is worth taking.

## Consequences

- The hard parts start from code that already runs for other people.
- Fixes made upstream have to be brought over by hand.
- Some files are under Apache-2.0 only, beside our own under MIT or Apache-2.0. `reuse lint` checks that each
  file states its licence.
