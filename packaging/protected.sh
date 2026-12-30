#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Stops a release when nobody has to approve it. GitHub makes an environment that a job names and
# that does not exist, without any protection. So this runs in a job before that one.
#   protected.sh <environment>   ask GitHub about it, with GITHUB_REPOSITORY and a token for gh
#   protected.sh --self-test     prove the answers
# https://docs.github.com/en/rest/deployments/environments#get-an-environment
set -euo pipefail

# Reads the answer of GitHub, and says whether at least one person has to approve.
approved_by_somebody() {
  jq -e '[.protection_rules[]? | select(.type == "required_reviewers") | .reviewers[]?] | length > 0' > /dev/null
}

self_test() {
  local reviewer='{"type":"User","reviewer":{"login":"somebody"}}'
  approved_by_somebody <<< "{\"protection_rules\":[{\"type\":\"required_reviewers\",\"reviewers\":[$reviewer]}]}" \
    || { echo "a protected environment was refused" >&2; exit 1; }
  local bad
  for bad in '{}' '' 'no json' '{"message":"Not Found","status":"404"}' '{"protection_rules":[]}' \
    '{"protection_rules":[{"type":"branch_policy"}]}' \
    '{"protection_rules":[{"type":"required_reviewers","reviewers":[]}]}'; do
    if approved_by_somebody <<< "$bad" 2> /dev/null; then echo "taken: $bad" >&2; exit 1; fi
  done
  echo "protected.sh: self-test passed"
}

case "${1:-}" in
  --self-test) self_test ;;
  '' | -*) echo "usage: protected.sh <environment> | --self-test" >&2; exit 2 ;;
  *)
    answer="$(gh api "repos/${GITHUB_REPOSITORY:?}/environments/$1" 2> /dev/null)" || true
    if ! approved_by_somebody <<< "$answer" 2> /dev/null; then
      echo "::error::The environment '$1' does not exist, or nobody has to approve it. The owner makes it first"
      exit 1
    fi
    echo "Somebody has to approve '$1'"
    ;;
esac
