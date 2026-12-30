#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Fetches the two files that make an AppImage, and takes them only with the hash that we know.
#   tools.sh <new folder>   prints the variables that package.sh reads
set -euo pipefail

mkdir "${1:?usage: tools.sh <new folder>}"
folder="$(cd "$1" && pwd)"
from=https://github.com/AppImage
curl --proto '=https' -fsSL "$from/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" -o "$folder/appimagetool"
curl --proto '=https' -fsSL "$from/type2-runtime/releases/download/20251108/runtime-x86_64" -o "$folder/runtime"
(
  cd "$folder"
  # A new runtime can hold other libraries. Then site/licences/appimage-runtime.txt changes too.
  sha256sum --check --quiet >&2 <<SUMS
ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0  appimagetool
2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  runtime
SUMS
)
chmod +x "$folder/appimagetool"
echo "APPIMAGETOOL=$folder/appimagetool"
echo "APPIMAGE_RUNTIME=$folder/runtime"
