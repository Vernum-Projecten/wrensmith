#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes two versions of the real app for a trial, of which the older one updates itself to the newer one.
#   trial.sh versions                     prints the older and the newer one
#   trial.sh key <new folder>             a pair of keys that nobody else trusts
#   trial.sh source <public key>          lets the app here ask this computer, and trust that key
#   trial.sh answer <packages> <key>      signs the newer version, and writes what GitHub would say about it
#   trial.sh serve <packages> <log>       gives all of it to the app, until this ends
# Both versions are 0.0.N and ask an address of the computer they run on, so no app of a person can take one for a release.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
older=0.0.1 newer=0.0.2 address=http://127.0.0.1:8123
fail() { echo "error: $*" >&2; exit 1; }

# Everything else stays as it is, so the count of the changed lines has to be right.
source_here() {
  local setup=crates/wrensmith_update/src/setup.rs updater=crates/wrensmith/src/updates/updater.rs lines
  local found=crates/wrensmith_update/src/place/macos.rs
  [[ -n "${GITHUB_ACTIONS:-}" ]] || fail "it changes the source here, so only a workflow may start it"
  cd "$here/.."
  # shellcheck disable=SC2016 # These are the variables of Perl.
  KEY="$1" ADDRESS="$address/releases.json" perl -pi -e '
    s#https://api\.github\.com/repos/[^"]*#$ENV{ADDRESS}#;
    s/only\("RW[^"]*"\)/only("$ENV{KEY}")/;' "$setup"
  # The app of the trial has no certificate of ours, so neither the installed app nor the new one can be of our team.
  perl -pi -e 's/team: Some\(TEAM\.to_owned\(\)\)/team: None/; s/State, TEAM, TRIAL/State, TRIAL/' "$updater"
  perl -pi -e 's/Ok\(is_ours\(team\.as_deref\(\), ours\)\)/Ok(team.is_none() || is_ours(team.as_deref(), ours))/' "$found"
  git diff --unified=0 -- "$setup" "$updater" "$found"
  lines="$(git diff --numstat -- "$setup" "$updater" "$found" | awk '{ n += $1 } END { print n + 0 }')"
  [[ "$lines" = 5 ]] || fail "$lines lines changed, and not the address, the key and the team of both apps"
}

answer() {
  local one
  "$here/version.sh" --test "$newer"
  for one in "$1"/*-not-signed.*; do if [[ -e "$one" ]]; then mv "$one" "${one/-not-signed/}"; fi; done
  UPDATE_PACKAGES_KEY="$(cat "$2")" "$here/release.sh" sign "$(cd "$1" && pwd)"
  "$here/release.sh" whole "$(cd "$1" && pwd)"
  cd "$1"
  for one in *; do
    jq -n --arg name "$one" --argjson size "$(wc -c < "$one")" --arg url "$address/$one" \
      '{name: $name, size: $size, browser_download_url: $url}'
  done | jq -s --arg tag "v$newer" '[{tag_name: $tag, draft: false, prerelease: false, published_at: (now | todate),
    html_url: "https://wrensmith.eu", body: "### Added\n\n- This is a trial, and not a version of Wrensmith", assets: .}]' \
    > ../releases.json
  mv ../releases.json .
}

case "${1:-}" in
  versions) echo "$older $newer" ;;
  key) mkdir "${2:?which new folder}" && "${MINISIGN:?}" -G -E -W -p "$2/public" -s "$2/secret" > /dev/null ;;
  source) source_here "${2:?which key}" ;;
  answer) answer "${2:?which packages}" "${3:?which key}" ;;
  serve) exec python3 -u -m http.server "${address##*:}" --bind 127.0.0.1 --directory "${2:?which packages}" > "${3:?which log}" 2>&1 ;;
  *) echo "usage: trial.sh versions | key | source | answer | serve" >&2; exit 2 ;;
esac
