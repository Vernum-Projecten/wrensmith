#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Proves, on a Debian or Ubuntu that is too old, that both packages say so in words. It runs as root in a
# container that is thrown away.
#   refuse.sh <folder of the packages>
set -euo pipefail

fail() { printf 'error: %s\n%s\n' "$1" "$2" >&2; exit 1; }

app="$(ls "$1"/*.AppImage)"
export APPIMAGE_EXTRACT_AND_RUN=1
if said="$("$app" 2>&1)"; then fail "the AppImage started" "$said"; fi
[[ "$said" = *"needs Ubuntu 24.04 or newer"*"This computer has glibc "* ]] || fail "the AppImage does not say why" "$said"
printf '%s\n' "$said"

apt-get update > /dev/null
if said="$(apt-get install -y ./"$1"/*.deb 2>&1)"; then fail "the .deb was installed" "$said"; fi
[[ "$said" = *"wrensmith : Depends: libc6 (>= 2.39) but "* ]] || fail "apt does not say why" "$said"
grep "Depends" <<< "$said"
