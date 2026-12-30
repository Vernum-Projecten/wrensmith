#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Prints the version of the app, which stands in Cargo.toml and nowhere else.
#   version.sh [<Cargo.toml>] | version.sh --self-test
set -euo pipefail

version_of() {
  local version
  version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$1")"
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
    || { echo "error: the version in Cargo.toml has to look like 0.1.0" >&2; return 1; }
  printf '%s\n' "$version"
}

if [[ "${1:-}" = --self-test ]]; then
  file="$(mktemp)"
  printf '[package]\nversion = "9.9.9"\n[workspace.package]\nversion = "1.2.3"\n[x]\nversion = "8.8.8"\n' > "$file"
  [[ "$(version_of "$file")" = 1.2.3 ]] || { echo "it read another version" >&2; exit 1; }
  for wrong in '[workspace.package]\nversion = "1.2"' '[package]\nversion = "1.2.3"'; do
    printf '%b\n' "$wrong" > "$file"
    if version_of "$file" 2> /dev/null; then echo "taken: $wrong" >&2; exit 1; fi
  done
  rm "$file"
  echo "version.sh: self-test passed"
  exit
fi
version_of "${1:-"$(dirname "$0")/../Cargo.toml"}"
