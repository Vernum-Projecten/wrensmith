#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Asks the official tools whether the files for the desktop are right. The tool of Ubuntu 22.04, where the
# packages are made, does not know every line yet, so this runs on the newest one.
# https://www.freedesktop.org/software/appstream/docs/
# https://specifications.freedesktop.org/desktop-entry-spec/latest/
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
sed -e "s/@VERSION@/$("$here/../version.sh")/" -e "s/@DATE@/$(date -u +%F)/" \
  "$here/eu.wrensmith.Wrensmith.metainfo.xml" > "$work/eu.wrensmith.Wrensmith.metainfo.xml"
appstreamcli validate --no-net "$work/eu.wrensmith.Wrensmith.metainfo.xml"
desktop-file-validate "$here/eu.wrensmith.Wrensmith.desktop"
echo "check.sh: the desktop can show the app"
