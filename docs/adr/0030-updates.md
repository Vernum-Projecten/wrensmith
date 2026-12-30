<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0030: Downloads and updates through GitHub Releases, checked with our own key

Status: proposed, 2026-12-30. The test on the three systems is done, and the owner decides the
open points at the end.

## Context

Wrensmith can be downloaded for three systems and updates itself. A version without an updater can
never update itself, so it is in the very first download (issues 223 and 50). The app asks only
`wrensmith.eu` (ADR 0028), and trusts its own key apart from the certificates of Apple and Microsoft
(ADR 0008).

The app and the engine are two programs that have to be of the same version. So an update replaces
all files or none.

We tried a small app with an engine beside it on the branch `spike/downloads`, on macOS 27.2 and 26,
Ubuntu 22.04 and 26.04, and Windows Server 2025 as a user who is no administrator.

## Decision

### Packages

1. **We make each package with the tool of its system**, from files in `packaging/`. The version is
   the one of the workspace, and the tag has to agree.

   | System | Package | Made with |
   | --- | --- | --- |
   | macOS, Apple Silicon | `.dmg` with the app | `codesign`, `hdiutil`, `notarytool`, `stapler` |
   | Windows, x86-64 | `.msi` for one user, in `%LOCALAPPDATA%\Programs\Wrensmith` | WiX Toolset |
   | Linux, x86-64 | AppImage | `appimagetool` 1.9.1 and its runtime 20251108, both by their hash |
   | Linux, x86-64 | `.deb` | `dpkg-shlibdeps` and `dpkg-deb` |

2. **Each package holds** the app, the engine beside it, the icons, the licences of all crates and of
   our fonts. On Windows it also holds the compiler for DirectX 12 once its terms are accepted
   (ADR 0040), and the programs bring the C library of Microsoft inside them (`crt-static`).
3. **Linux programs are built on the oldest Ubuntu that we support**, because a program asks for the
   C library of the computer that built it.
4. **A package is installed and started before the version file names it.** Nobody else looks inside
   a file with our signature.

### Updates

5. **The files stand on GitHub Releases.** A small file on `wrensmith.eu` names the newest version,
   the address of each file, its size, its hash and its signature, and has the text of the releases.
   The app never asks GitHub's API, which allows 60 requests an hour for one address.
6. **`gpui-updater-core`, pinned to `=0.5.3`, checks and downloads**, in a crate of ours without an
   interface. We set `Verification::Strict`, `VersionBinding::Required`, our app id and our line of
   releases. The defaults accept a file without a signature.
7. **There are two keys.** One signs the packages, and only a release that the owner approves can use
   it. The other signs the version file, which has an end date and has to be signed again before it.
   Who steals the second key can only offer a package that the first one signed for that version.
8. **The last step differs for each system.**
   - Windows: the library starts `msiexec` after the app has ended. A failure brings the old version
     back, because the old one goes in the same transaction.
   - Linux: the library replaces the AppImage with one rename.
   - macOS: our own code copies the app, checks the seal of the copy with `codesign`, and lets both
     change places in one step (`renameat_with` of `rustix`). The library does this in a way that can
     lose the app, as the next part says.
9. **The new version waits beside the old one until the app quits.** Then the app ends its programs,
   puts the new version in place and ends itself. So a running app never starts programs through the
   file of another version. `finish` of the library, which replaces the running app, is not used.
10. **An older version is never installed as an update**, and an update stays on the same line of
    releases. Each line has its own version file, because it supports one Bevy version (ADR 0032).
11. **The user decides.** The app shows what is new and asks. It restarts only when nothing is unsaved
    and no game or agent runs. The check can be turned off.
12. **Whoever installed the app updates it.** An app from `apt`, winget or Homebrew does not replace
    itself. It says that a new version exists and how to get it. Updates through `apt` need a package
    server of our own, which does not exist yet.

## What the test showed

| Step | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Install, start, update at quit, settings kept | Yes | Yes, without an administrator | Yes |
| Refused: version file or package that a stranger signed, that has no signature or that was changed | Yes | Yes | Yes |
| Refused: old package under a new number, expired file, other line, other app | Yes | Yes | Yes |
| An older or the same version is not offered | Yes | Yes | Yes |
| The old version works after a download that was cut off, and after the app was killed | Yes | Yes | Yes |
| The old version works after a full disk | Only with our own last step | Not tried | Yes |
| The old version works after a damaged package that we signed | Yes | Yes | No, see point 4 |

- **On macOS 27.2 `ditto` says that the disk is full and ends with 0.** `gpui-updater-core` 0.5.3
  believes the 0, reports success and leaves an app without some of its files. On macOS 26 `ditto`
  ends with an error. The library also moves the old app away before the new one comes. In that moment
  there is no app, and nothing brings it back.
- **When the Windows Installer itself is killed**, the new files stay until any installer starts, and
  then the old version comes back. A second try of the update works.
- **Inno Setup, which GPUI Kit names, left the app at 0.2.0 and the engine at 0.1.0** when the old
  engine still ran.
- **A running app that was replaced started the new version through its own file** on macOS. While the
  update only waited beside it, it started its own version on all three systems.

## Alternatives

| Choice | Why not |
|---|---|
| `cargo-packager` 0.11.8 | Its `.msi` is for all users and needs an administrator, which ADR 0032 does not allow. Its AppImage fetches the newest tool without a hash, and failed in our test because that tool had changed. It uses WiX 3.11.2 of 2019. Its last release is from November 2025 |
| `cargo-packager-updater` 0.2.3 | Checks the package with our key, and leaves the version file unsigned. Last release 2025-07-21 |
| Velopack 1.2 | Checks a hash and no key of ours. Makes no `.deb`, and a `.dmg` only by hand |
| cargo-dist 0.34 | Makes no `.dmg`, app, AppImage or `.deb`. Its updater runs a downloaded script |
| Inno Setup | Can leave half an update, as above |
| Sparkle | Very good, but macOS only |
| self_update | Made for single programs, and we have two |
| All our own code | The download, the signatures and the retries exist already, with tests |

## Consequences

- The private keys never stand in the repository. Losing the key of the packages means that installed
  apps accept no more updates, so it needs a safe copy. The app can trust two keys, which allows a
  change of key while the old one still exists.
- When the version file is not signed again in time, each check fails until it is. The app goes on
  working and says so.
- `gpui-updater-core` is young. Its repository began on 2026-05-31, one person wrote most of it, and
  it had four releases in two days. We pin the exact version, turn off nothing, and read what changed
  before every upgrade. Its licence (MIT or Apache-2.0) lets us continue it ourselves.
- `deny.toml` gets the licence `CDLA-Permissive-2.0`, for the list of root certificates.
- WiX 3.14.1 is on the computers of GitHub and costs nothing, and nobody maintains it since February
  2025. WiX 7 is maintained and asks for a yes to its terms, and for a fee from some companies.
- On macOS an app that a normal user did not install himself cannot be replaced by that user. The app
  says so before it downloads.
- Windows warns about our installer until it is signed (issue 31), and macOS refuses an app that is
  not notarized.

## Open for the owner

1. WiX 7 with its terms, or 3.14.1.
2. How long the version file is valid, and whether a workflow may sign it again by itself.
3. Where the safe copies of the two keys stand.

## Sources

Read on 2026-12-30: [auto update](https://gpui-kit.com/docs/auto-update) and
[packaging](https://gpui-kit.com/docs/packaging) of GPUI Kit,
[`gpui-updater-core` 0.5.3](https://docs.rs/crate/gpui-updater-core/0.5.3/source/),
[`cargo-packager` 0.11.8](https://docs.rs/crate/cargo-packager/0.11.8/source/),
[Velopack](https://docs.velopack.io/packaging/operating-systems/linux),
[installers of cargo-dist](https://axodotdev.github.io/cargo-dist/book/installers/),
[rollback of the Windows Installer](https://learn.microsoft.com/en-us/windows/win32/msi/rollback-installation),
[terms of WiX](https://docs.firegiant.com/wix/osmf/),
[the C library in Rust](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes),
[runtime of an AppImage](https://github.com/AppImage/type2-runtime).
