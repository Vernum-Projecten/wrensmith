<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# 0007: Store checkpoints in Git

Status: proposed, 2026-12-29. The first working version decides.

## Context

An AI session touches code, scenes and models together. Editor undo covers the
open scene only.

## Decision

Record checkpoints as Git commits under `refs/wrensmith/checkpoints/`, using a
temporary index. Tracked files and untracked files that Git does not ignore are
included. Restoring records the current state first and then changes the working
files. Wrensmith never pushes these refs.

## Consequences

- Every file format is covered, and standard Git can recover the data.
- A project needs a Git repository. Wrensmith offers to create one.
- Large models make the repository grow, so old checkpoints expire.
- Ignored files such as `.env` stay out. A secret in a file that Git does not
  ignore would be recorded, so the first checkpoint lists the untracked files.
