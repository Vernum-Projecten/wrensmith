#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Takes old builds out of the folder target/debug before a job saves it, so that the cache does not grow (ADR 0029).
#   keep-used.sh lint|test|engine|bevy     keep only what this job of ci.yml uses, and build what is not there yet
#   keep-used.sh --found [folder]          write down which builds the saved set had, before the job builds anything
#   keep-used.sh --self-test
# When the set that was found had every library already, it sets SAME_LIBRARIES, and the job does not save it under another name.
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

# folders <which> <messages>...   prints the folders that are in use, such as serde/0123456789abcdef
#   all, or outside for the libraries alone, because rust-cache never saves our own crates
folders() {
  local which="$1"
  shift
  jq -r --arg which "$which" 'select($which == "all" or ((.package_id // "") | startswith("path+") | not))
    | (.filenames // [])[], (.executable // empty), (.out_dir // empty) | gsub("\\\\"; "/")
    | capture("/build/(?<it>[^/]+/[0-9a-f]{16})(/|$)").it' "$@" | tr -d '\r' | sort -u
}

# there   prints the folders that are there
there() {
  (cd target/debug/build && find . -mindepth 2 -maxdepth 2 -type d) | sed 's#^\./##' | { grep -E '/[0-9a-f]{16}$' || true; } | sort
}

# rust-cache takes this file away before it saves the folder.
found() {
  if [[ -d target/debug/build ]]; then there > target/found; fi
}

keep() {
  local builds=target/debug/build work number=0 what build old=0 new
  # Beside the target folder, so that moving costs nothing. The computer is gone after the job.
  work="$(mktemp -d ./old-builds-XXXXXX)"
  for what in "$@"; do
    number=$((number + 1))
    messages "$what" > "$work/$number.json" 2> "$work/log" || { cat "$work/log" >&2; fail "cargo $what"; }
  done
  [[ -d "$builds" ]] || fail "$builds is not there"
  folders all "$work"/*.json > "$work/used"
  folders outside "$work"/*.json > "$work/libraries"
  there > "$work/there"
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
  # Without an answer the job saves.
  if [[ -s target/found && -s "$work/libraries" ]]; then
    new="$(comm -13 target/found "$work/libraries" | wc -l | tr -d ' ')"
    echo "$new builds of libraries were not in the set that was found"
    if [[ "$new" = 0 ]]; then echo "SAME_LIBRARIES=true" >> "${GITHUB_ENV:-/dev/null}"; fi
  fi
}

# job <name>   says what Cargo builds in a job
job() {
  local oldest
  case "$1" in
    lint)
      echo "clippy --workspace --exclude wrensmith_engine --exclude wrensmith_game --all-targets -- -D warnings"
      echo "doc --workspace --exclude wrensmith_engine --exclude wrensmith_game --no-deps"
      # The job looks at the oldest Rust of a game only on Linux.
      if [[ "$(uname)" = Linux ]]; then
        oldest="$(cargo metadata --no-deps --format-version 1 |
          jq -er '.packages[] | select(.name == "wrensmith_loader") | .rust_version')" || return 1
        rustup toolchain install "$oldest" --profile minimal >&2 || return 1
        echo "+$oldest check -p wrensmith_loader -p wrensmith_bsn"
      fi
      ;;
    test) echo "test --no-run --workspace --exclude wrensmith_engine --exclude wrensmith_game" ;;
    engine)
      echo "clippy -p wrensmith_engine --all-targets -- -D warnings"
      [[ "$(uname -s)" != Linux ]] || echo "clippy -p wrensmith_game --all-features -- -D warnings"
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
  export GITHUB_ENV="$work/output"
  : > output
  found
  [[ ! -e target/found ]] || fail "it found something where nothing is"
  mkdir -p target/debug/build/{serde/1111111111111111/out,serde/2222222222222222/out,sha2/3333333333333333/out,sha2/4444444444444444/out,log/5555555555555555/out}
  # Stands for Cargo. Windows writes the other line, twice in JSON.
  cargo() {
    echo "$*" >> asked
    case "$*" in
      *broken*) echo "it does not build" >&2; return 1 ;;
      *other*) echo '{"reason":"build-finished","success":true}' ;;
      *ours*) echo '{"package_id":"path+file:///a/ours#0.1.0","filenames":["/a/target/debug/build/ours/6666666666666666/out/libours.rlib"]}' ;;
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
  [[ ! -s output ]] || fail "it calls a set the same that it knows nothing of"
  # The set had serde, and no sha2.
  echo serde/1111111111111111 > target/found
  keep "test --no-run" "clippy" > /dev/null
  [[ ! -s output ]] || fail "it does not see a new library"
  found
  # Our own crate is never in a set.
  mkdir -p target/debug/build/ours/6666666666666666
  keep "test --no-run" "clippy" "build ours" > /dev/null
  [[ "$(cat output)" = "SAME_LIBRARIES=true" ]] || fail "it does not see that nothing is new"
  echo "keep-used.sh: self-test passed"
}

case "${1:-}" in
  --self-test) self_test ;;
  --found)
    cd "$(dirname "$0")/../../${2:-.}"
    found
    ;;
  "" | -*) echo 'usage: keep-used.sh lint|test|engine|bevy | --found [folder] | --self-test' >&2; exit 2 ;;
  *)
    cd "$(dirname "$0")/../.."
    commands="$(job "$1")"
    if [[ "$1" = bevy ]]; then cd tools/bevy-values; fi
    built=()
    while IFS= read -r line; do built+=("$line"); done <<< "$commands"
    keep ${built[@]+"${built[@]}"}
    ;;
esac
