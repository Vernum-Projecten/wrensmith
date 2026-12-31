#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Prints the version of the app, which stands in Cargo.toml and nowhere else. It is three numbers, because Windows
# would take 0.1.0-rc.1 and 0.1.0-rc.2 for the same one.
#   version.sh [<Cargo.toml>] | version.sh --self-test
#   version.sh --check <folder>   asks both programs in a folder whether they are this version
#   version.sh --test <0.0.N> [<folder>]   gives the source here the version of a test release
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

# test_version <0.0.N> <folder>   writes it in Cargo.toml and in the entries of our own crates in Cargo.lock
test_version() {
  local old file
  [[ "$1" =~ ^0\.0\.[1-9][0-9]*$ ]] || { echo "error: a test release has a version such as 0.0.7" >&2; return 1; }
  old="$(version_of "$2/Cargo.toml")"
  file="$(mktemp)"
  awk -v new="$1" '/^\[/ { inside = ($0 == "[workspace.package]") }
    inside && /^version = / { $0 = "version = \"" new "\"" } { print }' "$2/Cargo.toml" > "$file"
  cat "$file" > "$2/Cargo.toml"
  # An entry with a source comes from somebody else.
  awk -v RS= -v ORS='\n\n' -v old="version = \"$old\"" -v new="version = \"$1\"" '
    /\nname = "wrensmith/ && !/\nsource = / { sub(old, new) } { print }' "$2/Cargo.lock" | sed -e '$ d' > "$file"
  cat "$file" > "$2/Cargo.lock"
  rm "$file"
}

if [[ "${1:-}" = --self-test ]]; then
  file="$(mktemp)"
  printf '[package]\nversion = "9.9.9"\n[workspace.package]\nversion = "1.2.3"\n[x]\nversion = "8.8.8"\n' > "$file"
  [[ "$(version_of "$file")" = 1.2.3 ]] || { echo "it read another version" >&2; exit 1; }
  for wrong in '[workspace.package]\nversion = "1.2"' '[package]\nversion = "1.2.3"' '[workspace.package]\nversion = "1.2.3-rc.1"'; do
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
  printf '[workspace.package]\nversion = "1.2.3"\n[workspace.dependencies]\nversion = "1.2.3"\n' > "$folder/Cargo.toml"
  printf 'version = 4\n\n[[package]]\nname = "wrensmith"\nversion = "1.2.3"\n\n%s\n' \
    $'[[package]]\nname = "wrensmith_of_others"\nversion = "1.2.3"\nsource = "x"' > "$folder/Cargo.lock"
  test_version 0.0.7 "$folder"
  [[ "$(version_of "$folder/Cargo.toml")" = 0.0.7 && "$(grep -c '1.2.3' "$folder/Cargo.toml")" = 1 ]] \
    || { echo "Cargo.toml has another version" >&2; exit 1; }
  [[ "$(grep '^version' "$folder/Cargo.lock" | tr '\n' ' ')" = 'version = 4 version = "0.0.7" version = "1.2.3" ' ]] \
    || { echo "Cargo.lock has other versions" >&2; exit 1; }
  if test_version 0.1.0 "$folder" 2> /dev/null; then echo "a real version was taken for a test" >&2; exit 1; fi
  rm -r "$folder"
  echo "version.sh: self-test passed"
  exit
fi
if [[ "${1:-}" = --check ]]; then
  check "${2:?which folder}" "$(version_of "$(dirname "$0")/../Cargo.toml")"
  exit
fi
if [[ "${1:-}" = --test ]]; then
  test_version "${2:?which version}" "${3:-"$(dirname "$0")/.."}"
  exit
fi
version_of "${1:-"$(dirname "$0")/../Cargo.toml"}"
