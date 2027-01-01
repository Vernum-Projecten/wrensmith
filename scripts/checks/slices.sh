#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Shares the tests of a job over several computers, and proves that none is left out (ADR 0029).
#   slices.sh --run <number>/<of> <which tests>...   runs one slice. The first one also compares all slices with the whole list
#   slices.sh --jobs <job>... < jobs.json            every slice of these jobs ran and passed. GitHub gives the jobs of a run
#   slices.sh --self-test                            prove the answers
# nextest shares them: https://nexte.st/docs/ci-features/partitioning/#sliced-partitioning
set -euo pipefail

fail() { echo "::error::$*" >&2; exit 1; }

# names   prints each test of a list of nextest that is to run
names() {
  jq -r '."rust-suites" | to_entries[] | .key as $program | .value.testcases | to_entries[]
    | select(.value."filter-match".status == "matches") | "\($program) \(.key)"' | tr -d '\r' | sort
}

# compare <of> <which tests>...
compare() {
  local of="$1" work slice
  shift
  work="$(mktemp -d)"
  cargo nextest list --message-format json "$@" | names > "$work/whole"
  for ((slice = 1; slice <= of; slice++)); do
    cargo nextest list --message-format json "$@" --partition "slice:$slice/$of" | names > "$work/slice"
    [[ -s "$work/slice" ]] || fail "slice $slice of $of has no tests"
    cat "$work/slice" >> "$work/all"
  done
  sort "$work/all" | cmp -s - "$work/whole" || fail "the $of slices together are not the whole list of tests"
  echo "The $of slices have all $(wc -l < "$work/whole" | tr -d ' ') tests, each one once"
}

run() {
  local slice="$1"
  shift
  [[ "$slice" =~ ^[1-9]/[1-9]$ && "${slice%/*}" -le "${slice#*/}" ]] || fail "$slice is no slice"
  # The comparison comes last, and a test that fails does not hide it.
  local failed=0
  cargo nextest run "$@" --no-fail-fast --partition "slice:$slice" || failed=$?
  if [[ "$slice" = 1/* && "$slice" != 1/1 ]]; then compare "${slice#*/}" "$@"; fi
  return "$failed"
}

every_slice() {
  local wrong
  [[ $# -gt 0 ]] || fail "which jobs have slices?"
  # A job that nobody needs is there too, as skipped. The night has more words before each name.
  wrong="$(jq -r 'if .total_count != (.jobs | length) then "there are more jobs than we see" else
    ($ARGS.positional[] as $name | [.jobs[] | select(.name | test("(^| )" + $name + " \\("))]
      | if length == 0 then "there is no job \($name)"
        elif any(.conclusion != "skipped" and (.name | test(", [1-9]/[1-9]\\)$") | not)) then "\($name) has no slices" else empty end),
    ([.jobs[] | select(.conclusion != "skipped") | . as $job
      | .name | capture("^(?<name>.*), (?<slice>[1-9])/(?<of>[1-9])\\)$") | . + {result: $job.conclusion}]
    | group_by(.name)[]
    | .[0].name as $name | (.[0].of | tonumber) as $of
    | select(map(.of) != [range($of) | $of | tostring]
        or (map(.slice | tonumber) | sort) != [range(1; $of + 1)]
        or any(.result != "success"))
    | "\($name)) ran \(map("\(.slice)/\(.of) \(.result)") | join(", "))") end' --args "$@")" || fail "nobody knows which slices ran"
  [[ -z "$wrong" ]] || fail "not every slice passed: $wrong"
  echo "Every slice ran and passed"
}

self_test() {
  local work all
  work="$(mktemp -d)"
  cd "$work"
  # Stands for Cargo with three tests. The real jq reads them.
  cargo() {
    local asked_for="$*" number=0 one status slice=1 of=1 text=""
    [[ "$asked_for" = "nextest "* ]] || return 1
    if [[ "$asked_for" = *--partition* ]]; then slice="${asked_for##*slice:}"; of="${slice#*/}"; slice="${slice%/*}"; fi
    if [[ "$2" = run ]]; then
      echo "$*" >> asked
      [[ "$*" != *broken* ]]
      return
    fi
    for one in a b c; do
      status=mismatch
      if ((number % of == slice - 1)); then status=matches; fi
      if [[ "$*" = *lost* && "$one" = b && "$of" != 1 ]]; then status=mismatch; fi
      if [[ "$*" = *twice* && "$one" = a ]]; then status=matches; fi
      text="$text${text:+,}\"$one\":{\"ignored\":false,\"filter-match\":{\"status\":\"$status\"}}"
      number=$((number + 1))
    done
    echo "{\"rust-suites\":{\"it\":{\"testcases\":{$text}}}}"
  }
  (run 1/2 -p a) | grep -q "all 3 tests" || fail "self-test: it does not compare the slices"
  (run 2/2 -p a) > /dev/null || fail "self-test: the second slice failed"
  (run 1/1 -p a) > /dev/null || fail "self-test: the whole list failed"
  grep -qx "nextest run -p a --no-fail-fast --partition slice:2/2" asked || fail "self-test: it asks $(cat asked)"
  for all in "1/2 -p lost" "1/2 -p twice" "1/4 -p a" "1/2 -p broken" "2/2 -p broken" "3/2 -p a" "0/2 -p a" "half -p a"; do
    # shellcheck disable=SC2086 # Each word is one part.
    if (run $all) > /dev/null 2>&1; then fail "self-test: $all passed"; fi
  done

  # expect <yes|no> <what it is> <conclusion and name>...
  expect() {
    local wanted="$1" what="$2" now=no list="" one count=0
    shift 2
    for one in "$@"; do
      list="$list${list:+,}{\"conclusion\":\"${one%% *}\",\"name\":\"${one#* }\"}"
      count=$((count + 1))
    done
    if (every_slice test <<< "{\"total_count\":$count,\"jobs\":[$list]}") > /dev/null 2>&1; then now=yes; fi
    [[ "$now" = "$wanted" ]] || fail "self-test: $what gave $now"
  }
  expect yes "every slice" "success test (a, 1/2)" "success test (a, 2/2)" "success test (b, 1/1)" "success site"
  expect yes "a job that is not needed" "success site" "skipped test (\${{ matrix.os }}, \${{ matrix.slice }})"
  expect no "a slice that failed" "success test (a, 1/2)" "failure test (a, 2/2)"
  expect no "a slice that was left out" "success test (a, 1/2)" "skipped test (a, 2/2)"
  expect no "a slice that is missing" "success test (a, 1/2)" "success test (b, 1/1)"
  expect no "the same slice twice" "success test (a, 1/2)" "success test (a, 1/2)"
  expect yes "the names at night" "success checks / test (a, 1/2)" "success checks / test (a, 2/2)"
  expect no "a job without slices" "success test (a)"
  expect no "no such job" "success site"
  expect no "slices of two kinds" "success test (a, 1/2)" "success test (a, 2/3)"
  if (every_slice test <<< '{"total_count":2,"jobs":[]}') > /dev/null 2>&1; then fail "self-test: more jobs than we see passed"; fi
  if (every_slice test <<< 'nothing') > /dev/null 2>&1; then fail "self-test: no answer passed"; fi
  echo "slices.sh: self-test passed"
}

case "${1:-}" in
  --run) shift; run "$@" ;;
  --jobs) shift; every_slice "$@" ;;
  --self-test) self_test ;;
  *) echo "usage: slices.sh --run <number>/<of> <which tests>... | --jobs <job>... < jobs.json | --self-test" >&2; exit 2 ;;
esac
