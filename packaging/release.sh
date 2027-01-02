#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes a release of the version in Cargo.toml, and docs/releasing.md says how.
#   release.sh tag             look at the commit that is here, and send a signed tag for it after one answer
#   release.sh check           is the commit that is here right for a release?
#   release.sh built           print the number of the run on main that built the packages of this commit, while GitHub has them
#   release.sh text            print the text of the release, which the app shows too
#   release.sh tool <folder>   fetch minisign by its hash, and print where it is
#   release.sh sign <folder>   sign the packages there with the key in UPDATE_PACKAGES_KEY. MINISIGN names the program
#   release.sh whole <folder>  are all packages there, with our signature?
#   release.sh proven <folder> does GitHub prove that our workflow made each package from this commit, on main?
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/.."
version="$("$here/version.sh")"
# The app looks for these names, each with its signature beside it. 0.1.0 wants one beside the .deb too.
packages=("Wrensmith-$version-macos-arm64.tar.gz" "Wrensmith-$version-windows-x86_64.msi"
  "Wrensmith-$version-linux-x86_64.AppImage" "wrensmith_${version}_amd64.deb")
# Only people take this one, and macOS checks it.
image="Wrensmith-$version-macos-arm64.dmg"

fail() { echo "error: $*" >&2; exit 1; }

# The text of a version that people test first is what stands in changelog.d/ now. The files stay for the finished one.
changes() {
  if [[ "$version" != *-* ]]; then cat CHANGELOG.md; return; fi
  command -v pipx > /dev/null || fail "pipx is not there, and the text of a test version needs it: https://pipx.pypa.io"
  pipx run towncrier==26.9.0 build --draft --version "$version"
}

text() {
  changes | awk -v begin="## [$version]" '/^## / { on = index($0, begin) == 1; next } on' | sed '/./,$!d'
}

# Nobody can move or remove a tag, so all of this has to be right before it.
check() {
  local commit found
  commit="$(git rev-parse HEAD)"
  found="$(text)"
  [[ -n "$found" ]] || fail "nothing says what is new in $version"
  # "behind" means that main has this commit and more.
  found="$(gh api "repos/{owner}/{repo}/compare/main...$commit" --jq .status)"
  [[ "$found" = identical || "$found" = behind ]] || fail "main does not have $commit"
  found="$(gh api "repos/{owner}/{repo}/commits/$commit/check-runs?check_name=conclusion&filter=latest" \
    --jq '[.check_runs[].conclusion] | unique | join(" ")')"
  [[ "$found" = success ]] || fail "the checks of $commit say: ${found:-nothing}"
}

built() {
  local commit run there
  commit="$(git rev-parse HEAD)"
  run="$(gh api --method GET "repos/{owner}/{repo}/actions/workflows/release.yml/runs" -f branch=main -f event=workflow_dispatch \
    -f status=success -f head_sha="$commit" --jq '.workflow_runs[0].id // empty')"
  [[ -n "$run" ]] || fail "no green run on main built $commit. This starts one for the newest commit: gh workflow run release.yml --ref main"
  there="$(gh api --method GET "repos/{owner}/{repo}/actions/runs/$run/artifacts" -f name=packages \
    --jq '[.artifacts[] | select(.expired | not)] | length')"
  [[ "$there" -gt 0 ]] || fail "GitHub has no packages of run $run any more. This builds the same commit again: gh run rerun $run"
  echo "$run"
}

tag() {
  local answer=""
  git diff --quiet HEAD || fail "something here is not committed"
  check
  echo "The packages come from run $(built)"
  git log -1 --format='%H%n%s%n'
  text
  printf '\nA tag stays for good. Write %s to send it.\n> ' "$version"
  IFS= read -r answer || true
  [[ "$answer" = "$version" ]] || fail "nothing was done"
  git tag --sign --message "Wrensmith $version" "v$version" HEAD
  git push origin "refs/tags/v$version"
}

tool() {
  local tar=tar name=minisign-2.0.1-linux.tar.gz hash=a6e6f0eb5affcd13b730fcd04acc0537c9260ef03eee0b510af2c35255c4273d
  local -a sum=(sha256sum)
  case "$(uname)" in
    Darwin) sum=(shasum -a 256) name=minisign-2.0.1-macos.zip hash=ee31659a00637be255009ebfe056a3cd99d7fce08bc4e48dfdabf7e89c95aea6 ;;
    # The tar of Windows itself opens a zip, as the one of macOS does. The one of Git does not.
    MINGW*) tar="$SYSTEMROOT/System32/tar.exe" name=minisign-2.0.1-win64.zip hash=c96dba875b7b8ad9c0e5f1341182ee1854f03f8b0315dfd7faa39a9770297bf9 ;;
  esac
  mkdir "$1"
  curl --proto '=https' --fail --silent --show-error --location --retry 3 -o "$1/$name" \
    "https://github.com/jedisct1/minisign/releases/download/2.0.1/$name"
  echo "$hash  $1/$name" | "${sum[@]}" --check --quiet >&2
  "$tar" -xf "$1/$name" -C "$1"
  find "$1" -type f \( -name minisign -o -name minisign.exe \) | grep -v aarch64
}

sign() {
  local name signed=0
  umask 077
  secret="$(mktemp)"
  trap 'rm "$secret"' EXIT
  printf '%s\n' "${UPDATE_PACKAGES_KEY:?the key is not here}" > "$secret"
  cd "$1"
  for name in "${packages[@]}"; do
    if [[ ! -f "$name" ]]; then continue; fi
    "$MINISIGN" -S -W -s "$secret" -t "version:$version file:$name" -x "$name.minisig" -m "$name" > /dev/null
    signed=$((signed + 1))
  done
  [[ "$signed" -gt 0 ]] || fail "no package of $version is in $1"
}

whole() {
  local name key
  # The key that the app has. With another one no installed app would take an update.
  key="$(sed -n 's/.*Self::only("\(RW[^"]*\)").*/\1/p' crates/wrensmith_update/src/setup.rs)"
  cd "$1"
  # Without a signature of Apple, both packages for macOS have another name.
  [[ -f "$image" ]] || fail "$image is not there"
  for name in "${packages[@]}"; do
    [[ "$("$MINISIGN" -V -Q -P "$key" -x "$name.minisig" -m "$name")" = "version:$version file:$name" ]] \
      || fail "$name has a wrong signature"
  done
}

# https://cli.github.com/manual/gh_attestation_verify
comes_from() {
  gh attestation verify "$2" --repo "$GITHUB_REPOSITORY" --signer-workflow "$GITHUB_REPOSITORY/.github/workflows/$1" \
    --source-ref refs/heads/main --source-digest "$GITHUB_SHA" --deny-self-hosted-runners
}

proven() {
  local name
  cd "$1"
  [[ "$(find . -type f | wc -l)" -eq 5 ]] || fail "other files are in $1 too"
  for name in "$image" "${packages[@]}"; do comes_from packages.yml "$name" || fail "nothing proves where $name comes from"; done
  # The check itself has to say no.
  if comes_from release.yml "$name" > /dev/null 2>&1; then fail "another workflow was taken for ours"; fi
  cp "$name" changed
  echo changed >> changed
  if comes_from packages.yml changed > /dev/null 2>&1; then fail "a changed file was taken"; fi
  rm changed
}

case "${1:-}" in
  tag | check | built | text) "$1" ;;
  tool | sign | whole | proven) "$1" "${2:?which folder}" ;;
  *) echo "usage: release.sh tag | check | built | text | tool <folder> | sign <folder> | whole <folder> | proven <folder>" >&2; exit 2 ;;
esac
