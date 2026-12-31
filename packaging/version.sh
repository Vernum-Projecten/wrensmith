#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Prints the version of the app, which stands in Cargo.toml and nowhere else.
#   version.sh [<Cargo.toml>] | version.sh --self-test
#   version.sh --check <folder>   asks both programs in a folder whether they are this version
# The check starts the programs, so it belongs in the job that builds them, and never beside a secret.
set -euo pipefail

version_of() {
  local version
  version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$1")"
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
    || { echo "error: the version in Cargo.toml has to look like 0.1.0" >&2; return 1; }
  printf '%s\n' "$version"
}

# check <folder> <version>
check() {
  local name said
  for name in wrensmith wrensmith_engine; do
    said="$("$1/$name" --version | tr -d '\r')"
    [[ "$said" = "$name $2" ]] || { echo "error: $name says '$said', and this is $2" >&2; return 1; }
  done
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
  folder="$(mktemp -d)"
  for name in wrensmith wrensmith_engine; do
    printf '#!/bin/sh\necho "%s 1.2.3"\n' "$name" > "$folder/$name"
    chmod +x "$folder/$name"
  done
  check "$folder" 1.2.3 || { echo "the right version was refused" >&2; exit 1; }
  if check "$folder" 1.2.4 2> /dev/null; then echo "another version was taken" >&2; exit 1; fi
  rm -r "$folder"
  echo "version.sh: self-test passed"
  exit
fi
if [[ "${1:-}" = --check ]]; then
  check "${2:?which folder}" "$(version_of "$(dirname "$0")/../Cargo.toml")"
  exit
fi
version_of "${1:-"$(dirname "$0")/../Cargo.toml"}"
