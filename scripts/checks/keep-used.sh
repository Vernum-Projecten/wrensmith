#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Takes old builds out of the folder target/debug before a job saves it, so that the cache does not grow (ADR 0029).
#   keep-used.sh lint|test|engine|bevy     keep only what this job of ci.yml uses, and build what is not there yet
#   keep-used.sh --self-test
# Cargo names every file of a build, also those that were there already:
# https://doc.rust-lang.org/cargo/reference/external-tools.html#artifact-messages
# Since Cargo 1.100 each build of a library has a folder of its own, target/debug/build/<library>/<hash>. rust-cache 2.9.3 keeps
# all of them while the library is in use. The layout is internal to Cargo, so with another one this removes nothing.
# `cargo clean gc --max-build-age` can take its place when it is stable: https://doc.rust-lang.org/nightly/cargo/reference/unstable.html#gc
set -euo pipefail

fail() { echo "error: $*" >&2; exit 1; }

# messages "<what Cargo built>"   prints what Cargo says about it
messages() {
  local words toolchain=()
  read -r -a words <<< "$1"
  if [[ "${words[0]}" = +* ]]; then
    toolchain=("${words[0]}")
    words=("${words[@]:1}")
  fi
  cargo ${toolchain[@]+"${toolchain[@]}"} "${words[0]}" --locked --message-format=json "${words[@]:1}"
}

# folders <messages>...   prints the folders that are in use, such as serde/0123456789abcdef
folders() {
  jq -r '(.filenames // [])[], (.executable // empty), (.out_dir // empty) | gsub("\\\\"; "/")
    | capture("/build/(?<it>[^/]+/[0-9a-f]{16})(/|$)").it' "$@" | tr -d '\r' | sort -u
}

keep() {
  local builds=target/debug/build work number=0 what build old=0
  # Beside the target folder, so that moving costs nothing. The computer is gone after the job.
  work="$(mktemp -d ./old-builds-XXXXXX)"
  for what in "$@"; do
    number=$((number + 1))
    messages "$what" > "$work/$number.json" 2> "$work/log" || { cat "$work/log" >&2; fail "cargo $what"; }
  done
  [[ -d "$builds" ]] || fail "$builds is not there"
  folders "$work"/*.json > "$work/used"
  (cd "$builds" && find . -mindepth 2 -maxdepth 2 -type d) | sed 's#^\./##' | { grep -E '/[0-9a-f]{16}$' || true; } | sort > "$work/there"
  if [[ ! -s "$work/used" || ! -s "$work/there" ]]; then
    echo "::warning::Cargo has another layout now, so no old build was removed. Look at scripts/checks/keep-used.sh"
    return
  fi
  while IFS= read -r build; do
    mkdir -p "$work/old/$(dirname "$build")"
    mv "$builds/$build" "$work/old/$build"
    old=$((old + 1))
  done < <(comm -13 "$work/used" "$work/there")
  echo "$old old builds are gone, and $(wc -l < "$work/used" | tr -d ' ') are in use"
}

# job <name>   says what Cargo builds in a job
job() {
  local oldest
  case "$1" in
    lint)
      echo "clippy --workspace --exclude wrensmith_engine --all-targets -- -D warnings"
      echo "doc --workspace --exclude wrensmith_engine --no-deps"
      # The job looks at the oldest Rust of a game only on Linux.
      if [[ "$(uname)" = Linux ]]; then
        oldest="$(cargo metadata --no-deps --format-version 1 |
          jq -er '.packages[] | select(.name == "wrensmith_loader") | .rust_version')" || return 1
        rustup toolchain install "$oldest" --profile minimal >&2 || return 1
        echo "+$oldest check -p wrensmith_loader -p wrensmith_bsn"
      fi
      ;;
    test) echo "test --no-run --workspace --exclude wrensmith_engine" ;;
    engine)
      echo "clippy -p wrensmith_engine --all-targets -- -D warnings"
      echo "test --no-run -p wrensmith_engine"
      echo "doc -p wrensmith_engine --no-deps"
      ;;
    bevy) printf '%s\n' "test --no-run" build ;;
    *) fail "there is no job $1" ;;
  esac
}

self_test() {
  local work left
  work="$(mktemp -d)"
  cd "$work"
  mkdir -p target/debug/build/{serde/1111111111111111/out,serde/2222222222222222/out,sha2/3333333333333333/out,sha2/4444444444444444/out,log/5555555555555555/out}
  # Stands for Cargo. Windows writes the other line, twice in JSON.
  cargo() {
    echo "$*" >> asked
    case "$*" in
      *broken*) echo "it does not build" >&2; return 1 ;;
      *other*) echo '{"reason":"build-finished","success":true}' ;;
      *test*) echo '{"executable":null,"filenames":["/a/target/debug/build/serde/1111111111111111/out/libserde.rlib"]}' ;;
      *) printf '%s\n' '{"out_dir":"C:\\a\\target\\debug\\build\\sha2\\3333333333333333\\out"}' ;;
    esac
  }
  if (keep "test --no-run" "check broken") > /dev/null 2>&1; then fail "it takes a build that does not work"; fi
  (keep "check other") | grep -q "another layout" || fail "it does not say that the layout is another one"
  left="$(find target -mindepth 4 -maxdepth 4 | wc -l | tr -d ' ')"
  [[ "$left" = 5 ]] || fail "it removes what it does not understand"
  : > asked
  keep "test --no-run --workspace" "+1.90.0 clippy -p a -- -D warnings" > /dev/null
  left="$(cd target/debug/build && find . -mindepth 2 -maxdepth 2 | sort | tr '\n' ' ')"
  [[ "$left" = "./serde/1111111111111111 ./sha2/3333333333333333 " ]] || fail "it keeps $left"
  [[ "$(cat asked)" = "test --locked --message-format=json --no-run --workspace
+1.90.0 clippy --locked --message-format=json -p a -- -D warnings" ]] || fail "it asks $(cat asked)"
  echo "keep-used.sh: self-test passed"
}

case "${1:-}" in
  --self-test) self_test ;;
  "" | -*) echo 'usage: keep-used.sh lint|test|engine|bevy | --self-test' >&2; exit 2 ;;
  *)
    cd "$(dirname "$0")/../.."
    commands="$(job "$1")"
    if [[ "$1" = bevy ]]; then cd tools/bevy-values; fi
    built=()
    while IFS= read -r line; do built+=("$line"); done <<< "$commands"
    keep ${built[@]+"${built[@]}"}
    ;;
esac
