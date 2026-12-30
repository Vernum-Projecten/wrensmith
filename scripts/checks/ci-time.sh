#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Keeps the checks fast (ADR 0029): warns above 10 minutes and fails above 20.
#   ci-time.sh < jobs.json    the jobs of a run, as the GitHub API gives them
#   ci-time.sh --self-test    prove the limits
# The time runs from the first job that started to the last one that ended.
set -euo pipefail

judge() {
  local seconds slowest
  read -r seconds slowest < <(jq -r '
    [.jobs[] | select(.started_at and .completed_at and .conclusion != "skipped")
      | {name, from: (.started_at | fromdate), to: (.completed_at | fromdate)}]
    | if length == 0 then "0 none" else
        "\((map(.to) | max) - (map(.from) | min)) \(max_by(.to - .from) | "\(.name), \(.to - .from) s")"
      end')
  echo "The checks took ${seconds} s. The slowest was ${slowest}."
  if [[ "$seconds" -gt 1200 ]]; then
    echo "::error::The checks took more than 20 minutes. ADR 0029 says what to do."
    return 1
  elif [[ "$seconds" -gt 600 ]]; then
    echo "::warning::The checks took more than 10 minutes. ADR 0029 says what to do."
  fi
}

if [[ "${1:-}" = "--self-test" ]]; then
  try() {
    printf '{"jobs":[{"name":"a","conclusion":"success","started_at":"2026-01-01T00:00:00Z","completed_at":"2026-01-01T00:01:00Z"},{"name":"b","conclusion":"success","started_at":"2026-01-01T00:00:30Z","completed_at":"2026-01-01T%s:00Z"},{"name":"now","conclusion":null,"started_at":"2026-01-01T09:00:00Z","completed_at":null}]}' "$1" | judge
  }
  good="$(try 00:09)" || { echo "self-test: 9 minutes failed" >&2; exit 1; }
  case "$good" in *::*) echo "self-test: 9 minutes warned" >&2; exit 1 ;; esac
  slow="$(try 00:15)" || { echo "self-test: 15 minutes failed" >&2; exit 1; }
  case "$slow" in *::warning::*) ;; *) echo "self-test: 15 minutes did not warn" >&2; exit 1 ;; esac
  if try 00:25 > /dev/null; then echo "self-test: 25 minutes passed" >&2; exit 1; fi
  echo "ci-time: self-test passed"
  exit 0
fi

judge
