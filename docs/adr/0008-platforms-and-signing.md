<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0008: macOS and Linux first, signed releases

Status: proposed, 2026-12-29. Spike S4 decides. [ADR 0027](0027-three-systems.md)
replaces the order of systems: Windows is in the first public release.

## Context

macOS warns about apps from unidentified developers. A Developer ID certificate
is available. Linux has no single equivalent. Windows shows its own warnings for
unsigned or little-known programs.

## Decision

| System | Package | Trust |
| --- | --- | --- |
| macOS, Apple Silicon | `.dmg` | Developer ID signature and notarization |
| Linux, x86-64 | AppImage and `.deb` | Signed checksums |
| Windows, x86-64 | Installer | Code signing from 1.0.0, with a certificate of Certum under the owner's name, [see below](#signing-for-windows) |

Releases are built in CI. Signing secrets live in a protected GitHub
environment. The updater verifies a signature made with a separate key.

## The first signed app for macOS

[This run](https://github.com/Vernum-Projecten/wrensmith/actions/runs/52898746956) made it on 2026-12-31 from
`d66e9543`, as version 0.0.0. It was looked at on macOS 27.2:

| Question | Answer |
| --- | --- |
| Do the `.dmg`, the app and both programs have our signature and the time of Apple? | Yes, `codesign` |
| Did Apple look at it, and is the ticket in the `.dmg`, in the app and in the app of the `.tar.gz`? | Yes, `spctl` and `stapler` |
| Does Gatekeeper take it with the mark of a download? | Yes, "Notarized Developer ID" |
| Which entitlements does the [hardened runtime](https://developer.apple.com/documentation/security/hardened-runtime) need? | None, also not to build a game and play it |
| Does the app start in a folder with a space and "ü"? | Yes |
| Does the signed engine draw there? | Yes, 18 of our engine tests used it |

The game came a day later: a [trial release](https://github.com/Vernum-Projecten/wrensmith/actions/runs/53074253384) of
`46f8af11` signed the app without an entitlement. On a computer of GitHub that app opened a new project, built its game
and played it.

Three more things were seen there with the `.dmg` of that release, on macOS 26.7.3, with the mark of a download:
- its window opens as designed, in light and in dark
- the app can be dragged to Applications, and keeps its seal
- at the first start macOS says "Apple checked it for malicious software and none was detected", and asks once whether
  to open it

A person with a Retina screen still has to see whether the window is sharp there. The `.dmg` has a picture for it.

## Signing for Windows

The owner chose [Certum Open Source Code Signing in the Cloud](https://shop.certum.eu/open-source-code-signing-on-simplysign.html)
on 1 January 2027, for the first year. Signing begins with 1.0.0, and no release before it waits for it. Windows shows
"Open Source Developer" and the owner's name then. Nothing is signed with it yet. The
[research](../research.md#signing-on-windows) has the other ways.

1. **[jsign](https://ebourg.github.io/jsign/) 7.7 signs both programs, the compiler for DirectX 12 and the `.msi`.** It asks
   Certum's service and makes the code of the phone app itself. It also knows Microsoft Artifact Signing, so a move to
   the company needs no other tool. `packaging/windows/sign.ps1` gets it by its hash, before a secret is there.
2. **The part for Certum is new in jsign, since 15 December 2026.** So `signtool` of Microsoft checks each signature, its time and the name.
   When the secrets are there and one file is not signed right, the release stops. With only one of the two it
   stops too. Without both it goes on unsigned and warns, until the page about installing says that the download is signed.
3. **The first real signature is made in a trial,** with `release.yml` started by hand on `main`, and never in a release.
4. **A job of its own signs for Windows,** because only Windows makes an `.msi` with WiX. Both it and the one for
   macOS wait for the same jobs, so that one approval should let both begin. The trial shows whether it does.

Not used: [ssign](https://github.com/Le-Syl21/ssign), which is half a year old and needs a second tool for an `.msi`, and
Certum's own program, which wants a person with a phone.

## Consequences

- Flatpak is left out at first, because its sandbox gets in the way of starting
  Cargo, Blender and AI CLIs.
- Jackdaw's runtime extensions are native libraries signed by others. Loading
  them in a hardened macOS app may need an entitlement that weakens library
  checks. The preferred start is to leave runtime extensions off.
- Releases start with the owner's personal Developer ID, decided on 2026-12-29.
  Wrensmith has a certificate of its own since 2026-12-31 ([ADR 0047](0047-downloads-and-updates.md)).
  macOS shows that person's name. The plan is to move to an organisation account
  of Vernum Projecten B.V. later.
- That move changes the signing identity. The updater therefore trusts its own
  key, separate from Apple's certificate, and the move gets its own tested
  release. macOS may ask users for some permissions again.
- Signing proves who published a build. It does not promise that Windows shows
  no warning for a new program.
