#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Looks at the tag of a release of the compiler for DirectX 12 (ADR 0040), such as dxc-1.10.2611-1.
#   tag.sh wanted          print the tag that version.inc wants
#   tag.sh look <tag>      hold the version, the signature and main against it, and print its commit
#   tag.sh --self-test
# It asks GitHub with `gh`, about GH_REPO.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

fail() { echo "error: $*" >&2; exit 1; }

wanted() {
  local version
  version="$(sed -n 's/^#define RC_FILE_VERSION "\([0-9.]*\)"$/\1/p' "$here/version.inc")"
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "version.inc has no version"
  printf 'dxc-%s-%s\n' "${version%.*}" "${version##*.}"
}

look() {
  local tag="$1" kind commit state
  [[ "$tag" = "$(wanted)" ]] || fail "version.inc wants the tag $(wanted), and not $tag"
  read -r kind commit < <(gh api "repos/{owner}/{repo}/git/ref/tags/$tag" --jq '.object | "\(.type) \(.sha)"')
  [[ "$kind" = tag ]] || fail "$tag has no signature"
  read -r kind commit < <(gh api "repos/{owner}/{repo}/git/tags/$commit" --jq '"\(.verification.verified) \(.object.sha)"')
  [[ "$kind" = true ]] || fail "GitHub does not know who signed $tag"
  [[ "$commit" =~ ^[0-9a-f]{40}$ ]] || fail "$tag names no commit"
  # "behind" means that main has this commit and more.
  state="$(gh api "repos/{owner}/{repo}/compare/main...$commit" --jq .status)"
  [[ "$state" = identical || "$state" = behind ]] || fail "main does not have $commit"
  printf '%s\n' "$commit"
}

self_test() {
  local tag sha=1111111111111111111111111111111111111111 found
  # Not the names in `look`, which would hide these.
  local is_a is_signed stands
  tag="$(wanted)"
  # Stands for GitHub.
  gh() {
    case "$2" in
      */git/ref/tags/*) echo "$is_a $sha" ;;
      */git/tags/*) echo "$is_signed $sha" ;;
      */compare/main...*) echo "$stands" ;;
      *) return 1 ;;
    esac
  }
  is_a=tag is_signed=true stands=behind
  [[ "$(look "$tag")" = "$sha" ]] || fail "it refuses a good tag"
  for found in "commit true behind" "tag false behind" "tag true ahead" "tag true diverged"; do
    read -r is_a is_signed stands <<< "$found"
    if (look "$tag") > /dev/null 2>&1; then fail "it takes a tag with: $found"; fi
  done
  is_a=tag is_signed=true stands=behind
  if (look "$tag-1") > /dev/null 2>&1; then fail "it takes a tag for another version"; fi
  echo "tag.sh: self-test passed"
}

case "${1:-}" in
  wanted) wanted ;;
  look) look "${2:?which tag}" ;;
  --self-test) self_test ;;
  *) echo "usage: tag.sh wanted | look <tag> | --self-test" >&2; exit 2 ;;
esac
