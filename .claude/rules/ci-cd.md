---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: [".github/**", "scripts/**"]
---

# CI, scripts and releases

- Pin every `uses:` to a full commit hash with a version comment.
- `permissions: {}` for the workflow, and the least each job needs.
- `persist-credentials: false` on every checkout that does not push.
- Pass `${{ }}` values through `env:`. Never place them in a `run:` block.
- A release job restores no cache. Signing secrets live in a protected
  environment.
- Scripts are Bash 3.2, clean under `shellcheck --severity=style`, and have a
  `--self-test` when they decide something.
- Cargo always runs with `--locked`.
- Fix the cause of a finding. A suppression stands on its own line with a reason.
- Never weaken a check to pass.
- The checks on a pull request take at most 10 minutes (ADR 0029). A slow check runs at
  night. Look at the time that `conclusion` prints before you add a step.
- Every new file starts with the copyright and licence lines the other files have
  (`MIT OR Apache-2.0`). A copied file keeps its own.

When the first crate lands, CI runs these on Windows, macOS and Linux:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo test --doc --locked --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
cargo deny --locked check
```
