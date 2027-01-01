#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes two versions of the real app for a trial, of which the older one updates itself to the newer one (ADR 0047).
#   trial.sh versions                           prints the older and the newer one
#   trial.sh keys <new folder>                  two pairs of keys that nobody else trusts
#   trial.sh source <packages> <versions>       lets the app here ask this computer, and trust these two public keys
#   trial.sh website <packages> <keys> <new folder>   signs the newer version, and makes what the app asks for
#   trial.sh serve <website> <log>              gives it to the app, until this ends
# Both versions are 0.0.N and ask an address of the computer they run on, so no app of a person can take one for a release.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
older=0.0.1 newer=0.0.2 port=8123
fail() { echo "error: $*" >&2; exit 1; }

keys() {
  local one
  mkdir "$1"
  for one in packages versions; do "${MINISIGN:?}" -G -E -W -p "$1/$one.pub" -s "$1/$one.key" > /dev/null; done
}

# Everything else stays as it is, so the count of the changed lines has to be right.
source_here() {
  local setup=crates/wrensmith_update/src/setup.rs updater=crates/wrensmith/src/updates/updater.rs lines
  local found=crates/wrensmith_update/src/place/macos.rs
  [[ -n "${GITHUB_ACTIONS:-}" ]] || fail "it changes the source here, so only a workflow may start it"
  cd "$here/.."
  # shellcheck disable=SC2016 # These are the variables of Perl.
  PACKAGES="$1" VERSIONS="$2" PORT="$port" perl -pi -e '
    s#https://wrensmith\.eu/updates/\{line\}#http://127.0.0.1:$ENV{PORT}/{line}#;
    if (/fn of_packages/) { $key = $ENV{PACKAGES} }
    if (/fn of_versions/) { $key = $ENV{VERSIONS} }
    s/only\("RW[^"]*"\)/only("$key")/ if $key;' "$setup"
  # The app of the trial has no certificate of ours, so neither the installed app nor the new one can be of our team.
  perl -pi -e 's/team: Some\(TEAM\.to_owned\(\)\)/team: None/; s/State, TEAM, TRIAL/State, TRIAL/' "$updater"
  perl -pi -e 's/Ok\(is_ours\(team\.as_deref\(\), ours\)\)/Ok(team.is_none() || is_ours(team.as_deref(), ours))/' "$found"
  git diff --unified=0 -- "$setup" "$updater" "$found"
  lines="$(git diff --numstat -- "$setup" "$updater" "$found" | awk '{ n += $1 } END { print n + 0 }')"
  [[ "$lines" = 6 ]] || fail "$lines lines changed, and not the address, the two keys and the team of both apps"
}

website() {
  local made="$1" keys="$2" new="$3" work one
  work="$(mktemp -d)"
  WRENSMITH_KEY_packages="$(tail -1 "$keys/packages.pub")"
  WRENSMITH_KEY_versions="$(tail -1 "$keys/versions.pub")"
  export WRENSMITH_KEY_packages WRENSMITH_KEY_versions
  while IFS= read -r one; do mv "$one" "${one/-not-signed/}"; done < <(find "$made" -name '*-not-signed.*')
  "$here/release.sh" gather "$made" "$new" "$newer"
  UPDATE_PACKAGES_KEY="$(cat "$keys/packages.key")" "$here/versions.sh" sign-packages "$new" "$newer"
  # What GitHub would say about such a release.
  (cd "$new" && for one in *; do
    jq -n --arg name "$one" --arg hash "sha256:$(sha256sum "$one" | cut -d' ' -f1)" --argjson size "$(wc -c < "$one")" \
      --arg url "http://127.0.0.1:$port/$one" '{name: $name, digest: $hash, size: $size, browser_download_url: $url}'
  done) | jq -s --arg tag "test-$newer" '{tag_name: $tag, draft: true, prerelease: true, created_at: (now | todate),
    html_url: "https://wrensmith.eu", body: "## New\n- This is a trial, and not a version of Wrensmith", assets: .}' > "$work/release.json"
  mkdir "$work/lines"
  "$here/versions.sh" from "$work/release.json" "$new" "$work/lines/0.x.json"
  UPDATE_VERSIONS_KEY="$(cat "$keys/versions.key")" "$here/versions.sh" sign "$work/lines"
  mv "$work/lines/"* "$new/"
}

case "${1:-}" in
  versions) echo "$older $newer" ;;
  keys) keys "${2:?which new folder}" ;;
  source) source_here "${2:?which key for packages}" "${3:?which key for versions}" ;;
  website) website "${2:?which packages}" "${3:?which keys}" "${4:?which new folder}" ;;
  serve) exec python3 -u -m http.server "$port" --bind 127.0.0.1 --directory "${2:?which website}" > "${3:?which log}" 2>&1 ;;
  *) echo "usage: trial.sh versions | keys | source | website | serve" >&2; exit 2 ;;
esac
