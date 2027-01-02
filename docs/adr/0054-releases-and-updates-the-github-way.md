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
   releases of our repository. It takes the newest version that is no draft and that has a package for
   this computer with its signature. [Test versions](#test-versions) count only for who wants them. It shows the text of each release since its own.
2. **One key signs the packages.** The signature lies beside each package that the app looks for, and names the version and
   the file. The `.dmg` has none, because only people take it, and macOS checks the signature of Apple. A person installs
   the `.deb`, and its signature stays because 0.1.0 offers no version without one. The app never installs a package without it, never goes back to an older version, and asks before it installs.
   On macOS the app inside also has to come from our team and from the notary of Apple.
3. **The app offers the newest version, and the person decides.** There are no lines of releases. A version that is too new for
   the system fails its own start beside the old one. The app says so, and does not offer that version again by itself.
4. **The packages are built once, on `main`, and a tag publishes them** (changed on 2027-01-02). Until 0.2.0-alpha.1 a tag built
   everything again that a trial on `main` had built before, which took more than an hour each time.
   - **Somebody starts `release.yml` by hand on `main`.** It builds and tries the packages, waits for an approval, signs them
     for macOS and Windows, makes the proof and plays a game with each.
   - **The games are built beside the packages,** because nearly all of a game is Bevy. The app builds only what is left, and that a game
     builds from nothing is tried each night.
   - **The tag stands on the same commit.** It finds the green run of that commit, takes its five packages and holds each against the
     proof: our workflow, this commit, `main`. Without such a run, or with any other file, it stops. After one more approval it
     signs them for installed apps. Then [`gh release create`](https://cli.github.com/manual/gh_release_create) uploads all files and publishes.
   - **So people get exactly the files that were tried.** GitHub keeps them for a week. After that the tag stops before it is made, and
     the same run has to build them again, which GitHub allows for 30 days.
   - A release of ours is
     [immutable](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases), so nobody can change a file
     after that.
5. **All keys stand in the environment `release`.** Three jobs get them, two on `main` and one for a tag, and these start nothing
   that was built.
6. **The text comes from `CHANGELOG.md`.** The release, the app and the website show the same one.
7. **Everybody can prove where a file comes from,** with the
   [proof of the release](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/secure-your-dependencies/verify-release-integrity)
   and with an attestation of our workflow. From 0.2.0 that one follows [SLSA Build Level 3](#slsa-build-level-3).
   GitHub also
   [shows the SHA-256](https://github.blog/changelog/2025-06-03-releases-now-expose-digests-for-release-assets/) of each
   file, so the release has no list of our own.
8. **The real app updates itself in a trial** on all three systems before a release that changed something there. A key of
   that run signs it, and a server on the same computer answers as GitHub does.

## Test versions

Since 1 January 2027, for the first release after 0.1.0. A version such as 0.3.0-beta.1 is a
[pre-release of GitHub](https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository),
with the order of [Semantic Versioning](https://semver.org/#spec-item-11).

- **One switch for all of them,** which is off at first. `alpha`, `beta` and `rc` are only words in the number.
- **The app never goes back.** Who turns the switch off keeps the test version, and gets the next finished one.
- **Only a version that ends with 0 has test versions.** Windows compares three numbers and no words, and there is no
  place between 0.3.0 and 0.3.1. So 0.3.0-beta.1 is 0.2.55001 there, and each finished version keeps its own number.
- **They are signed, tried and proved like every release.**

The other way was a number with room for every version, such as 0.3.999 for 0.3.0. Then the list of apps in Windows would show
that number for the versions that everybody has.

## SLSA Build Level 3

Since 1 January 2027, for the first release after 0.1.0. `packages.yml` is a workflow that others only call, which
[GitHub names](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/increase-security-rating)
as its way to this level. It builds all packages, signs them, plays a game with each and makes the proof. `release.yml` calls it
on `main`, and checks the proof of each file there and again before a tag publishes it. This is held against the
[requirements of SLSA 1.2](https://slsa.dev/spec/v1.2/build-requirements):

| Requirement | Here | Shown by |
| --- | --- | --- |
| A platform that can reach the level | GitHub Actions. GitHub says that it can, for a workflow that others only call | GitHub's word |
| The same way of building each time | One workflow, started by hand on `main`, without any input | The files |
| People can get the proof | GitHub keeps it in public, and `gh attestation verify` finds it | The release checks it |
| The proof names each file by its hash, and how it was made | `actions/attest`, in the form of SLSA | The release checks the workflow, the commit and `main` |
| The proof is signed by the platform | With a key that lives for minutes, which Sigstore gives to the identity of the workflow | The same check |
| No step that builds can reach what signs the proof | Only the job `proof` may ask for that identity (`id-token: write`). It starts nothing that was built. The jobs that build may only read the repository | The permissions in the file |
| No step that builds can change what the proof says | GitHub fills in the workflow, the commit and the branch. The names and hashes of the files come from our jobs, and SLSA allows that | The action and GitHub's word |
| Builds run on a hosted platform | Only computers of GitHub | `runs-on` of each job. The check of the proof sees it for the job `proof` alone |
| No build can reach another one, or leave something for the next | Each job gets a new computer | GitHub's word |
| Nothing comes from a cache that another build could fill | No job of this workflow restores a cache | The files |

- **The proof is for the files that people download,** so it is made after the signatures of Apple and of Certum. Our own
  signature for installed apps only adds a file beside them. What is signed comes by the number of its artifact, because the jobs that play a game run code of others
  in the same run.
- **The `.minisig` files have no proof of their own.** They are signatures, which the app checks with our key, and the proof
  of the release covers them.
- **The jobs that sign have secrets of ours,** and the level is not about these. They start nothing that was built.
- **What we cannot show:** that GitHub's computers are new and apart from each other, that nobody at GitHub can reach them,
  and that it gives the identity only to the job that may have it. Nobody from outside has checked our release either.
- **What the level does not say:** that the source is good, that a library of others is harmless, or that two builds
  give the same bytes. Who can change the workflow on `main` can change what is built.
- **The proof names `main` and the commit, and no version.** Which version a file belongs to, the proof of the release says. A run on
  `main` that no tag follows leaves a proof too.

The list of libraries in a package is not a part of this level, and comes later.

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
- **No job fetches the release again after it is published.** The files went into it from artifacts, and GitHub keeps their hashes.
- **A fault in the part of the tag costs a number.** The repair gets a new version. That part is short now, and a fault in a build shows
  before there is a tag.

## Alternatives

| Choice | Why not |
| --- | --- |
| The signed file on our website | It stops the first two points above. It needs a key without an approval, a signing every week, and somebody who looks when GitHub stops the schedule |
| The proof in `release.yml` itself | That is level 2, because the workflow that publishes could then vouch for any file |
| The address `releases/latest/download` | It has no limit, and gives no text and no list of the versions in between |
| Only the attestation of GitHub, without a key of ours | Its check needs the trust store of Sigstore inside the app. The key is one line |

## Consequences

- The app talks to `api.github.com` and `github.com`, and to our website no more.
- Losing the key means that installed apps accept no more updates, as before.
- The secret `UPDATE_VERSIONS_KEY` and the environment `versions` have no use any more.
