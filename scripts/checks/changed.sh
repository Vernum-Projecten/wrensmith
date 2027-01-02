#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Says what a change can break: prints rust=true or false for the app, bevy=true or false for
# our list of what Bevy has, parts=true or false for starting each part of it in a game, and
# engine=true or false for the engine.
#   changed.sh <base> <head>  compare two commits
#   changed.sh --builds <base> <head>   print true when the saved builds can get another name, else false
#   changed.sh --self-test    prove the answers
# Only files that are known to be harmless skip the Rust checks. Anything new or
# unknown runs them. No specification governs this: our own design.
set -euo pipefail

decide() {
  local file any=0 rust=0 bevy=0 parts=0 engine=0
  while IFS= read -r file; do
    any=1
    case "$file" in
      # The tool stands apart from the app. The app holds our list of what Bevy has.
      tools/bevy-values/* | data/bevy/*.md) bevy=1 parts=1 ;;
      data/bevy/*) bevy=1 parts=1 rust=1 ;;
      # Only the library for games uses the engine.
      crates/wrensmith_engine/* | crates/wrensmith_game/* | tools/yard/*) engine=1 ;;
      # Both programs get their version on Windows from these.
      crates/wrensmith/build/number.rs | crates/wrensmith/build/resource.rs | crates/wrensmith/build/version.rc) rust=1 engine=1 ;;
      # The engine is made from these, and its tests from the last one.
      crates/wrensmith_link/* | crates/wrensmith_place/* | crates/wrensmith_scene/* | crates/wrensmith_bsn/* | \
        crates/wrensmith_project/*) rust=1 engine=1 ;;
      # It names parts of Bevy, and the engine and our list use it.
      crates/wrensmith_loader/*) rust=1 bevy=1 engine=1 ;;
      # The app holds the logo.
      crates/* | docs/design/brand/*) rust=1 ;;
      # The engine and our list have to use the same Bevy.
      Cargo.toml | Cargo.lock) rust=1 bevy=1 engine=1 ;;
      docs/* | site/* | scripts/site/* | scripts/gh/* | scripts/design/* | .claude/* | LICENSE* | *.md) ;;
      .github/ISSUE_TEMPLATE/* | .github/dependabot.yml) ;;
      .github/workflows/pages.yml | .github/workflows/ai-statement.yml) ;;
      .github/workflows/bevy-ahead.yml) ;;
      data/gpui-kit/*) ;;
      *) rust=1 bevy=1 parts=1 engine=1 ;;
    esac
  done
  if [[ "$any" = 0 ]]; then rust=1 bevy=1 parts=1 engine=1; fi
  if [[ "$rust" = 1 ]]; then echo "rust=true"; else echo "rust=false"; fi
  if [[ "$bevy" = 1 ]]; then echo "bevy=true"; else echo "bevy=false"; fi
  if [[ "$parts" = 1 ]]; then echo "parts=true"; else echo "parts=false"; fi
  if [[ "$engine" = 1 ]]; then echo "engine=true"; else echo "engine=false"; fi
}

# What gives a saved build its name: https://github.com/Swatinem/rust-cache/blob/v2.9.3/README.md#cache-details
# The variables of a job count too, and they are in ci.yml.
builds() {
  if grep -qE '(^|/)(Cargo\.(toml|lock)|rust-toolchain(\.toml)?|\.cargo/config\.toml)$|^\.github/workflows/ci\.yml$'; then
    echo true
  else
    echo false
  fi
}

if [[ "${1:-}" = "--self-test" ]]; then
  expect() {
    local rust="$1" bevy="$2" parts="$3" engine="$4" got want
    shift 4
    want="$(printf 'rust=%s\nbevy=%s\nparts=%s\nengine=%s' "$rust" "$bevy" "$parts" "$engine")"
    got="$(printf '%s\n' "$@" | decide)"
    [[ "$got" = "$want" ]] || { echo "self-test: $* gave $got" >&2; exit 1; }
  }
  expect false false false false docs/roadmap.md site/index.html scripts/design/boards/Main.html README.md
  expect true false false false docs/roadmap.md crates/wrensmith/src/lib.rs
  expect true false false false crates/wrensmith/README.md
  expect false false false true crates/wrensmith_engine/src/lib.rs
  expect false false false true crates/wrensmith_game/src/lib.rs
  expect false false false true tools/yard/src/looks.rs
  expect true false false true crates/wrensmith_link/src/lib.rs
  for crate in place scene bsn project; do
    expect true false false true "crates/wrensmith_$crate/src/lib.rs"
  done
  expect true false false false crates/wrensmith_process/src/lib.rs
  expect true true false true crates/wrensmith_loader/src/parts/listed.rs
  expect true false false true crates/wrensmith/build/version.rc
  expect true false false false docs/design/brand/icon.svg
  expect true true false true Cargo.lock
  expect true true true false docs/research.md data/bevy/parts.toml
  expect false true true false tools/bevy-values/src/main.rs
  expect true true true false tools/bevy-values/src/main.rs crates/wrensmith/src/lib.rs
  expect false false false false data/gpui-kit/pages.txt
  expect true true true true .github/workflows/ci.yml
  expect true true true true something/new.txt
  [[ "$(decide < /dev/null)" = "$(printf 'rust=true\nbevy=true\nparts=true\nengine=true')" ]] ||
    { echo "self-test: no files" >&2; exit 1; }
  for file in Cargo.lock crates/wrensmith/Cargo.toml tools/bevy-values/Cargo.lock rust-toolchain.toml .cargo/config.toml .github/workflows/ci.yml; do
    [[ "$(printf 'README.md\n%s\n' "$file" | builds)" = true ]] || { echo "self-test: $file changes no build" >&2; exit 1; }
  done
  [[ "$(printf '%s\n' crates/wrensmith/src/lib.rs docs/Cargo.toml.md .github/workflows/night.yml | builds)" = false ]] ||
    { echo "self-test: code changes the saved builds" >&2; exit 1; }
  echo "changed: self-test passed"
  exit 0
fi

if [[ "${1:-}" = "--builds" ]]; then
  # In a variable, because grep stops at the first one and git then fails.
  files="$(git diff --name-only "${2:?usage: changed.sh --builds <base> <head>}...${3:?}")"
  builds <<< "$files"
  exit 0
fi

git diff --name-only "${1:?usage: changed.sh <base> <head>}...${2:?}" | decide
