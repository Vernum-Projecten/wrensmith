<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

## What changed and why

<!-- Describe the change and the reason for it. Keep it to what a reviewer needs. -->

Closes #NNN

## AI statement

<!-- Name the exact model, or replace the three lines with: No AI was used. -->

- Tool and model:
- Used for:
- Human review:

## Checklist

- [ ] I looked for what Bevy, GPUI Kit, Rust, GitHub or the system already has for this. The pages, and why something official is not used, are named above.
- [ ] Decisions that rest on outside behaviour cite official documentation (Bevy, GPUI, Blender, a vendor CLI, Apple), not memory.
- [ ] Shell and workflow files are clean: `shellcheck --severity=style`, `actionlint`, `zizmor --min-severity=low .github/`.
- [ ] The committed guards pass: `scripts/checks/comment-style.sh --all`, `scripts/checks/file-length.sh`, `scripts/checks/bash-compat.sh`, `scripts/checks/script-modes.sh`, and the `--self-test` of every `scripts/` program the change touched.
- [ ] A changed decision has its record in `docs/adr/`.
- [ ] A change that people notice has its file in [`changelog.d/`](../changelog.d/README.md).
- [ ] Docs are updated, if behaviour changed.
- [ ] "Where it stands" in the README is updated, if a person can now use something new.
- [ ] No token, credential or personal data in a fixture, test, or example.
- [ ] Every commit is signed.

See [CONTRIBUTING.md](../CONTRIBUTING.md) for the full contribution guide.
