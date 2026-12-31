<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Releasing

How a release is made and checked, what to do when it stops halfway, and how its keys are renewed.
[ADR 0047](adr/0047-downloads-and-updates.md) has the reasons.

## Making a release

**A tag stays for good.** The rules of the repository let nobody move or remove a tag `v...`, and a number that was
published can never be used again. So the script looks at everything before the tag exists.

1. In a pull request, set `version` in the `Cargo.toml` of the workspace, and write `docs/releases/0.1.0.md` with
   the number of the release. `docs/SUMMARY.md` has to name that file, or the website is not
   built. It is the text for people who make games, and the app shows the same one. It has the parts "New", "Better" and "Repaired", and only those that it needs:

   ```markdown
   ## New
   - Find a file, a thing in a scene or a word in your code from one place
   ```

2. After the merge, wait until the checks of `main` are green.
3. Make a test release first, as below, when something in `packaging` or `.github` changed since the last one.
   Start the [update trial](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/update-trial.yml) too, before the first
   release and when something changed in how the app updates itself, starts, or keeps settings and projects:
   `gh workflow run update-trial.yml --ref main`. The real app updates itself there on each system, and its settings and
   its project have to stay. It takes more than an hour.
4. Make the tag. The script shows the commit, its checks and the text, and asks twice. It signs the tag as this
   computer signs commits:

   ```sh
   packaging/release.sh tag 0.1.0
   ```

5. The workflow [Release](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/release.yml) begins. It
   looks at the same things again, and waits twice for an approval. The page of the run shows what is asked:
   - **First** the commit and the version. After it, Apple vouches for the app.
   - **Then** the list of all files with their hashes. After it, the key for updates signs them.
6. The rest goes by itself. All files go into a draft, and are fetched and compared again. On each system an older app
   updates itself from them. Then the release is published, a job looks at it as somebody without rights does, and the
   website tells the apps.
7. Look whether <https://wrensmith.eu/updates/0.x.json> names the new version.

### Checking a file

Each release has `SHA256SUMS`, and everybody can check a file with the
[GitHub CLI](https://cli.github.com). The first command says whether the file is the one of the release. The second
says that our workflow built it, and from which commit:

```sh
gh release verify-asset v0.1.0 Wrensmith-0.1.0-linux-x86_64.AppImage --repo Vernum-Projecten/wrensmith
gh attestation verify Wrensmith-0.1.0-linux-x86_64.AppImage --repo Vernum-Projecten/wrensmith \
  --signer-workflow Vernum-Projecten/wrensmith/.github/workflows/linux-download.yml \
  --source-ref refs/tags/v0.1.0
```

The files for macOS come from `macos-download.yml`, and the one for Windows from `windows-download.yml`. When a release
was made again from an older tag, as below, the workflow ran on `main`. Then the second command needs
`--source-ref refs/heads/main` and names the commit of the workflow, and the first the commit of the tag.

### A test release

Start the workflow Release by hand on `main` and leave the field empty:

```sh
gh workflow run release.yml --ref main
```

It goes the same way with the version 0.0.N, where N is the number of the run. No app takes that as a new version. It
gets no tag, and stays a draft that only people see who can write here. The draft goes away at the end, also after a
failure. Two things stay, and both name the test: the proofs of its files in the public log of GitHub, and the record of
the app at Apple. The files themselves stand on the page of the run for one to seven days, and those for macOS are signed.

### When it stops halfway

| Where it stopped | What people see | What to do |
| --- | --- | --- |
| Before the tag, in the script | Nothing | Repair what it names, and start it again |
| The first look, after the tag | Nothing | The tag stays without a release. Repair it on `main`, raise the number and make a new tag |
| While it builds, packs or signs | Nothing | `gh run rerun <run> --failed`. Its files are kept for a day. After that, `gh run rerun <run>` |
| It says that an artifact was not found, or that a package is missing | Nothing | Another job put something else in its place, or removed it. Find out which one. Then `gh run rerun <run>` without `--failed`, because the job that made it has to run again |
| The draft, or an app does not update itself | Nothing, because nobody else sees a draft | The same. The draft is made anew |
| A fault in a workflow or a script of the tag | Nothing | Repair it on `main`. Then start it for the old tag. The app still comes from the tag |
| Published, and the look as a stranger fails | The release. The apps hear nothing yet, but **the website tells them when it is made again**: on Monday, or after a merge that changes it | Find out why at once. When a file is wrong, delete the release before that. Nothing in it can be changed, so a repair is a new version |
| Only the website | The release. The apps hear nothing | `gh workflow run pages.yml --ref main` |

For a tag that is there already:

```sh
gh workflow run release.yml --ref main -f tag=v0.1.0
```

A release that turns out to be bad can be deleted, and then the website offers the one before it. Who has it already
keeps it, so make a new version soon.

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

## How the apps hear of it

The app hears about a release from the website. The workflow [Released](https://github.com/Vernum-Projecten/wrensmith/blob/main/.github/workflows/released.yml) lets the
website make that file again. It runs by itself when a person publishes, changes or deletes a release.

**A workflow that publishes a release has to call it as its last job**, because
[GitHub starts nothing](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow)
for what a workflow does with its own token. `release.yml` does that, and `packaging/versions.sh --self-test` fails for
one that does not.

A person can still change the text of a published release, and the app then shows the new text. The app takes a version
for withdrawn when the text no longer names it, and removes it although it is ready. So the workflow stops at a text
that hides an older version, such as with a code block without an end.

`packaging/macos/package.sh` makes a disk for the `.dmg`, and its tool `dmgbuild` knows that disk only by the name of its
device. macOS gives such a name again. So on the computer of a person it only runs with `WRENSMITH_MAKE_DISK=yes`. Connect
and eject no other disk meanwhile.

## When somebody makes a cask for Homebrew

There is none yet. The app updates itself, so a cask needs this line:

```ruby
auto_updates true
```

`brew upgrade` then looks at the version of the installed app, and leaves one alone that is as new as the cask
([Cask Cookbook](https://docs.brew.sh/Cask-Cookbook), read on 31 December 2026).

## A new compiler for DirectX 12

We build `dxcompiler.dll` ourselves ([ADR 0040](adr/0040-directx-compiler.md)). It has releases of its own, such as `dxc-1.10.2611-1`, and
the app and the website do not see them. **There is none, and nobody pushes such a tag:** the owner wants only versions of Wrensmith among the
tags, so issue 276 moves this build into the release of the app, and changes this part. Look for a new version when wgpu or Bevy goes up, or when its makers repair something that we need.

The owner set these three on 31 December 2026. They go away with that change:

1. The ruleset "compiler tags stay" for `refs/tags/dxc-*`: nobody can move or remove such a tag, and it needs a signature.
2. The ruleset "compiler tags are made by the owner" for the same tags has only "Restrict creations", with the owner as the one who may bypass it. It stands apart, because
   who may bypass a ruleset may bypass all of its rules, and the first one is for everybody.
3. The environment `directx-compiler` has the owner as the required reviewer, only the tags `dxc-*`, and no secret.

The workflow refuses a tag while that environment is missing or open for more. A tag on another commit brings its own workflow without
that check, so the rulesets come first. They do not stop a workflow on a branch, which can publish too. Only who can write to the
repository can do that, and today that is the owner.

For each new version:

1. Choose a release that is no preview at [DirectXShaderCompiler](https://github.com/microsoft/DirectXShaderCompiler/releases).
   Put its commit, with the full hash, in `.github/workflows/directx-compiler-build.yml`. The version goes in
   `packaging/windows/compiler/version.inc`. Its last number starts at 1 and goes up when we build the same version again.
2. Compare `LICENSE.TXT` and `ThirdPartyNotices.txt` with the version before, and change
   `site/licences/directx-compiler.txt` and `site/licences.hbs` to fit.
3. After the merge, give that commit on `main` a signed tag with the same version, and push it. The workflow "DirectX compiler"
   takes less than an hour. It looks at the version, who signed it and `main` before it builds. When two computers made the same file and all tests of
   the engine pass with it, it waits for an approval, and then publishes.

   ```sh
   git tag -s dxc-1.10.2611-1 -m "DirectX compiler 1.10.2611-1" && git push origin dxc-1.10.2611-1
   ```

   Started by hand on a branch, the same workflow builds and tests, and publishes nothing.
4. Check the file from the release, and keep the hash that the last command prints:

   ```sh
   commit="$(git rev-parse 'dxc-1.10.2611-1^{commit}')"
   git fetch origin main && git merge-base --is-ancestor "$commit" origin/main && echo "main has $commit"
   gh attestation verify dxcompiler.dll -R Vernum-Projecten/wrensmith \
     --signer-workflow Vernum-Projecten/wrensmith/.github/workflows/directx-compiler-build.yml \
     --source-ref refs/tags/dxc-1.10.2611-1 --source-digest "$commit"
   shasum -a 256 dxcompiler.dll
   ```

   The first answer has to be there. Without it, the file can come from a commit that nobody looked at.

A run that stops halfway can leave a draft. Delete that on the page of the releases, and run the workflow of the tag again. A release that is
published cannot be changed, and its tag never comes back, so a repair gets the next number.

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
