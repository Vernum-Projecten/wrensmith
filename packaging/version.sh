#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Prints the version of the app, which stands in Cargo.toml and nowhere else. It is three numbers. Only before a version that
# ends with 0, people can test one such as 0.3.0-beta.1 (crates/wrensmith/build/number.rs).
#   version.sh
#   version.sh --deb [<version>]   in the form of Debian, where 0.3.0~beta.1 comes before 0.3.0
#   version.sh --check <folder> [<program>]   asks both programs in a folder, or one, whether they are this version
#   version.sh --test <0.0.N> [<folder>]   gives the source here the version of a trial
# The check starts the programs, so it belongs in the job that builds them, and never beside a secret.
set -euo pipefail

version_of() {
  local version
  version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$1")"
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.([0-9]+|0-(alpha|beta|rc)\.[1-9][0-9]{0,2})$ ]] \
    || { echo "error: the version in Cargo.toml has to look like 0.1.0 or 0.3.0-beta.1" >&2; return 1; }
  printf '%s\n' "$version"
}

# check <folder> <version> <program>...
check() {
  local folder="$1" version="$2" name said
  shift 2
  for name in "$@"; do
    said="$("$folder/$name" --version | tr -d '\r')"
    [[ "$said" = "$name $version" ]] || { echo "error: $name says '$said', and this is $version" >&2; return 1; }
  done
}

# test_version <0.0.N> <folder>   writes it in Cargo.toml and in the entries of our own crates in Cargo.lock
test_version() {
  local old file
  [[ "$1" =~ ^0\.0\.[1-9][0-9]*$ ]] || { echo "error: a trial has a version such as 0.0.7" >&2; return 1; }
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

if [[ "${1:-}" = --deb ]]; then
  version="${2:-"$(version_of "$(dirname "$0")/../Cargo.toml")"}"
  # https://www.debian.org/doc/debian-policy/ch-controlfields.html#version
  tr - '~' <<< "$version"
  exit
fi
if [[ "${1:-}" = --check ]]; then
  folder="${2:?which folder}"
  shift 2
  if [[ $# -eq 0 ]]; then set -- wrensmith wrensmith_engine; fi
  check "$folder" "$(version_of "$(dirname "$0")/../Cargo.toml")" "$@"
  exit
fi
if [[ "${1:-}" = --test ]]; then
  test_version "${2:?which version}" "${3:-"$(dirname "$0")/.."}"
  exit
fi
version_of "$(dirname "$0")/../Cargo.toml"
