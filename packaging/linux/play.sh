#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Opens a new project in the installed app, trusts it, and plays it, all with the keys as a person can.
#   play.sh <folder for the pictures> <folder with the project "played"> <program> [<argument>...]
# crates/wrensmith_project/examples/new_project.rs makes the project, and gives "Run the game" the key F5.
# It needs xvfb, openbox, xdotool and imagemagick, a driver for Vulkan, Rust, and what a game of Bevy needs to build.
set -euo pipefail

if [[ -z "${PLAY_INSIDE:-}" ]]; then
  PLAY_INSIDE=1 exec xvfb-run -a -s "-screen 0 1280x800x24" "$0" "$@"
fi
pictures="$1" project="$(cd "$2" && pwd)/played"
shift 2
fail() { picture failed; echo "error: $*" >&2; exit 1; }
windows() { xdotool search --onlyvisible --name '.' 2> /dev/null | sort -u || true; }
# Only a person looks at them, so one that fails says nothing about the app.
picture() { import -window root "$pictures/play-$1.png" || echo "there is no picture \"$1\""; }
# The numbers of the keys, because xdotool of Ubuntu 26.04 sends Alt+F5 when it is asked for F5.
f4=70 f5=71
press() { # <window> <key>...
  local window="$1" key
  shift
  xdotool windowactivate --sync "$window"
  for key in "$@"; do xdotool key --clearmodifiers "$key"; sleep 1; done
}

[[ -f "$project/Cargo.toml" ]] || { echo "error: there is no project in $project" >&2; exit 1; }
before="$(cd "$project" && find . -type f | sort)"
openbox &
manager=$!
"$@" "$project" &
app=$!
trap 'kill "$app" 2> /dev/null && wait "$app" || true; kill "$manager" 2> /dev/null || true' EXIT

for _ in $(seq 60); do
  kill -0 "$app" 2> /dev/null || fail "the app ended"
  window="$(xdotool search --onlyvisible --class wrensmith 2> /dev/null | head -1 || true)"
  [[ -n "$window" ]] && break
  sleep 1
done
[[ -n "$window" ]] || fail "the app has no window after a minute"
# It looks at the project first, and a click counts only when a person could read the question.
sleep 15
picture question
# The focus stands on "Cancel". Behind it come "Open without trust" and "Trust and build".
press "$window" Tab Tab Return
sleep 15
picture trusted
for one in $(windows); do echo "window $one: $(xdotool getwindowname "$one")"; done
# The project has a window of its own, and the manager gave it the keyboard.
window="$(xdotool getactivewindow)"
echo "the keys go to $window, $(xdotool getwindowname "$window")"
known="$(windows)"
game=""
for minute in $(seq 40); do
  # The key does nothing until the first build is done.
  press "$window" "$f5"
  for _ in $(seq 30); do
    kill -0 "$app" 2> /dev/null || fail "the app ended while it built the game"
    game="$(comm -13 <(echo "$known") <(windows) | head -1)"
    [[ -n "$game" ]] && break 2
    sleep 2
  done
  echo "no game yet, minute $minute"
  picture building
done
[[ -n "$game" ]] || fail "the game has no window after 40 minutes"
sleep 20
picture game
xdotool getwindowname "$game" > /dev/null 2>&1 || fail "the game ended by itself"
import -window "$game" "$pictures/play-game-alone.png"
colours="$(identify -format %k "$pictures/play-game-alone.png")"
[[ "$colours" -gt 100 ]] || fail "the game shows nothing, only $colours colours"
# The processor draws, so an answer can take a while.
press "$game" "alt+$f4"
for second in $(seq 60); do
  pgrep -x played > /dev/null || break
  sleep 1
done
if pgrep -x played > /dev/null; then fail "the game does not end"; fi
echo "the game ended in second $second"
sleep 5
kill -0 "$app" 2> /dev/null || fail "the app ended with the game"
picture after
after="$(cd "$project" && find . -path ./target -prune -o -type f -print | sort)"
echo "new files in the project:" "$(comm -13 <(echo "$before") <(echo "$after") | tr '\n' ' ')"
[[ -z "$(comm -23 <(echo "$before") <(echo "$after"))" ]] || fail "a file of the project is gone"
echo "the installed app opened, trusted and played a project"
