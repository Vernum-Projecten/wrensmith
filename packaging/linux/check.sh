#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Asks the official tools whether the files for the desktop are right. The tool of Ubuntu 24.04, where the
# packages are made, does not know every line yet, so this runs on the newest one.
# https://www.freedesktop.org/software/appstream/docs/
# https://specifications.freedesktop.org/desktop-entry-spec/latest/
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
sed -e "s/@VERSION@/$("$here/../version.sh" --deb)/" -e "s/@TYPE@/stable/" -e "s/@DATE@/$(date -u +%F)/" \
  "$here/eu.wrensmith.Wrensmith.metainfo.xml" > "$work/eu.wrensmith.Wrensmith.metainfo.xml"
appstreamcli validate --no-net "$work/eu.wrensmith.Wrensmith.metainfo.xml"
# The website is made from this source, so each picture has to be in it, in the size that the file says.
while read -r width height name; do
  found="$(file "$here/../../site/pictures/$name")"
  [[ "$found" = *"PNG image data, $width x $height,"* ]] || { echo "error: $found" >&2; exit 1; }
done < <(sed -nE 's#.*width="([0-9]+)" height="([0-9]+)">https://wrensmith.eu/pictures/([^<]+)</image>.*#\1 \2 \3#p' \
  "$here/eu.wrensmith.Wrensmith.metainfo.xml")
# Debian puts a version that people test before the finished one.
before=0.2.1
for version in 0.3.0-alpha.1 0.3.0-beta.1 0.3.0-beta.10 0.3.0-rc.1 0.3.0; do
  version="$("$here/../version.sh" --deb "$version")"
  dpkg --compare-versions "$before" lt "$version" || { echo "error: $version does not come after $before" >&2; exit 1; }
  before="$version"
done
desktop-file-validate "$here/eu.wrensmith.Wrensmith.desktop"
echo "check.sh: the desktop can show the app"
