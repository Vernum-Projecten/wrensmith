<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# Architecture decision records

Each record holds one decision, its reasons and its price. An accepted record is
not rewritten. A later record replaces it and both link to each other.

- **Accepted:** the project follows it.
- **Proposed:** the preferred choice, waiting for the proof named in the record.

| Record | Decision | Status |
| --- | --- | --- |
| [0001](0001-scope.md) | A workspace around Bevy, with no new engine | Accepted |
| [0002](0002-build-on-jackdaw.md) | Build the engine process on Jackdaw | Proposed, S1 |
| [0003](0003-run-vendor-clis.md) | Run the vendors' own CLIs in a terminal | Proposed, S2 |
| [0004](0004-no-credentials.md) | Never handle AI credentials | Accepted |
| [0005](0005-mcp-for-project-tools.md) | Offer project tools over MCP | Proposed, S3 |
| [0006](0006-blender-as-a-separate-process.md) | Keep Blender a separate program | Proposed, S5 |
| [0007](0007-git-checkpoints.md) | Store checkpoints in Git | Proposed |
| [0008](0008-platforms-and-signing.md) | macOS and Linux first, signed releases | Proposed, S4 |
| [0009](0009-licence.md) | MIT licence | Accepted |
| [0010](0010-gpui-shell.md) | GPUI interface, with Bevy in its own process | Proposed, S1 and S2 |

A new record copies the headings of an existing one and takes the next number.
