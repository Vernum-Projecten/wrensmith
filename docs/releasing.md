<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Releasing

How the keys of a release are renewed, and what to look at when a signed package is made for the first time.
[ADR 0047](adr/0047-downloads-and-updates.md) has the reasons.

## The keys

One script makes all keys and puts them at GitHub. It says each step, goes on where it stopped, and shows no
secret. Run it on a Mac, as the Account Holder at Apple:

```sh
bash packaging/owner-keys.sh              # what is missing
bash packaging/owner-keys.sh certificate  # a new certificate, when the old one ends
bash packaging/owner-keys.sh notary       # a new key for the check by Apple
```

| Secret | Environment | Ends |
| --- | --- | --- |
| `MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD` | `release` | 29 January 2028. The package warns 30 days before |
| `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER_ID` | `release` | When it is withdrawn at Apple |
| `UPDATE_PACKAGES_KEY` | `release` | Never. Without it no installed app accepts an update any more |
| `UPDATE_VERSIONS_KEY` | `versions` | Never |

The copies stand in the owner's password manager. The script never replaces an update key that is at GitHub.

## The first signed package for macOS

This can only run from `main`, after the workflow is there. It makes no release, no tag and no page: the
workflow may only read the repository. It keeps the files as an artifact for 7 days, and **everybody who is
signed in at GitHub can download that**, as from each public repository. Apple gets the app to look at, and
its log keeps the name of the file.

1. Open [Actions](https://github.com/Vernum-Projecten/wrensmith/actions), choose "macOS download", then "Run
   workflow" with the branch `main`.
2. The job `package` waits. Look whether the commit is the one that you mean, and approve.
3. The run is green, and has no warning about a certificate. It stops by itself when Apple does not answer
   "Accepted" for the app or for the `.dmg`.
4. The names of both files have no `not-signed` and no `not-notarized`.
5. Download the artifact with a browser, so that macOS treats it as a file from the internet. Then:

   ```sh
   spctl --assess --type open --context context:primary-signature --verbose=4 Wrensmith-*.dmg
   xcrun stapler validate Wrensmith-*.dmg
   ```

   The first says `source=Notarized Developer ID`, the second that it worked.
6. Open the `.dmg` and look at the window. Drag the app to Applications and open it. macOS asks once whether
   you want to open a file from the internet, and gives no warning about an unknown developer.
7. The 3D view shows a project. The engine is a second program, and the stricter rules for a signed app
   ([hardened runtime](https://developer.apple.com/documentation/security/hardened-runtime)) count for it too.
8. This has to say that the app satisfies its requirement, because the updater asks the same. `TEAM` is the
   text between brackets at the end of `codesign -dvv /Applications/Wrensmith.app`:

   ```sh
   codesign --verify --test-requirement '=notarized and anchor apple generic and certificate leaf[subject.OU] = "TEAM"' /Applications/Wrensmith.app
   ```

9. Unpack the `.tar.gz` and do step 8 with the app in it. An update takes that file.
10. Look at [Releases](https://github.com/Vernum-Projecten/wrensmith/releases): nothing new stands there.
