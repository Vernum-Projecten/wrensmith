#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Says what a change can break: prints rust=true or false for the app, and bevy=true or
# false for our list of what Bevy has.
#   changed.sh <base> <head>  compare two commits
#   changed.sh --self-test    prove the answers
# Only files that are known to be harmless skip the Rust checks. Anything new or
# unknown runs them. No specification governs this: our own design.
set -euo pipefail

decide() {
  local file any=0 rust=0 bevy=0
  while IFS= read -r file; do
    any=1
    case "$file" in
      # Our list of what Bevy has stands apart from the app.
      tools/bevy-values/* | data/bevy/*) bevy=1 ;;
      # The app holds the logo.
      crates/* | docs/design/brand/*) rust=1 ;;
      # The app and our list have to use the same Bevy.
      Cargo.toml | Cargo.lock) rust=1 bevy=1 ;;
      docs/* | site/* | scripts/site/* | scripts/gh/* | .claude/* | LICENSE* | *.md) ;;
      .github/ISSUE_TEMPLATE/* | .github/dependabot.yml) ;;
      .github/workflows/pages.yml | .github/workflows/ai-statement.yml) ;;
      .github/workflows/bevy-ahead.yml) ;;
      # What we decided about each page of GPUI Kit. The guards always run.
      .github/workflows/gpui-kit-pages.yml | scripts/checks/gpui-kit-pages.sh | data/gpui-kit/*) ;;
      *) rust=1 bevy=1 ;;
    esac
  done
  if [ "$any" = 0 ]; then rust=1 bevy=1; fi
  if [ "$rust" = 1 ]; then echo "rust=true"; else echo "rust=false"; fi
  if [ "$bevy" = 1 ]; then echo "bevy=true"; else echo "bevy=false"; fi
}

if [ "${1:-}" = "--self-test" ]; then
  expect() {
    local rust="$1" bevy="$2" got want
    shift 2
    want="$(printf 'rust=%s\nbevy=%s' "$rust" "$bevy")"
    got="$(printf '%s\n' "$@" | decide)"
    [ "$got" = "$want" ] || { echo "self-test: $* gave $got" >&2; exit 1; }
  }
  expect false false docs/roadmap.md site/index.html README.md
  expect true false docs/roadmap.md crates/wrensmith/src/lib.rs
  expect true false crates/wrensmith/README.md
  expect true false docs/design/brand/icon.svg
  expect true true Cargo.lock
  expect false true docs/research.md data/bevy/parts.toml
  expect true true tools/bevy-values/src/main.rs crates/wrensmith/src/lib.rs
  expect false false data/gpui-kit/pages.txt scripts/checks/gpui-kit-pages.sh
  expect true true .github/workflows/ci.yml
  expect true true something/new.txt
  [ "$(decide < /dev/null)" = "$(printf 'rust=true\nbevy=true')" ] ||
    { echo "self-test: no files" >&2; exit 1; }
  echo "changed: self-test passed"
  exit 0
fi

git diff --name-only "${1:?usage: changed.sh <base> <head>}...${2:?}" | decide
