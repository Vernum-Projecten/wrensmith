#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Lets the real app update itself, with the keys as a person can, and looks whether the settings and the project stay.
#   update.sh <folder for the pictures> <folder with the projects> <older AppImage> <version it becomes> <log of the server>
# crates/wrensmith_project/examples/new_project.rs makes the projects and the settings, and gives "Check for updates" F6
# and "Go to the next part" F7.
# It needs xvfb, openbox, xdotool and imagemagick, and a driver for Vulkan.
set -euo pipefail

if [[ -z "${PLAY_INSIDE:-}" ]]; then
  PLAY_INSIDE=1 exec xvfb-run -a -s "-screen 0 1280x800x24" "$0" "$@"
fi
pictures="$1" project="$(cd "$2" && pwd)/played" second="$(cd "$2" && pwd)/second" version="$4" log="$5"
settings="${XDG_CONFIG_HOME:-$HOME/.config}/wrensmith/settings.toml"
recent="${XDG_DATA_HOME:-$HOME/.local/share}/wrensmith/recent.toml"
app="$HOME/Applications/Wrensmith.AppImage"
mkdir -p "$HOME/Applications" "$pictures"
cp "$3" "$app"
chmod +x "$app"
picture() { import -window root "$pictures/update-$1.png" || echo "there is no picture \"$1\""; }
fail() { picture failed; echo "error: $*" >&2; exit 1; }
# The numbers of the keys, because xdotool of Ubuntu 26.04 sends Alt+F5 when it is asked for F5. The one of Escape is 9,
# and that would press the digit.
tab=23 return=36 escape=Escape f6=72 f7=73 down=116
press() { for key in "$@"; do xdotool key --clearmodifiers "$key"; sleep 1; done; }
wait_for_window() {
  local window
  for _ in $(seq 60); do
    window="$(xdotool search --onlyvisible --class wrensmith 2> /dev/null | tail -1 || true)"
    if [[ -n "$window" ]]; then xdotool windowactivate --sync "$window"; return; fi
    sleep 1
  done
  fail "the app has no window after a minute"
}
in_front() { xdotool getactivewindow getwindowname 2> /dev/null || true; }
files() { (cd "$project" && find . -type f -exec sha256sum {} + | sort -k 2); }

old="$("$app" --version)"
echo "before: $old"
[[ "$old" != "wrensmith $version" ]] || fail "the app has the new version already"
cp "$settings" "$pictures/settings-before.toml"
files > "$pictures/files-before.txt"
# The version of Bevy stands in these, and an update of the app never moves a project to another one (ADR 0032).
for one in Cargo.toml Cargo.lock wrensmith.toml; do
  grep -qF "./$one" "$pictures/files-before.txt" || fail "the project has no $one"
done
openbox &
manager=$!
trap 'pkill -x wrensmith || true; kill "$manager" 2> /dev/null || true' EXIT
for one in "$second" "$project"; do
  "$app" "$one" &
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
for _ in $(seq 60); do grep -q "GET /Wrensmith-$version-linux-x86_64.AppImage" "$log" && break; sleep 1; done
grep -q "GET /Wrensmith-$version-linux-x86_64.AppImage" "$log" || fail "the app downloads nothing"
sleep 45
picture ready
# Again from the start, because the button for the download is gone. Behind "Close" comes "Restart".
press "$escape" "$f6"
sleep 5
press "$tab"
picture restart
press "$return"
for _ in $(seq 60); do [[ "$("$app" --version 2> /dev/null)" = "wrensmith $version" ]] && break; sleep 1; done
now="$("$app" --version)"
echo "after: $now"
[[ "$now" = "wrensmith $version" ]] || fail "the app is still $now"
sleep 10
# Nobody helps it to the front.
for _ in $(seq 60); do [[ "$(in_front)" = Played* ]] && break; sleep 1; done
picture after
[[ "$(in_front)" = Played* ]] || fail "in front is \"$(in_front)\", and not the project of before"
xdotool search --name '^Second' > /dev/null || fail "the second project is not open again"
# This closes a scene in the middle, and the whole project when none is there.
press "$f7" "$f7" "$f7" ctrl+w
sleep 5
picture scene
[[ "$(in_front)" = Played* ]] || fail "the scene is not open again"
press ctrl+w
sleep 5
[[ "$(in_front)" != Played* ]] || fail "nothing tells whether the scene was open"
cmp "$settings" "$pictures/settings-before.toml" || fail "the settings are others"
grep -qF "$project" "$recent" || fail "the project is not in the list any more"
files | diff "$pictures/files-before.txt" - || fail "a file of the project changed"
echo "the real app became $version, with its settings, and both projects and the scene are open again"
