#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Says whether a commit on main has the files that its pull request was checked with, so that nothing is tested twice (ADR 0029).
#   same.sh <commit>       prints the run that checked them. Without one it says why, and fails
#   same.sh --self-test    prove the answers
# It asks GitHub with `gh`, about GH_REPO. Any answer that is missing or unclear is a no.
#
# A pull request is checked as GitHub joins it with main: https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request
# When its last commit already has all of main in it, that is the same as this commit. main only moves forward, so it had
# all of main at the time of its run too.
set -euo pipefail

# Bash does not stop at an error in here, so each step says `|| return 1` itself.
no() { echo "$*" >&2; return 1; }

# run <commit> <event>   prints the number of the last run of these checks for it, when that passed
run() {
  local id state result
  read -r id state result < <(gh api "repos/{owner}/{repo}/actions/workflows/ci.yml/runs?head_sha=$1&event=$2&per_page=100" \
    --jq '.workflow_runs | max_by(.run_number) | "\(.id) \(.status) \(.conclusion)"') || return 1
  [[ "$id" =~ ^[0-9]+$ && "$state" = completed && "$result" = success ]] || no "the checks of $1 did not pass" || return 1
  echo "$id"
}

same() {
  local commit="$1" tree parents parent number head place id left
  read -r tree parents parent < <(gh api "repos/{owner}/{repo}/commits/$commit" \
    --jq '"\(.commit.tree.sha) \(.parents | length) \(.parents[0].sha)"') || return 1
  [[ "$tree" =~ ^[0-9a-f]{40}$ && "$parents" = 1 && "$parent" =~ ^[0-9a-f]{40}$ ]] || no "$commit is no merge of one pull request" || return 1
  read -r number head < <(gh api "repos/{owner}/{repo}/commits/$commit/pulls" \
    --jq "[.[] | select(.merged_at != null and .merge_commit_sha == \"$commit\" and .base.ref == \"main\")]
      | if length == 1 then \"\(.[0].number) \(.[0].head.sha)\" else \"none none\" end") || return 1
  [[ "$number" =~ ^[0-9]+$ && "$head" =~ ^[0-9a-f]{40}$ ]] || no "$commit comes from no pull request" || return 1
  place="$(gh api "repos/{owner}/{repo}/commits/$head" --jq .commit.tree.sha)" || return 1
  [[ "$place" = "$tree" ]] || no "#$number had other files" || return 1
  place="$(gh api "repos/{owner}/{repo}/compare/$parent...$head" --jq .status)" || return 1
  [[ "$place" = ahead ]] || no "main went on after #$number was joined with it" || return 1
  id="$(run "$head" pull_request)" || return 1
  # A pull request leaves out what it cannot break. Then the commit before this one has to be good. The builds are no check.
  left="$(gh api "repos/{owner}/{repo}/actions/runs/$id/jobs?per_page=100" \
    --jq 'if .total_count > 0 and .total_count == (.jobs | length)
      then [.jobs[] | select(.conclusion != "success" and (.name | startswith("builds") | not))] | length else "unknown" end')" || return 1
  [[ "$left" =~ ^[0-9]+$ ]] || no "nobody knows what #$number left out" || return 1
  [[ "$left" = 0 ]] || run "$parent" push > /dev/null || return 1
  echo "$id"
}

self_test() {
  # Not the names in `same`, which would hide these.
  local a_commit=1111111111111111111111111111111111111111 a_parent=2222222222222222222222222222222222222222
  local a_head=3333333333333333333333333333333333333333 a_tree=4444444444444444444444444444444444444444 other=5555555555555555555555555555555555555555
  local good now has_parents pulls has stands checked jobs before
  # Stands for GitHub, with the answers that it gives. The real jq reads them.
  gh() {
    local answer
    case "$2" in
      *"/commits/$a_commit") answer="{\"commit\":{\"tree\":{\"sha\":\"$a_tree\"}},\"parents\":[$has_parents]}" ;;
      *"/commits/$a_commit/pulls") answer="[$pulls]" ;;
      *"/commits/$a_head") answer="{\"commit\":{\"tree\":{\"sha\":\"$has\"}}}" ;;
      *"/compare/$a_parent...$a_head") answer="{\"status\":\"$stands\"}" ;;
      *"head_sha=$a_head&event=pull_request"*) answer="{\"workflow_runs\":[$checked]}" ;;
      *"head_sha=$a_parent&event=push"*) answer="{\"workflow_runs\":[$before]}" ;;
      */actions/runs/7/jobs*) answer="$jobs" ;;
      *) return 1 ;;
    esac
    [[ "$answer" != *broken* ]] || return 1
    jq -r "$4" <<< "$answer"
  }
  local passed='{"id":7,"run_number":3,"status":"completed","conclusion":"success"}'
  local pull="{\"number\":9,\"merged_at\":\"2026-12-31T00:00:00Z\",\"merge_commit_sha\":\"$a_commit\",\"base\":{\"ref\":\"main\"},\"head\":{\"sha\":\"$a_head\"}}"
  local all='{"total_count":2,"jobs":[{"name":"test","conclusion":"success"},{"name":"builds","conclusion":"skipped"}]}'
  local some='{"total_count":2,"jobs":[{"name":"test","conclusion":"skipped"},{"name":"site","conclusion":"success"}]}'
  start() {
    has_parents="{\"sha\":\"$a_parent\"}" pulls="$pull" has="$a_tree" stands=ahead checked="$passed" jobs="$all" before=""
  }
  expect() {
    now=no
    if good="$(same "$a_commit" 2> /dev/null)"; then now=yes; fi
    [[ "$now" = "$1" ]] || { echo "self-test: $2 gave $now" >&2; exit 1; }
    [[ "$now" = no || "$good" = 7 ]] || { echo "self-test: $2 gave the run $good" >&2; exit 1; }
  }
  start; expect yes "the same files"
  start; has_parents=""; expect no "a first commit"
  start; has_parents="{\"sha\":\"$a_parent\"},{\"sha\":\"$other\"}"; expect no "a commit with two parents"
  start; pulls=""; expect no "a commit without a pull request"
  start; pulls="$pull,$pull"; expect no "two pull requests"
  start; pulls="${pull/2026-12-31T00:00:00Z/}"; pulls="${pulls/\"merged_at\":\"\"/\"merged_at\":null}"; expect no "a pull request that is open"
  start; pulls="${pull/\"merge_commit_sha\":\"$a_commit\"/\"merge_commit_sha\":\"$other\"}"; expect no "the pull request of another commit"
  start; pulls="${pull/\"ref\":\"main\"/\"ref\":\"other\"}"; expect no "a pull request into another branch"
  start; has="$other"; expect no "other files"
  for stands in diverged behind identical ""; do
    now="$stands"; start; stands="$now"; expect no "a branch that is: $now"
  done
  start; checked=""; expect no "a pull request without a run"
  start; checked="${passed/success/failure}"; expect no "checks that failed"
  start; checked="${passed/completed/in_progress}"; expect no "checks that still run"
  start; checked="$passed,{\"id\":8,\"run_number\":4,\"status\":\"completed\",\"conclusion\":\"cancelled\"}"; expect no "a newer run that was stopped"
  start; jobs="$some"; expect no "less was checked, and main before it was not"
  start; jobs="$some" before="${passed/success/failure}"; expect no "less was checked, and main before it failed"
  start; jobs="$some" before="${passed/completed/in_progress}"; expect no "less was checked, and main before it still runs"
  start; jobs="$some" before="$passed"; expect yes "less was checked, and main before it passed"
  start; jobs="${all/\"total_count\":2/\"total_count\":101}"; expect no "more jobs than we see"
  for now in has_parents pulls has stands checked jobs; do
    start; printf -v "$now" broken; expect no "no answer about $now"
  done
  echo "same.sh: self-test passed"
}

case "${1:-}" in
  --self-test) self_test ;;
  "" | -*) echo "usage: same.sh <commit> | --self-test" >&2; exit 2 ;;
  *) same "$1" ;;
esac
