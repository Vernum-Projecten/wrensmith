<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

## What changed and why

<!-- Describe the change and the reason for it. Keep it to what a reviewer needs. -->

Closes #NNN

## Checklist

- [ ] Decisions that rest on outside behaviour cite official documentation (Bevy, Jackdaw, GPUI, Blender, a vendor CLI, Apple), not memory.
- [ ] Shell and workflow files are clean: `shellcheck --severity=style`, `actionlint`, `zizmor --min-severity=low .github/`.
- [ ] The committed guards pass: `scripts/checks/comment-style.sh --all`, `scripts/checks/file-length.sh`, `scripts/checks/bash-compat.sh`, `scripts/checks/script-modes.sh`, and the `--self-test` of every `scripts/` program the change touched.
- [ ] A changed decision has its record in `docs/adr/`.
- [ ] Docs are updated, if behaviour changed.
- [ ] No token, credential or personal data in a fixture, test, or example.
- [ ] Every commit is signed.
- [ ] No AI or assistant attribution anywhere in the commits or this PR.

See [CONTRIBUTING.md](../CONTRIBUTING.md) for the full contribution guide.
