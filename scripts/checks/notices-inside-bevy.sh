#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Finds who is named inside the source of the Bevy that we ship, and holds our page with the licences to
# it. cargo-about reads the licence of a whole library, and not a notice inside one of its files.
#   notices-inside-bevy.sh              compare the source with notices-inside-bevy.txt and the page
#   notices-inside-bevy.sh --self-test  prove the answers
# It finds a copyright, a licence, code that came from an address, and each project on GitHub, GitLab or
# Shadertoy. Work of others that says none of these stays unseen. Needs cargo and jq.
# No specification governs this: our own design.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"

die() { echo "notices-inside-bevy: $*" >&2; exit 1; }

# Prints once who is named in the text files of these folders.
named() {
  LC_ALL=C grep -rIhoiE \
    -e 'copyright ?(©|\(c\)|\[?[0-9]{4}).*' \
    -e '.*(-licensed|\(mit license\)|licensed under|adapted under).*' \
    -e 'adapted from <?https?://[^ >)]*' \
    -e '(github|gitlab|shadertoy)\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(/(issues|pull|discussions))?' "$@" |
    sed -E -e 's#^[ /*!>]+##' -e 's#[[:space:]]+$##' |
    { LC_ALL=C grep -vE '/(issues|pull|discussions)$|^github\.com/(bevyengine|gfx-rs|rust-lang)/' || true; } |
    LC_ALL=C sort -u
}

# Compares the names in $1 with the list $2, the page $3, about.toml $4 and the built features $5.
compare() {
  local names="$1" list="$2" page="$3" about="$4" features="$5" wrong=0 name answer why known
  known="$(grep -vE '^#|^$' "$list" | sed 's/ | .*//' | LC_ALL=C sort)"
  while IFS= read -r name; do
    [[ -n "$name" ]] || continue
    echo "Bevy names this, and notices-inside-bevy.txt has no answer: $name"
    wrong=1
  done < <(LC_ALL=C comm -13 <(printf '%s\n' "$known" | LC_ALL=C sort -u) "$names")
  while IFS= read -r name; do
    [[ -n "$name" ]] || continue
    echo "This is gone from Bevy, or stands twice in the list: $name"
    wrong=1
  done < <(LC_ALL=C comm -23 <(printf '%s\n' "$known") "$names")
  while IFS= read -r name; do
    why="${name##* | }"
    answer="${name% | *}"
    answer="${answer##* | }"
    case "$answer" in
      page) grep -qF -- "$why" "$page" || { echo "The page does not have \"$why\": $name"; wrong=1; } ;;
      about) grep -qF -- "$why" "$about" || { echo "about.toml does not have \"$why\": $name"; wrong=1; } ;;
      off)
        if grep -qF -- "${why% *} feature \"${why#* }\"" "$features"; then
          echo "This feature is built now, so the page needs the notice: $name"
          wrong=1
        fi
        ;;
      link) ;;
      *) echo "No answer that we know: $name"; wrong=1 ;;
    esac
  done < <(grep -vE '^#|^$' "$list")
  return "$wrong"
}

self_test() {
  local work out
  work="$(mktemp -d)"
  mkdir "$work/src"
  printf '%s\n' '// Copyright (c) 2020 Somebody' '/// See https://github.com/a/b/blob/main/c.rs.' \
    '// https://github.com/a/tracker/issues/3' '// https://github.com/bevyengine/bevy' > "$work/src/a.rs"
  printf '%s\n' ' * from Them (MIT-licensed)' '/// code adapted from https://example.com/a' > "$work/src/b.wesl"
  named "$work/src" > "$work/names"
  printf '%s\n' 'Copyright (c) 2020 Somebody' 'adapted from https://example.com/a' \
    'from Them (MIT-licensed)' 'github.com/a/b' > "$work/expected"
  diff "$work/expected" "$work/names" || die "self-test: other names were found"
  echo 'Somebody and example.com/a' > "$work/page"
  echo 'b.wesl' > "$work/about"
  echo '└── bevy_a feature "std"' > "$work/features"
  printf '%s\n' '# text' 'Copyright (c) 2020 Somebody | page | Somebody' \
    'adapted from https://example.com/a | page | example.com/a' \
    'from Them (MIT-licensed) | about | b.wesl' 'github.com/a/b | off | bevy_a more' > "$work/good"
  try() { compare "$work/names" "$1" "$work/page" "$work/about" "$work/features"; }
  out="$(try "$work/good")" || die "self-test: a good list failed: $out"
  refuse() {
    if out="$(try "$work/bad")"; then die "self-test: passed: $1"; fi
    grep -qF -- "$2" <<< "$out" || die "self-test: another reason for $1: $out"
  }
  sed '/Somebody/d' "$work/good" > "$work/bad"
  refuse 'a new notice' 'has no answer: Copyright (c) 2020 Somebody'
  { cat "$work/good"; echo 'github.com/x/y | link | gone'; } > "$work/bad"
  refuse 'a name that is gone' 'gone from Bevy'
  { cat "$work/good"; echo 'github.com/a/b | link | twice'; } > "$work/bad"
  refuse 'a name that stands twice' 'stands twice'
  sed 's/| Somebody/| nobody.txt/' "$work/good" > "$work/bad"
  refuse 'a notice that the page lacks' 'The page does not have'
  sed 's/| b.wesl/| c.wesl/' "$work/good" > "$work/bad"
  refuse 'a notice that about.toml lacks' 'about.toml does not have'
  sed 's/bevy_a more/bevy_a std/' "$work/good" > "$work/bad"
  refuse 'a feature that is built' 'built now'
  sed 's/| off |/| maybe |/' "$work/good" > "$work/bad"
  refuse 'a wrong answer' 'No answer that we know'
  echo "notices-inside-bevy: self-test passed"
}

check() {
  local work folders=() folder
  work="$(mktemp -d)"
  cd "$root"
  cargo tree --locked --package wrensmith_engine --edges normal,features --target all > "$work/features"
  # Each crate of Bevy that the engine builds on any system.
  sed -nE 's/.*[^a-z](bevy[a-z0-9_-]*) v([0-9][^ ]*).*/\1 \2/p' "$work/features" | sort -u > "$work/crates"
  cargo metadata --locked --format-version 1 |
    jq -r '.packages[] | "\(.name) \(.version)\t\(.manifest_path)"' > "$work/packages"
  while IFS=$'\t' read -r name folder; do
    if grep -qxF -- "$name" "$work/crates"; then folders[${#folders[@]}]="$(dirname "$folder")/src"; fi
  done < "$work/packages"
  # An empty or broken answer of Cargo must not pass.
  [[ "${#folders[@]}" -ge 40 ]] || die "found only ${#folders[@]} crates of Bevy"
  named ${folders[@]+"${folders[@]}"} > "$work/names"
  compare "$work/names" "$root/scripts/checks/notices-inside-bevy.txt" "$root/site/licences.hbs" \
    "$root/about.toml" "$work/features" || die "read each new one, and give it an answer"
  echo "notices-inside-bevy: the page has every notice in ${#folders[@]} crates of Bevy"
}

case "${1:-}" in
  --self-test) self_test ;;
  '') check ;;
  *) die "usage: notices-inside-bevy.sh [--self-test]" ;;
esac
