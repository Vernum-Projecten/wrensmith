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
| Windows, x86-64 | Installer | Code signing, planned for 0.3.0. The owner chooses the way and the publisher. The [research](../research.md#signing-on-windows) has the ways |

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
