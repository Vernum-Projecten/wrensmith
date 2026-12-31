<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Releasing

How the keys of a release are renewed, and what to look at when a signed package is made for the first time.
[ADR 0047](adr/0047-downloads-and-updates.md) has the reasons.

## The keys

One script puts all keys at GitHub, and makes those of Apple. It says each step, goes on where it stopped, and shows no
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

The copies stand in the owner's password manager. The script only puts an update key at GitHub when the app has
its public part. It stops at any other one, and makes no new one.

**`versions` has no approval, and that is on purpose**, because a workflow signs that file every week. Only `main`
can use it. So everybody who may merge into `main` can reach that key with a new workflow. Look at each change in
`.github/workflows` with that in mind. Who has the key can only offer versions that the other key signed.

## What a release has to start

The app hears about a release from the website. The workflow [Released](https://github.com/Vernum-Projecten/wrensmith/blob/main/.github/workflows/released.yml) lets the
website make that file again. It runs by itself when a person publishes, changes or deletes a release.

**A workflow that publishes a release has to call it as its last job**, because
[GitHub starts nothing](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow)
for what a workflow does with its own token. Nothing publishes a release yet
([issue 223](https://github.com/Vernum-Projecten/wrensmith/issues/223)). This belongs in that workflow, and
`packaging/versions.sh --self-test` fails without it:

```yaml
  website:
    needs: publish
    permissions:
      actions: write
    uses: ./.github/workflows/released.yml
```

Then look whether <https://wrensmith.eu/updates/0.x.json> names the new version. A person can still change the
text of a published release, and the app then shows the new text.

## When somebody makes a cask for Homebrew

There is none yet. The app updates itself, so a cask needs this line:

```ruby
auto_updates true
```

`brew upgrade` then looks at the version of the installed app, and leaves one alone that is as new as the cask
([Cask Cookbook](https://docs.brew.sh/Cask-Cookbook), read on 31 December 2026).

## After 60 days of rest

GitHub [turns every workflow with a schedule off](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/disable-and-enable-workflows)
in a public repository without activity for 60 days. Then nobody signs the file about versions, and the checks at
night do not see it either. At most 30 days after the last signing the app accepts the file no more. It works on,
and says so when a person looks for a new version. GitHub's pages promise no mail before that, and do not say what
counts as activity.

So when nothing happened in the repository for some weeks, look, and turn both on again:

```sh
gh workflow list --all                 # disabled_inactivity stands behind what is off
gh workflow enable night.yml
gh workflow enable pages.yml
gh workflow run pages.yml --ref main   # signs the file now
```

A new release does the last three by itself.

## The first signed package for macOS

This can only run from `main`, after the workflow is there. It makes no release, no tag and no page: the
workflow may only read the repository. Apple gets the app to look at, and its log keeps the name of the file.

**The result is a real Wrensmith that Apple vouches for, and everybody who is signed in at GitHub can download it**,
as every artifact of a public repository. It is version 0.0.0 and cannot update itself. Only withdrawing the
certificate stops a copy, and that stops every other copy of Wrensmith too. GitHub has no setting that hides an
artifact, so it is kept for one day, the shortest time that there is. Delete it on the page of the run when you
have looked at it.

1. Open [Actions](https://github.com/Vernum-Projecten/wrensmith/actions), choose "macOS download", then "Run
   workflow" with the branch `main`.
2. The job `package` waits. Look at the commit before you approve, here and at each release. Everybody who can
   write in the repository can make a tag `v...`, and its workflow then waits for you in the same way.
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
8. This has to end without a word, because the updater asks the same, with our team:

   ```sh
   codesign --verify --test-requirement '=notarized and anchor apple generic and certificate leaf[subject.OU] = "A8S2486A44"' /Applications/Wrensmith.app
   ```

9. Unpack the `.tar.gz` and do step 8 with the app in it. An update takes that file.
10. Look at [Releases](https://github.com/Vernum-Projecten/wrensmith/releases): nothing new stands there.
