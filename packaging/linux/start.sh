#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Proves what AppRun does with a version of glibc that is too old, new enough or unknown. Small programs
# stand for the app, for getconf and for the tools that show a window.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/app dir/usr/bin" "$work/tools"
sed "s/@GLIBC@/2.39/" "$here/AppRun" > "$work/app dir/AppRun"
printf '#!/bin/sh\necho "started $*"\n' > "$work/app dir/usr/bin/wrensmith"
chmod +x "$work/app dir/AppRun" "$work/app dir/usr/bin/wrensmith"
for tool in sh dirname readlink sort head; do ln -s "$(command -v "$tool")" "$work/tools/$tool"; done

# start <what getconf says>   starts it with these tools alone
start() {
  rm -f "$work/tools/getconf" "$work/shown"
  if [[ -n "$1" ]]; then printf '#!/bin/sh\necho "%s"\n' "$1" > "$work/tools/getconf"; chmod +x "$work/tools/getconf"; fi
  PATH="$work/tools" DISPLAY=:0 WAYLAND_DISPLAY="" "$work/app dir/AppRun" "a b" 2>&1 || true
}
check() { # <what getconf says> <text that has to come>
  local said
  said="$(start "$1")"
  [[ "$said" = *"$2"* ]] || { printf 'with "%s" it says: %s\n' "$1" "$said" >&2; exit 1; }
}

for enough in "glibc 2.39" "glibc 2.41" "glibc 2.100" ""; do check "$enough" "started a b"; done
rm "$work/tools/sort"
check "glibc 2.36" "started a b"
ln -s "$(command -v sort)" "$work/tools/sort"
check "glibc 2.36" "This computer has glibc 2.36."
# A tool that ends with 1, as when somebody closes its window, does not open the next one.
for tool in kdialog xmessage; do
  # shellcheck disable=SC2016 # The tool itself reads its name.
  printf '#!/bin/sh\necho "${0##*/}" >> "%s"\nexit 1\n' "$work/shown" > "$work/tools/$tool"
  chmod +x "$work/tools/$tool"
done
check "glibc 2.36" "needs Ubuntu 24.04 or newer"
[[ "$(cat "$work/shown")" = kdialog ]] || { echo "not one window: $(cat "$work/shown")" >&2; exit 1; }
echo "start.sh: AppRun answers right"
