<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Updates

- The app asks GitHub for our releases. It installs nothing without our signature, never goes back to an older version,
  and asks the person first.
- Whatever fails, the person still has a working app. The new version is tried beside the old one before it takes its place.
- `--self-check` and its answer never change, because every older version uses them.
- The names of the packages stand in `packaging/release.sh` too, and a test compares them.
- `docs/adr/0054-releases-and-updates-the-github-way.md` has the decision. Try a change with `update-trial.yml`.
