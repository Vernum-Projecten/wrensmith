#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Starts the app where something is missing or strange, and looks at what a person and other programs get.
#   others.sh words <program>    without a driver for Vulkan, a message has to say what is wrong
#   others.sh paths <program>    with library paths of a person, and small programs that stand for Git and Cargo
# It needs xvfb and the tools of dbus.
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

case "${1:-}" in
  words | paths) "$1" "${2:?which program}" ;;
  *) echo "usage: others.sh words|paths <program>" >&2; exit 2 ;;
esac
