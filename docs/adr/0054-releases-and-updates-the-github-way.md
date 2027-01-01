<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0054: The app asks GitHub for new versions, and one workflow makes a release

Status: accepted, 2027-01-01, by the owner. Replaces points 6, 10, 12, 17 to 22 and 28 to 32 of
[ADR 0047](0047-downloads-and-updates.md), and what its points 7, 9, 15, 23 and 26 say about a signed file about versions,
a warning before the certificate ends and a check of who approves. It also ends the lines of releases of
[ADR 0030](0030-updates.md).

## Context

Before the first release, a file on our website told the app about a new version. A second key signed that file every
week, a check at night looked at it, and a release went through a draft, a second approval and three more jobs. All of
that needed more than 2,000 lines of scripts and workflows. The releases at GitHub say the same, and nobody has the app
yet, so there is no old way to support.

## Decision

1. **The app asks the
   [REST API of GitHub](https://docs.github.com/en/rest/releases/releases?apiVersion=2022-11-28#list-releases)** for the
   releases of our repository. It takes the newest version that is no draft and no test, and that has a package for
   this computer with its signature. It shows the text of each release since its own.
2. **One key signs the packages.** The signature lies beside each package in the release, and names the version and the
   file. The app never installs a package without it, never goes back to an older version, and asks before it installs.
   On macOS the app inside also has to come from our team and from the notary of Apple.
3. **The app offers the newest version, and the person decides.** There are no lines of releases. A version that is too new for
   the system fails its own start beside the old one. The app says so, and does not offer that version again by itself.
4. **A tag starts one workflow.** It builds and tries the packages, waits for one approval, signs them, and plays a game
   with the signed app on macOS. Then [`gh release create`](https://cli.github.com/manual/gh_release_create) uploads all files and
   publishes. A release of ours is
   [immutable](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases), so nobody
   can change a file after that.
5. **All keys stand in the environment `release`.** One job gets them, and it starts nothing that was built.
6. **The text comes from `CHANGELOG.md`.** The release, the app and the website show the same one.
7. **Everybody can prove where a file comes from,** with the
   [proof of the release](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/secure-your-dependencies/verify-release-integrity)
   and with an attestation of our workflow.
8. **The real app updates itself in a trial** on all three systems before a release that changed something there. A key of
   that run signs it, and a server on the same computer answers as GitHub does.

## What we lose

- **Somebody can hide a new version.** GitHub's answer has no signature of ours. Who can change it, such as GitHub
  itself or a computer in between that the system trusts, can hold back a new version or show a false text. They can also
  offer another version that we signed, when it is newer than the one that runs. They cannot give the app a package
  of their own.
- **GitHub answers
  [60 questions an hour](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) for one address
  on the internet.** The app asks once a day, so only a large network with one address can reach that. Then the app says
  that a person can try again in an hour.
- **A version that we took back can be installed by who got it before.** It goes away when the app asks the next time.
- **No job fetches the release again after it is published.** The files went into it from the artifacts of the same run,
  and GitHub keeps their hashes.
- **A fault in a workflow of a tag costs a number.** The repair gets a new version.

## Alternatives

| Choice | Why not |
| --- | --- |
| The signed file on our website | It stops the first two points above. It needs a key without an approval, a signing every week, and somebody who looks when GitHub stops the schedule |
| The address `releases/latest/download` | It has no limit, and gives no text and no list of the versions in between |
| Only the attestation of GitHub, without a key of ours | Its check needs the trust store of Sigstore inside the app. The key is one line |

## Consequences

- The app talks to `api.github.com` and `github.com`, and to our website no more.
- Losing the key means that installed apps accept no more updates, as before.
- The secret `UPDATE_VERSIONS_KEY` and the environment `versions` have no use any more.
