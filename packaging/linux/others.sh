#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Starts the app where something is missing or strange, and looks at what a person and other programs get.
#   others.sh words <program>    without a driver for Vulkan, a message has to say what is wrong
#   others.sh paths <program>    with library paths of a person, and small programs that stand for Git and Cargo
#   others.sh ready <program>    the check of a new version opens no window and leaves nothing behind
#   others.sh starts <program> <picture>    after two starts without a window, the third one asks the person
#   others.sh finds <program or .desktop file>    started by the desktop, it finds tools that only the shell of a person knows
# It needs xvfb and the tools of dbus. `starts` also needs zenity, jq, xdotool and imagemagick, and `finds` needs gio.
set -euo pipefail

if [[ -z "${TRY_INSIDE:-}" ]]; then
  TRY_INSIDE=1 exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x800x24" "$0" "$@"
fi
work="$(mktemp -d)"
app=""
# shellcheck disable=SC2329 # The trap calls it.
clean() {
  # shellcheck disable=SC2046 # Each number is a word.
  kill $(jobs -p) 2> /dev/null || true
  wait 2> /dev/null || true
  rm -r "$work"
}
trap clean EXIT
mkdir -p "$work/tools" "$work/home" "$work/seen" "$work/libraries of mine"
export HOME="$work/home" XDG_DATA_HOME="$work/home/data" XDG_CONFIG_HOME="$work/home/config" XDG_CACHE_HOME="$work/home/cache"

# wait_for_something   until a file in the folder "seen" has something in it
wait_for_something() {
  for _ in $(seq 60); do
    if [[ -n "$(find "$work/seen" -type f -size +0)" ]]; then sleep 5; return; fi
    sleep 1
  done
  echo "nothing came. The app said:" >&2
  tail -30 "$work/said" >&2
  exit 1
}

words() {
  # Without a window the app sends a notification to the desktop, and this hears what goes over the bus.
  dbus-monitor --session "type='method_call'" > "$work/bus" 2>&1 &
  "$1" > "$work/said" 2>&1 &
  app=$!
  for _ in $(seq 60); do
    if grep -q "driver of your graphics card" "$work/bus"; then
      grep "string " "$work/bus" | grep -i "wrensmith\|driver" | sort -u
      return
    fi
    sleep 1
  done
  echo "nobody says what is missing. The app said:" >&2
  tail -30 "$work/said" "$work/bus" >&2
  exit 1
}

paths() {
  local mine="$work/libraries of mine" tool wrong=0
  for tool in git cargo rustc rustup; do
    printf '#!/bin/sh\nenv > "%s/seen/%s.$$"\necho "%s 0.0.0"\n' "$work" "$tool" "$tool" > "$work/tools/$tool"
    chmod +x "$work/tools/$tool"
  done
  LD_LIBRARY_PATH="$mine" PATH="$work/tools:$PATH" "$1" > "$work/said" 2>&1 &
  app=$!
  wait_for_something
  kill -0 "$app" || { echo "the app ended" >&2; tail -30 "$work/said" >&2; exit 1; }
  for tool in "$work/seen"/*; do
    echo "${tool##*/} got $(grep '^LD_LIBRARY_PATH=' "$tool" || echo 'no library path')"
    grep -qxF "LD_LIBRARY_PATH=$mine" "$tool" || wrong=1
    if grep -E '^(APPIMAGE|APPDIR|OWD|ARGV0)=|\.mount_|appimage_extracted' "$tool"; then wrong=1; fi
    grep -q "^PATH=$work/tools:" "$tool" || { grep '^PATH=' "$tool"; wrong=1; }
  done
  [[ "$wrong" = 0 ]] || { echo "a program got something of the package" >&2; exit 1; }
}

# has_count <number>   until so many starts without a window are written down
has_count() {
  for _ in $(seq 1200); do
    [[ "$(jq -r .without_a_window "$XDG_DATA_HOME/wrensmith/starts.json" 2> /dev/null)" = "$1" ]] && return
    sleep 0.05
  done
  echo "the app did not count $1 starts without a window. It said:" >&2
  tail -30 "$work/said" >&2
  exit 1
}

# window_of <class>   prints the window, or nothing after a minute
window_of() {
  for _ in $(seq 60); do
    xdotool search --onlyvisible --class "$1" 2> /dev/null | head -1 | grep . && return
    sleep 1
  done
}

ready() {
  local before said
  mkdir "$work/temporary"
  before="$(find "$work" | sort)"
  # Without a screen, so that a window would be an error.
  said="$(env -u DISPLAY -u WAYLAND_DISPLAY TMPDIR="$work/temporary" "$1" --self-check)"
  [[ "$said" = "wrensmith "*" is ready" ]] || { echo "the check says: $said" >&2; exit 1; }
  # An AppImage takes its mount away right after its end.
  for _ in $(seq 50); do
    [[ "$before" = "$(find "$work" | sort)" ]] && break
    sleep 0.2
  done
  diff <(echo "$before") <(find "$work" | sort) || { echo "the check left these behind" >&2; exit 1; }
  echo "$said, and it left nothing behind"
}

starts() {
  local start window
  for start in 1 2; do
    "$1" >> "$work/said" 2>&1 &
    app=$!
    has_count "$start"
    # As a crash before the window. It must not end well.
    kill -KILL "$app"
    wait "$app" 2> /dev/null || true
    has_count "$start"
  done
  "$1" >> "$work/said" 2>&1 &
  app=$!
  window="$(window_of zenity)"
  [[ -n "$window" ]] || { echo "the third start asks nothing" >&2; tail -30 "$work/said" >&2; exit 1; }
  sleep 3
  import -window root "$2"
  [[ -z "$(xdotool search --onlyvisible --class wrensmith 2> /dev/null)" ]] || { echo "the app did not wait" >&2; exit 1; }
  # "Not now" lets the app go on.
  xdotool windowfocus --sync "$window"
  xdotool key Escape
  [[ -n "$(window_of wrensmith)" ]] || { echo "the app did not go on" >&2; tail -30 "$work/said" >&2; exit 1; }
  has_count 0
  echo "the third start asked, went on, and the count is back at 0"
}

# stand_in <name> <what it says>
stand_in() {
  printf '#!/bin/sh\nprintf "%s"\n' "$2" > "$mine/$1"
  chmod +x "$mine/$1"
}

finds() {
  local mine="$work/tools of mine" logs="$HOME/.local/state/wrensmith/logs" found="" start=("$1") number
  # Nothing else has these versions, so only the shell can have named the folder.
  mkdir "$mine"
  stand_in git 'git version 2.77.7\n'
  stand_in cargo 'cargo 1.987.0\n'
  stand_in rustc 'release: 1.987.0\nhost: x86_64-unknown-linux-gnu\n'
  echo "the shell is $(getent passwd "$(id -u)" | cut -d: -f7)"
  echo "export PATH=\"$mine:\$PATH\"" | tee "$HOME/.bash_profile" > "$HOME/.zprofile"
  if [[ "$1" = *.desktop ]]; then start=(gio launch "$1"); fi
  # What a desktop gives a program that somebody clicks, and nothing of this shell.
  env -i HOME="$HOME" DISPLAY="$DISPLAY" XAUTHORITY="${XAUTHORITY:-}" PATH=/usr/bin:/bin "${start[@]}" > "$work/said" 2>&1 &
  for _ in $(seq 60); do
    found="$(cat "$logs"/*.log 2> /dev/null | grep -F "a tool was found" || true)"
    if grep -qF 'part=Git version="2.77.7"' <<< "$found" && grep -qF 'part=Rust version="1.987.0"' <<< "$found" \
      && grep -qF part=CCompiler <<< "$found"; then
      echo "$found"
      number="$(pgrep -n -x wrensmith)"
      kill "$number"
      for _ in $(seq 30); do kill -0 "$number" 2> /dev/null || return 0; sleep 1; done
      echo "the app does not end" >&2
      exit 1
    fi
    sleep 1
  done
  echo "the app does not find the tools of the shell. It wrote:" >&2
  tail -40 "$logs"/*.log "$work/said" >&2
  exit 1
}

case "${1:-}" in
  ready) ready "${2:?which program}" ;;
  starts) starts "${2:?which program}" "${3:?which picture}" ;;
  words | paths | finds) "$1" "${2:?which program}" ;;
  *) echo "usage: others.sh words|paths|ready|finds|starts <program> [<picture>]" >&2; exit 2 ;;
esac
