#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes the pictures of docs/guide/first-scene.md again, in the real app. Run it on a Mac when a screen on that page changed, and
# then walk the page by hand as well. The app is hidden and has a home folder of its own, which goes afterwards.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
to="$root/docs/guide/first-scene"
work="$(mktemp -d)"
trap 'rm -r "$work"' EXIT
mkdir -p "$work/home" "$to"

cd "$root"
cargo build --locked -p wrensmith -p wrensmith_engine --features wrensmith/driver
program="$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')/debug/wrensmith"

# A hidden window gets its first picture only with "Show this one".
cat > "$work/steps" <<STEPS
wait 6000
resize 1280 800
click label:"New project…"
wait 1000
screenshot $work/new-project.png
click label:"Create project"
wait 9000
resize 1280 800
click label:"first.bsn, scenes"
wait 3000
click label:"Show this one"
wait 12000
screenshot $work/scene.png
key secondary-shift-a
wait 2000
screenshot $work/add.png
type ball
wait 1000
key enter
wait 3000
key w
wait 1000
key right right right right
wait 2000
screenshot $work/move.png
key end
wait 1500
click label:"Colour, #CBCBCB"
wait 1500
key secondary-a
type #F97316
key enter
wait 1000
key escape
wait 1500
screenshot $work/colour.png
key secondary-s
wait 2000
quit
STEPS

export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
if ! HOME="$work/home" GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1280x800 "$program" < "$work/steps" > "$work/said"; then
  cat "$work/said" >&2
  exit 1
fi
for name in new-project scene add move colour; do
  sips -Z 1600 -s format jpeg -s formatOptions 82 "$work/$name.png" --out "$to/$name.jpg" > /dev/null
done
grep -q "f97316" "$work/home/games/my-game/assets/scenes/first.bsn"
echo "made: $to"
