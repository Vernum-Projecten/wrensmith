#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs the app from its disk image, opens a new project in it, trusts it, plays it and removes the app, all with
# the keys as a person can.
#   play.sh <the .dmg> <folder with the project "played"> <new folder for the pictures>
# crates/wrensmith_project/examples/new_project.rs makes the project, and gives "Run the game" the key F5.
# It takes the keyboard and changes /Applications, so only a workflow may start it.
set -euo pipefail

[[ -n "${GITHUB_ACTIONS:-}" ]] || { echo "error: it takes the keyboard, so only a workflow may start it" >&2; exit 1; }
image="$1" project="$(cd "$2" && pwd)/played" pictures="$3"
app=/Applications/Wrensmith.app
mkdir "$pictures"
# So that the display does not go to sleep while the game is built. A busy Mac at GitHub gives no picture now and then
# all the same.
caffeinate -d -u -w $$ &
# Only a person looks at them, so one that fails says nothing about the app.
picture() { screencapture -x "$pictures/play-$1.png" || echo "there is no picture \"$1\""; }
fail() { picture failed; echo "error: $*" >&2; exit 1; }
runs() { pgrep -f "^$app/Contents/MacOS/wrensmith( |\$)" > /dev/null; }
tell() { osascript -e "tell application \"System Events\" to $1"; }
plays() { pgrep -x played > /dev/null; }
windows() { tell "count windows of (first process whose name is \"$1\")" 2> /dev/null || echo 0; }
press() { # <key code>...
  local key
  tell 'set frontmost of (first process whose name is "wrensmith") to true' || echo "the app did not come to the front"
  for key in "$@"; do sleep 1; tell "key code $key"; done
}

[[ -f "$project/Cargo.toml" ]] || { echo "error: there is no project in $project" >&2; exit 1; }
before="$(cd "$project" && find . -type f | sort)"
place="$(mktemp -d)"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$place" "$image"
ditto "$place/Wrensmith.app" "$app"
hdiutil detach -quiet "$place"

open "$app" --args "$project"
for _ in $(seq 60); do
  [[ "$(windows wrensmith)" -gt 0 ]] && break
  sleep 1
done
[[ "$(windows wrensmith)" -gt 0 ]] || fail "the app has no window after a minute"
# It looks at the project first, and a key counts only when a person could read the question.
sleep 15
picture question
# The focus stands on "Cancel". Behind it come "Open without trust" and "Trust and build".
tab=48 return=36 f5=96
press "$tab" "$tab" "$return"
sleep 15
picture trusted
for minute in $(seq 40); do
  # The key does nothing until the first build is done.
  press "$f5"
  for _ in $(seq 30); do
    runs || fail "the app ended while it built the game"
    plays && break 2
    sleep 2
  done
  echo "no game yet, minute $minute"
  picture building
done
plays || fail "the game does not run after 40 minutes"
sleep 20
picture game
plays || fail "the game ended by itself"
[[ "$(windows played)" -gt 0 ]] || fail "the game has no window"
# The red button of its window.
tell 'click (first button of window 1 of process "played" whose subrole is "AXCloseButton")' > /dev/null
for second in $(seq 60); do
  plays || break
  sleep 1
done
if plays; then fail "the game does not end"; fi
echo "the game ended in second $second"
sleep 5
runs || fail "the app ended with the game"
picture after
osascript -e 'tell application id "eu.wrensmith.Wrensmith" to quit'
for _ in $(seq 30); do
  runs || break
  sleep 1
done
if runs; then fail "the app does not end"; fi
rm -r "$app"
after="$(cd "$project" && find . -path ./target -prune -o -type f -print | sort)"
echo "new files in the project:" "$(comm -13 <(echo "$before") <(echo "$after") | tr '\n' ' ')"
[[ -z "$(comm -23 <(echo "$before") <(echo "$after"))" ]] || fail "a file of the project is gone"
echo "the installed app opened, trusted and played a project"
