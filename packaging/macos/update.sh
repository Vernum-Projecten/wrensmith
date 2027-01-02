#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Lets the real app update itself, with the keys as a person can, and looks whether the settings and the project stay.
#   update.sh <folder for the pictures> <folder with the projects> <older .dmg> <version it becomes> <log of the server>
# crates/wrensmith_project/examples/new_project.rs makes the projects and the settings, and gives "Check for updates" F6
# and "Go to the next part" F7.
# It takes the keyboard and changes /Applications, so only a workflow may start it.
set -euo pipefail

[[ -n "${GITHUB_ACTIONS:-}" ]] || { echo "error: it takes the keyboard, so only a workflow may start it" >&2; exit 1; }
pictures="$1" project="$(cd "$2" && pwd)/played" second="$(cd "$2" && pwd)/second" version="$4" log="$5"
settings="$HOME/Library/Application Support/eu.wrensmith.Wrensmith/settings.toml"
recent="$HOME/Library/Application Support/eu.wrensmith.Wrensmith/data/recent.toml"
app=/Applications/Wrensmith.app
program="$app/Contents/MacOS/wrensmith"
mkdir -p "$pictures"
picture() { screencapture -x "$pictures/update-$1.png" || echo "there is no picture \"$1\""; }
fail() { picture failed; echo "error: $*" >&2; exit 1; }
runs() { pgrep -f "^$program( |\$)" > /dev/null; }
tell() { osascript -e "tell application \"System Events\" to $1"; }
windows() { tell 'count windows of (first process whose name is "wrensmith")' 2> /dev/null || echo 0; }
wait_for_window() {
  for _ in $(seq 60); do [[ "$(windows)" -gt 0 ]] && return; sleep 1; done
  fail "the app has no window after a minute"
}
tab=48 return=36 escape=53 f6=97 f7=98 down=125 close='13 using command down'
press() {
  local key
  tell 'set frontmost of (first process whose name is "wrensmith") to true' || echo "the app did not come to the front"
  for key in "$@"; do sleep 1; tell "key code $key"; done
}
in_front() { tell 'name of front window of (first process whose frontmost is true)' 2> /dev/null || true; }
files() { (cd "$project" && find . -type f -exec shasum -a 256 {} + | sort -k 2); }

cp "$settings" "$pictures/settings-before.toml"
files > "$pictures/files-before.txt"
# The version of Bevy stands in these, and an update of the app never moves a project to another one (ADR 0032).
for one in Cargo.toml Cargo.lock wrensmith.toml; do
  grep -qF "./$one" "$pictures/files-before.txt" || fail "the project has no $one"
done
place="$(mktemp -d)"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$place" "$3"
ditto "$place/Wrensmith.app" "$app"
hdiutil detach -quiet "$place"
old="$("$program" --version)"
echo "before: $old"
[[ "$old" != "wrensmith $version" ]] || fail "the app has the new version already"
for one in "$second" "$project"; do
  # Without "-n" macOS brings the app that runs to the front, and it hears of no project.
  open -n "$app" --args "$one"
  wait_for_window
  sleep 15
  # The focus stands on "Cancel". Behind it comes "Open without trust".
  press "$tab" "$return"
  sleep 10
done
# The bar at the left, the list of scenes, its search, and then the only scene.
press "$f7" "$f7" "$tab" "$down" "$return"
sleep 5
grep -qF "$project" "$recent" || fail "the app does not remember the project"
picture opened
press "$f6"
sleep 10
picture offered
# The focus stands on the button that changes nothing. Behind it comes "Install update".
press "$tab" "$return"
for _ in $(seq 60); do grep -q "GET /Wrensmith-$version-macos-arm64.tar.gz" "$log" && break; sleep 1; done
grep -q "GET /Wrensmith-$version-macos-arm64.tar.gz" "$log" || fail "the app downloads nothing"
sleep 60
picture ready
# Again from the start, because the button for the download is gone. Behind "Close" comes "Restart".
press "$escape" "$f6"
sleep 5
press "$tab"
picture restart
press "$return"
for _ in $(seq 90); do [[ "$("$program" --version 2> /dev/null)" = "wrensmith $version" ]] && break; sleep 1; done
now="$("$program" --version)"
echo "after: $now"
[[ "$now" = "wrensmith $version" ]] || fail "the app is still $now"
sleep 10
runs || fail "the new version did not start"
# Nobody helps it to the front.
for _ in $(seq 60); do [[ "$(in_front)" = Played* ]] && break; sleep 1; done
picture after
[[ "$(in_front)" = Played* ]] || fail "in front is \"$(in_front)\", and not the project of before"
[[ "$(tell 'exists (first window of (first process whose name is "wrensmith") whose name starts with "Second")')" = true ]] ||
  fail "the second project is not open again"
# This closes a scene in the middle, and the whole project when none is there.
press "$f7" "$f7" "$f7" "$close"
sleep 5
picture scene
[[ "$(in_front)" = Played* ]] || fail "the scene is not open again"
press "$close"
sleep 5
[[ "$(in_front)" != Played* ]] || fail "nothing tells whether the scene was open"
cmp "$settings" "$pictures/settings-before.toml" || fail "the settings are others"
grep -qF "$project" "$recent" || fail "the project is not in the list any more"
files | diff "$pictures/files-before.txt" - || fail "a file of the project changed"
echo "the real app became $version, with its settings, and both projects and the scene are open again"
