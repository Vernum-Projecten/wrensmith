#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes a release of the version in Cargo.toml, and docs/releasing.md says how.
#   release.sh tag             look at the newest commit of main, and send a signed tag for it after one answer
#   release.sh check           is the commit that is here right for a release?
#   release.sh text            print the text of the release, which the app shows too
#   release.sh tool <folder>   fetch minisign by its hash, and print where it is
#   release.sh sign <folder>   sign the packages with the key in UPDATE_PACKAGES_KEY. MINISIGN names the program
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/.."
version="$("$here/version.sh")"
# The app looks for these names.
packages=("Wrensmith-$version-macos-arm64.dmg" "Wrensmith-$version-macos-arm64.tar.gz" "Wrensmith-$version-windows-x86_64.msi"
  "Wrensmith-$version-linux-x86_64.AppImage" "wrensmith_${version}_amd64.deb")

fail() { echo "error: $*" >&2; exit 1; }

text() {
  awk -v begin="## [$version]" '/^## / { on = index($0, begin) == 1; next } on' CHANGELOG.md | sed '/./,$!d'
}

# Nobody can move or remove a tag, so all of this has to be right before it.
check() {
  local commit found
  commit="$(git rev-parse HEAD)"
  [[ -n "$(text)" ]] || fail "CHANGELOG.md says nothing about $version"
  # "behind" means that main has this commit and more.
  found="$(gh api "repos/{owner}/{repo}/compare/main...$commit" --jq .status)"
  [[ "$found" = identical || "$found" = behind ]] || fail "main does not have $commit"
  found="$(gh api "repos/{owner}/{repo}/commits/$commit/check-runs?check_name=conclusion&filter=latest" \
    --jq '[.check_runs[].conclusion] | unique | join(" ")')"
  [[ "$found" = success ]] || fail "the checks of $commit say: ${found:-nothing}"
}

tag() {
  local answer=""
  git fetch --quiet origin main
  git diff --quiet HEAD FETCH_HEAD || fail "check out the newest commit of main first"
  check
  git log -1 --format='%H%n%s%n'
  text
  printf '\nA tag stays for good. Write %s to send it.\n> ' "$version"
  IFS= read -r answer || true
  [[ "$answer" = "$version" ]] || fail "nothing was done"
  git tag --sign --message "Wrensmith $version" "v$version" FETCH_HEAD
  git push origin "refs/tags/v$version"
}

tool() {
  local name=minisign-2.0.1-linux.tar.gz hash=a6e6f0eb5affcd13b730fcd04acc0537c9260ef03eee0b510af2c35255c4273d
  if [[ "$(uname)" = Darwin ]]; then
    name=minisign-2.0.1-macos.zip hash=ee31659a00637be255009ebfe056a3cd99d7fce08bc4e48dfdabf7e89c95aea6
  fi
  mkdir "$1"
  curl --proto '=https' --fail --silent --show-error --location --retry 3 -o "$1/$name" \
    "https://github.com/jedisct1/minisign/releases/download/2.0.1/$name"
  echo "$hash  $1/$name" | shasum -a 256 --check --quiet >&2
  # The one of macOS reads a .zip too.
  tar -xf "$1/$name" -C "$1"
  find "$1" -type f -name minisign | grep -v aarch64
}

sign() {
  local name key words
  # The one that the app has. With another one no installed app would take an update.
  key="$(sed -n 's/.*Self::only("\(RW[^"]*\)").*/\1/p' crates/wrensmith_update/src/setup.rs)"
  umask 077
  secret="$(mktemp)"
  trap 'rm "$secret"' EXIT
  printf '%s\n' "${UPDATE_PACKAGES_KEY:?the key is not here}" > "$secret"
  cd "$1"
  # A package without a signature of Apple has another name, so it is missing here.
  for name in "${packages[@]}"; do
    words="version:$version file:$name"
    "$MINISIGN" -S -W -s "$secret" -t "$words" -x "$name.minisig" -m "$name" > /dev/null
    [[ "$("$MINISIGN" -V -Q -P "$key" -x "$name.minisig" -m "$name")" = "$words" ]] || fail "$name has a wrong signature"
  done
  shasum -a 256 "${packages[@]}" > SHA256SUMS
}

case "${1:-}" in
  tag | check | text) "$1" ;;
  tool | sign) "$1" "${2:?which folder}" ;;
  *) echo "usage: release.sh tag | check | text | tool <folder> | sign <folder>" >&2; exit 2 ;;
esac
