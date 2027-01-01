#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Fails when tests that all passed left something in their temporary folder, and shows it. `.config/nextest.toml` says which
# folder that is. Tests that run at this moment have folders there too, so this is for a computer that runs nothing else.
#   left-behind.sh
#   left-behind.sh --self-test
set -euo pipefail

check() {
  local folder="$1" left
  [[ -d "$folder" ]] || { echo "error: $folder is not there, so no test used it" >&2; return 1; }
  left="$(find "$folder" -mindepth 1 -maxdepth 1)"
  [[ -n "$left" ]] || { echo "the tests left nothing behind"; return; }
  echo "error: the tests left $(wc -l <<< "$left" | tr -d ' ') files and folders behind. They begin with:" >&2
  # A folder can be closed for everybody.
  { find "$folder" -mindepth 1 -maxdepth 3 2> /dev/null || true; } | awk 'NR <= 60' >&2
  return 1
}

self_test() {
  local work failed=0
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
  trap "rm -rf '$work'" EXIT
  mkdir -p "$work/empty" "$work/used/.tmpAbCdEf/records"
  check "$work/empty" > /dev/null 2>&1 || { echo "error: an empty folder fails" >&2; failed=1; }
  if check "$work/used" > /dev/null 2>&1; then echo "error: a folder that stayed passes" >&2; failed=1; fi
  if check "$work/none" > /dev/null 2>&1; then echo "error: a folder that no test used passes" >&2; failed=1; fi
  [[ "$failed" -eq 0 ]] || exit 1
  echo "left-behind: self-test OK"
}

case "${1:-}" in
  --self-test) self_test ;;
  '')
    if [[ "${RUNNER_OS:-}" == Windows ]]; then check "$TEMP/wrensmith"; else check "/tmp/wrensmith-$(id -u)"; fi
    ;;
  *) echo "error: unknown argument $1" >&2; exit 2 ;;
esac
