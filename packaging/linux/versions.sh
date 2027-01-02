#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs the versions that people test, and then the finished one, over each other with apt. No version may be installed.
#   versions.sh <the .deb>
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -r "$work"' EXIT
chmod 755 "$work" # So that the user of apt can read the packages.
# The same package with another number, because apt looks at nothing else.
dpkg-deb --raw-extract "$1" "$work/files"
for version in 0.3.0-beta.1 0.3.0-rc.1 0.3.0; do
  debian="$("$here/../version.sh" --deb "$version")"
  sed -i "s/^Version: .*/Version: $debian/" "$work/files/DEBIAN/control"
  dpkg-deb -Znone --root-owner-group --build "$work/files" "$work/$version.deb" > /dev/null
  sudo apt-get install -y --no-install-recommends "$work/$version.deb"
  found="$(dpkg-query --show --showformat='${Version}' wrensmith)"
  [[ "$found" = "$debian" ]] || { echo "error: $found is installed, and not $debian" >&2; exit 1; }
done
if sudo apt-get install -y --no-install-recommends "$work/0.3.0-rc.1.deb"; then
  echo "error: a test version went over the finished one" >&2
  exit 1
fi
sudo apt-get remove -y wrensmith
echo "versions.sh: each version goes over the one before it, and none goes back"
