#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Starts a program without a screen, and waits until its window is there, stays and shows something.
#   try.sh <picture of the window> <program> [<argument>...]
# It ends with 3 when the window is there and shows nothing. TRY_SERVER has more words for Xvfb.
# It needs xvfb, xdotool and imagemagick, and a driver for Vulkan.
set -euo pipefail

picture="$1"
shift
if [[ -z "${TRY_INSIDE:-}" ]]; then
  TRY_INSIDE=1 exec xvfb-run -a -s "-screen 0 1280x800x24 ${TRY_SERVER:-}" "$0" "$picture" "$@"
fi
"$@" &
app=$!
trap 'kill "$app" 2> /dev/null && wait "$app" || true' EXIT
window=""
for _ in $(seq 60); do
  kill -0 "$app" 2> /dev/null || { echo "the program ended" >&2; exit 1; }
  if window="$(xdotool search --onlyvisible --class wrensmith | head -1)" && [[ -n "$window" ]]; then break; fi
  sleep 1
done
[[ -n "$window" ]] || { echo "no window after a minute" >&2; exit 1; }
sleep 5
kill -0 "$app" || { echo "the program ended after its window came" >&2; exit 1; }
import -window root "$picture"
colours="$(identify -format %k "$picture")"
[[ "$colours" -gt 100 ]] || { echo "the window shows nothing, only $colours colours" >&2; exit 3; }
echo "the window is there: $(xdotool getwindowname "$window")"
