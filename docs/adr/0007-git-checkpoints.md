<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0007: Store checkpoints in a separate Git store

Status: proposed, 2026-12-29. The first working version decides.

## Context

An AI session touches code, scenes and models together. Editor undo covers the
open scene only.

## Decision

Each project gets its own bare Git repository in Wrensmith's data folder. Git runs
with that store, the project as work tree and a private index. The project's own
`.git` folder is only read, to share existing file contents. Files that Git
ignores are left out. Restoring records the current state first.

The bunshn project works this way, and its code is a starting point. See the
[reuse map](../reuse.md).

## Consequences

- Every file format is covered, and standard Git can recover the data.
- A project does not need Git to have checkpoints.
- The user's repository does not grow and cannot be damaged by a checkpoint.
- Checkpoints stay on this computer. Moving the project folder needs a way to find
  its store again.
- Large models make the store grow, so old checkpoints expire.
- Ignored files such as `.env` stay out. A secret in a file that Git does not
  ignore would be recorded, so the first checkpoint lists the untracked files.
