#!/usr/bin/env bash

# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# scripts/gh/uncovered.sh: names each requirement that no issue names, so none is forgotten.
#
# It compares docs/requirements.md with all issues, open and closed. An issue names a requirement as
# "SCN-4", or as a row such as "SCN-4 to SCN-9". The levels Later and Could may stay without one.
#
# Usage:
#   scripts/gh/uncovered.sh              ask GitHub and compare
#   scripts/gh/uncovered.sh --self-test  prove what counts as named
# Exit 1 when a Must or a Should has no issue; 0 otherwise.
set -euo pipefail
cd "$(dirname "$0")/../.."

# named: reads text and prints each requirement in it, with the rows written out.
named() {
  grep -oE '[A-Z]+-[0-9]+( to ([A-Z]+-)?[0-9]+)?' | awk '
    {
      split($1, from, "-")
      last = from[2]
      if ($2 == "to") { last = $3; sub(/^[A-Z]+-/, "", last) }
      for (n = from[2] + 0; n <= last + 0; n++) print from[1] "-" n
    }' | sort -u
}

# wanted: reads the requirements and prints the number and the text of each Must and Should.
wanted() {
  awk -F ' *[|] *' '$2 ~ /^[A-Z]+-[0-9]+$/ && ($3 == "Must" || $3 == "Should") { print $2 "\t" $3 "\t" $4 }'
}

# compare FILE: reads the text of the issues, and prints what FILE wants and no issue names.
compare() {
  awk -F '\t' '
    NR == FNR { named[$1] = 1; next }
    { all++ }
    !($1 in named) { missing++; print "No issue names " $1 " (" $2 "): " $3 }
    END {
      if (all == 0) { print "uncovered: no requirement was read"; exit 1 }
      printf "uncovered: %d of %d requirements have no issue\n", missing, all
      exit (missing > 0)
    }' <(named) <(wanted <"$1")
}

self_test() {
  local folder failed=0 n=0
  folder="$(mktemp -d)"
  trap 'rm -r "$folder"' RETURN
  printf '%s\n' '| Id | Level | Text |' '| SCN-1 | Must | One. |' '| SCN-2 | Should | Two. |' \
    '| SCN-12 | Must | Twelve. |' '| SCN-13 | Later | Not now. |' >"$folder/wanted.md"
  : >"$folder/empty.md"
  # expect STATUS FILE ISSUES
  expect() {
    local status=0
    n=$((n + 1))
    printf '%s\n' "$3" | compare "$folder/$2" >"$folder/out" || status=$?
    if [[ "$status" -ne "$1" ]]; then
      echo "uncovered: self-test failed: '$3' exited $status, wanted $1." >&2
      failed=1
    fi
  }
  expect 0 wanted.md 'Requirements: SCN-1, SCN-2, SCN-12.'
  expect 0 wanted.md 'SCN-1 to SCN-12'
  expect 0 wanted.md 'SCN-1 to 2, and SCN-12'
  expect 1 wanted.md 'SCN-12, SCN-2'
  expect 1 wanted.md 'nothing'
  expect 1 empty.md 'SCN-1'
  if [[ "$failed" -ne 0 ]]; then
    return 1
  fi
  echo "uncovered: self-test OK ($n cases)."
}

case "${1:-}" in
  --self-test) self_test ;;
  '')
    issues="$(gh issue list --state all --limit 5000 --json title,body --jq '.[] | .title, .body')"
    compare docs/requirements.md <<<"$issues"
    ;;
  *)
    echo "usage: $0 [--self-test]" >&2
    exit 2
    ;;
esac
