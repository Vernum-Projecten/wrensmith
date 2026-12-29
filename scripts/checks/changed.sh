#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Says whether a change can break the Rust code: prints rust=true or rust=false.
#   changed.sh <base> <head>  compare two commits
#   changed.sh --self-test    prove the answers
# Only files that are known to be harmless skip the Rust checks. Anything new or
# unknown runs them. No specification governs this: our own design.
set -euo pipefail

decide() {
  local file any=0
  while IFS= read -r file; do
    any=1
    case "$file" in
      # The app holds the logo.
      crates/* | docs/design/brand/*) echo "rust=true"; return ;;
      docs/* | site/* | scripts/site/* | scripts/gh/* | .claude/* | LICENSE* | *.md) ;;
      .github/ISSUE_TEMPLATE/* | .github/workflows/pages.yml | .github/workflows/ai-statement.yml) ;;
      *) echo "rust=true"; return ;;
    esac
  done
  if [ "$any" = 1 ]; then echo "rust=false"; else echo "rust=true"; fi
}

if [ "${1:-}" = "--self-test" ]; then
  expect() {
    local want="$1" got
    shift
    got="$(printf '%s\n' "$@" | decide)"
    [ "$got" = "rust=$want" ] || { echo "self-test: $* gave $got" >&2; exit 1; }
  }
  expect false docs/roadmap.md site/index.html README.md
  expect true docs/roadmap.md crates/wrensmith/src/lib.rs
  expect true crates/wrensmith/README.md
  expect true docs/design/brand/icon.svg
  expect true Cargo.lock
  expect true .github/workflows/ci.yml
  expect true something/new.txt
  [ "$(decide < /dev/null)" = "rust=true" ] || { echo "self-test: no files" >&2; exit 1; }
  echo "changed: self-test passed"
  exit 0
fi

git diff --name-only "${1:?usage: changed.sh <base> <head>}...${2:?}" | decide
