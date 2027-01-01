<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0030: Updates through GitHub Releases, checked with our own key

Status: replaced by [0047](0047-downloads-and-updates.md), 2026-12-30. Proposed on 2026-12-29.

## Context

Wrensmith has to update itself on three systems. A version without an updater can never
update itself, so it has to be in the first version that people download. The app asks only
`wrensmith.eu` (ADR 0028), and trusts its own key apart from Apple's and Microsoft's
certificates (ADR 0008).

## Decision

1. **The files stand on GitHub Releases.** A small file on `wrensmith.eu` names the newest
   version, the address of each download and its hash. The app never asks GitHub's API, which
   allows 60 requests an hour for one address.
2. **`gpui-updater-core` checks, downloads and installs.** It replaces the whole macOS app,
   the AppImage, and on Windows it runs an `.msi`. It needs no GPUI, so it lives in a crate
   without an interface, and the shell shows its progress.
3. **Our own key signs the downloads and the version file.** The version file also has an
   end date, so an old copy of it stops working. The library accepts unsigned files by
   default, so we set it to require a signature, and a test proves that.
4. **An older version is never installed as an update**, and an update stays on the same line
   of releases. Each line has its own version file, because it supports one Bevy version.
5. **The user decides.** The app shows what is new and asks. It restarts only when nothing is
   unsaved and no game or agent runs. The check can be turned off.
6. **Whoever installed the app updates it.** An app installed through `apt`, winget or
   Homebrew does not replace itself. It says that a new version exists and how to get it.
   Updates through `apt` need a package server of our own, which can come later.
7. **Which tool makes the `.dmg`, `.msi`, AppImage and `.deb` is chosen in the same test.**
   `cargo-packager` makes all four.

## Alternatives

| Choice | Why not |
|---|---|
| `cargo-packager-updater` | Checks the download with our key, and leaves the version file unsigned. Last release 2025-07-21. The second choice |
| Velopack | Checks the size and hash and no key of ours, and makes no `.deb` |
| Sparkle | Very good, but macOS only. It stays the second choice there |
| WinSparkle | Windows only |
| self_update | Made for single programs. No `.deb` or `.msi` |
| axoupdater | Runs a downloaded script and has no key of ours |

## Consequences

- The private key never stands in the repository. Losing it means that installed apps
  accept no more updates, so it needs a safe copy.
- `gpui-updater` is young: its repository began on 2026-05-31, and one person wrote most of
  it. We pin the exact version and read what changed before every upgrade. Its licence (MIT
  or Apache-2.0) lets us continue it ourselves.
- On macOS and Linux a running app starts programs through its own file. After an update that is the file
  of the newer version. So the first form of the order that it gives never changes, which a test
  holds. A newer version that no longer knows a form says so, and the app asks for a restart.
- It downloads while the thread waits, so it gets its own thread, away from the interface.
- Windows warns about our installer until it is signed (issue 31).
