<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Releasing

[ADR 0054](adr/0054-releases-and-updates-the-github-way.md) has the reasons.

## Making a release

1. In a pull request, set `version` in the `Cargo.toml` of the workspace, and gather the files of `changelog.d/` into
   `CHANGELOG.md`. The release at GitHub, the app and the website show this text:

   ```sh
   pipx run towncrier==26.9.0 build --version 0.2.0
   ```

   When the form of checkpoints or of unsaved work changed, this text says clearly that the new version does not read the
   old ones ([ADR 0058](adr/0058-no-old-versions-before-stable.md)).

   Both lock files have the number too, `Cargo.lock` and `tools/bevy-values/Cargo.lock`. Without `--locked` Cargo writes it there:

   ```sh
   cargo metadata --format-version 1 > /dev/null
   cargo metadata --format-version 1 --manifest-path tools/bevy-values/Cargo.toml > /dev/null
   ```

2. When the updates of the app, `packaging` or a workflow for releases changed since the last release, let the real app update itself on each
   system. This publishes nothing:

   ```sh
   gh workflow run update-trial.yml --ref main
   ```

3. Build the packages. The run waits for an approval before it signs them, and plays a game with each. It publishes nothing, and
   GitHub keeps the packages for a week:

   ```sh
   gh workflow run release.yml --ref main
   ```

4. When that run is green, make the tag on its commit, also when `main` has more by now. The script looks for the run and at the checks, shows
   the text and asks once. **A tag stays for good:** nobody can move or remove it, and its number is used up.

   ```sh
   git switch --detach <the commit of the run>
   packaging/release.sh tag
   ```

   The workflow [Release](https://github.com/Vernum-Projecten/wrensmith/actions/workflows/release.yml) takes the packages of that run, checks where
   they come from, waits for one approval, signs them for installed apps and publishes. It builds nothing. The apps hear of it within a day.

   After a week the packages are gone, and the script stops before it makes a tag. This builds the same commit again, for
   [30 days after the first run](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs):

   ```sh
   gh run rerun <the run on main>
   ```

5. Within the hour after the release is public, close its last issues and then its milestone. A test version closes none:

   ```sh
   gh api "repos/{owner}/{repo}/milestones" --jq '.[] | [.number, .title, .open_issues] | @tsv'
   gh api -X PATCH "repos/{owner}/{repo}/milestones/<number>" -f state=closed
   ```

When it stops, people see nothing yet. Run the jobs that failed again with `gh run rerun <run> --failed`, and remove a draft that
is left. A fault in the code needs a new version. Nothing in a published release can change except its text. A bad one can be deleted, and then no app
offers it any more. Who has it keeps it, so make a new version soon.

## Making a test version

People who turned on "Also get test versions" get it before the others. It is made like every release, with two differences:

1. The pull request only sets `version` in the `Cargo.toml` of the workspace and in both lock files, such as `0.3.0-beta.1`. Leave `changelog.d/` and
   `CHANGELOG.md` alone. The release takes its text from `changelog.d/`, and the finished version gathers the same files.
2. `packaging/release.sh tag` needs `pipx` to show that text.

GitHub shows it as a pre-release, and never as the latest one. The words are `alpha`, `beta` and `rc`, in this order, with a
number from 1 to 999. Only a version that ends with 0 has them: a repair such as 0.3.1 goes to everybody at once.

## The number of a version

A version is three numbers, such as 0.1.0. The first two go up to 255, and the third stays below 50,000. A trial has 0.0.N.

Windows compares three numbers and no words. So a test version has another number there, at the end of the version
before it, which `crates/wrensmith/build/number.rs` makes:

| Version | For Windows |
| --- | --- |
| 0.2.0 | 0.2.0 |
| 0.3.0-alpha.1 | 0.2.50001 |
| 0.3.0-beta.1 | 0.2.55001 |
| 0.3.0-rc.1 | 0.2.60001 |
| 0.3.0 | 0.3.0 |
| 1.0.0-rc.1 | 0.255.60001 |

The list of apps in Windows shows this number, and beside it the name "Wrensmith 0.3.0-beta.1". A `.deb` has 0.3.0~beta.1, which
Debian puts before 0.3.0. Apple allows only three numbers, so the app on macOS has 0.3.0 there, and the app itself says the rest.

## The keys

All of them stand in the environment `release` at GitHub, and the copies in the owner's password manager. Only the owner
puts one there, and it never goes through a file of the repository:

```sh
gh secret set NOTARY_KEY --env release < <the file>
```

| Secret | What it is | Ends |
| --- | --- | --- |
| `MACOS_CERTIFICATE` | The Developer ID Application certificate with its key, as a `.p12` in base64 | 29 January 2028 |
| `MACOS_CERTIFICATE_PASSWORD` | The password of that file | |
| `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER_ID` | A Team Key of App Store Connect with the role Developer | When it is withdrawn at Apple |
| `CERTUM_EMAIL`, `CERTUM_OTP` | The address of the account at Certum, and the secret in the QR code of SimplySign. Who has both can sign in the owner's name | With the certificate |
| `UPDATE_PACKAGES_KEY` | The key of minisign for packages, without a password | Never. Without it no installed app accepts an update any more |

[Apple's page](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/) says how the
Account Holder makes a new certificate. Use the G2 Sub-CA.

## When somebody makes a cask for Homebrew

The app updates itself, so a cask needs `auto_updates true`. `brew upgrade` then leaves an app alone that is as new as the
cask ([Cask Cookbook](https://docs.brew.sh/Cask-Cookbook), read on 31 December 2026).

## A new compiler for DirectX 12

`windows-download.yml` builds `dxcompiler.dll` from its source for each release, and the installer brings it along
([ADR 0040](adr/0040-directx-compiler.md)). A release needs no step for it. Look for a new version when wgpu or Bevy goes up, or when its makers
repair something that we need:

1. Choose a release that is no preview at [DirectXShaderCompiler](https://github.com/microsoft/DirectXShaderCompiler/releases).
   Put its commit, with the full hash, in `.github/actions/windows-compiler/action.yml`. The version goes in
   `packaging/windows/compiler/version.inc`. Its last number starts at 1, and goes up when we build the same version in another way.
2. Compare `LICENSE.TXT` and `ThirdPartyNotices.txt` with the version before, and change
   `site/licences/directx-compiler.txt` and `site/licences.hbs` to fit.
3. Take the same version of Microsoft in `.github/workflows/ci.yml`, with its hash.
4. Start the workflow "Windows download" by hand on the branch. It builds, tests the engine with the new file, and tries the installer. It publishes nothing.
