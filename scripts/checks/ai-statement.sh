#!/usr/bin/env bash

# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# scripts/checks/ai-statement.sh: is the AI statement of an issue or a pull
# request present and filled in?
#
# Policy: no specification governs it: our own design.
#
# Usage:
#   scripts/checks/ai-statement.sh < body.md
#   scripts/checks/ai-statement.sh --self-test
#   Exits 0 when the statement is complete, 1 when it is not, 2 on a usage
#   error.

set -euo pipefail

check() {
  local body section field value
  body="$(tr -d '\r' | sed -e 's/<!--.*-->//g')"
  section="$(awk '
    /^##+ / { on = ($0 ~ /^###? AI statement[[:space:]]*$/); next }
    on' <<<"$body")"
  if [[ -z "${section//[[:space:]]/}" ]]; then
    echo "ai-statement: the '## AI statement' section is missing or empty (AI_POLICY.md)." >&2
    return 1
  fi
  if grep -qiE '^(- )?No AI was used\.?[[:space:]]*$' <<<"$section"; then
    return 0
  fi
  for field in "Tool and model" "Used for" "Human review"; do
    value="$(sed -nE "s/^- ${field}:[[:space:]]*(.*)$/\1/p" <<<"$section")"
    if [[ -z "${value//[[:space:].]/}" ]]; then
      echo "ai-statement: '- ${field}:' is missing or empty (AI_POLICY.md)." >&2
      return 1
    fi
  done
}

# expect NAME CODE BODY: the check lands on CODE for BODY.
expect() {
  local rc=0
  printf '%s\n' "$3" | check 2>/dev/null || rc=$?
  if [[ "$rc" -ne "$2" ]]; then
    echo "ai-statement: self-test failed: $1 exited $rc, wanted $2." >&2
    exit 1
  fi
}

self_test() {
  local head=$'## AI statement\n\n' model='- Tool and model: A, B (b-1)'
  local used='- Used for: code' review='- Human review: none yet' nl=$'\n'
  local full="$head$model$nl$used$nl$review"
  expect "a full statement" 0 "$full"
  expect "a statement between sections" 0 "## What$nl${nl}x$nl$nl$full$nl$nl## Checklist$nl${nl}y"
  expect "an issue form heading" 0 "#$full"
  expect "Windows line ends" 0 "${full//$nl/$'\r\n'}"
  expect "no AI" 0 "${head}No AI was used."
  expect "no statement" 1 "Some text"
  expect "an empty body" 1 ""
  expect "an empty section" 1 "$head## Checklist$nl${nl}text"
  expect "an empty model" 1 "$head- Tool and model:$nl$used$nl$review"
  expect "a missing review line" 1 "$head$model$nl$used"
  expect "a commented field" 1 "$head$model$nl$used$nl- Human review: <!-- who -->"
  echo "ai-statement: self-test OK."
}

case "$#:${1:-}" in
  0:) check ;;
  1:--self-test) self_test ;;
  *)
    sed -n '/^# Usage:/,/^$/p' "$0" | sed 's/^# \{0,1\}//' >&2
    exit 2
    ;;
esac
