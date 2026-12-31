#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Stops a release unless somebody has to approve it, and only the places that belong to it can use
# the environment. GitHub makes an environment that a job names and that does not exist, without any
# protection. So this runs in a job before that one.
#   protected.sh <environment> [<place>...]   ask GitHub about it, with GITHUB_REPOSITORY and a token for gh.
#                                A place is such as "tag dxc-*". Without one these are "branch main" and "tag v*"
#   protected.sh --self-test     prove the answers
# https://docs.github.com/en/rest/deployments/environments#get-an-environment
# https://docs.github.com/en/rest/deployments/branch-policies
set -euo pipefail

# Reads the environment, and says whether a person has to approve and its own list of places counts.
approved_by_somebody() {
  jq -e '([.protection_rules[]? | select(.type == "required_reviewers") | .reviewers[]?] | length > 0)
    and .deployment_branch_policy.custom_branch_policies == true' > /dev/null
}

# only_these <place>...   reads the list of places, and says whether it has some of these and nothing else
only_these() {
  jq -e '[.branch_policies[]? | "\(.type) \(.name)"] as $places
    | ($places | length > 0) and .total_count == ($places | length)
    and ($places - $ARGS.positional == [])' --args "$@" > /dev/null
}

releases=("branch main" "tag v*")

self_test() {
  local list='"deployment_branch_policy":{"custom_branch_policies":true,"protected_branches":false}'
  local reviewers='"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User"}]}]'
  local main='{"type":"branch","name":"main"}' tags='{"type":"tag","name":"v*"}' bad
  local compiler='{"total_count":1,"branch_policies":[{"type":"tag","name":"dxc-*"}]}'
  approved_by_somebody <<< "{$reviewers,$list}" || { echo "a protected environment was refused" >&2; exit 1; }
  for bad in '{}' '' 'no json' '{"message":"Not Found","status":"404"}' "{\"protection_rules\":[],$list}" \
    "{\"protection_rules\":[{\"type\":\"branch_policy\"}],$list}" \
    "{\"protection_rules\":[{\"type\":\"required_reviewers\",\"reviewers\":[]}],$list}" \
    "{$reviewers}" "{$reviewers,\"deployment_branch_policy\":null}" \
    "{$reviewers,\"deployment_branch_policy\":{\"custom_branch_policies\":false,\"protected_branches\":true}}"; do
    if approved_by_somebody <<< "$bad" 2> /dev/null; then echo "taken: $bad" >&2; exit 1; fi
  done
  only_these "${releases[@]}" <<< "{\"total_count\":2,\"branch_policies\":[$main,$tags]}" \
    || { echo "main and the tags were refused" >&2; exit 1; }
  for bad in '{}' '' '{"total_count":0,"branch_policies":[]}' \
    "{\"total_count\":40,\"branch_policies\":[$main]}" \
    "{\"total_count\":2,\"branch_policies\":[$main,{\"type\":\"branch\",\"name\":\"*\"}]}" \
    '{"total_count":1,"branch_policies":[{"type":"branch","name":"v*"}]}' \
    '{"total_count":1,"branch_policies":[{"type":"tag","name":"*"}]}'; do
    if only_these "${releases[@]}" <<< "$bad" 2> /dev/null; then echo "taken: $bad" >&2; exit 1; fi
  done
  only_these "tag dxc-*" <<< "$compiler" || { echo "the tags of the compiler were refused" >&2; exit 1; }
  if only_these "${releases[@]}" <<< "$compiler"; then echo "taken: a place that belongs to another release" >&2; exit 1; fi
  echo "protected.sh: self-test passed"
}

stop() {
  echo "::error::$1. The owner sets that first"
  exit 1
}

case "${1:-}" in
  --self-test) self_test ;;
  '' | -*) echo "usage: protected.sh <environment> [<place>...] | --self-test" >&2; exit 2 ;;
  *)
    name="$1"
    shift
    [[ $# -gt 0 ]] || set -- "${releases[@]}"
    place="repos/${GITHUB_REPOSITORY:?}/environments/$name"
    answer="$(gh api "$place" 2> /dev/null)" || true
    approved_by_somebody <<< "$answer" 2> /dev/null \
      || stop "The environment '$name' does not exist, or nobody has to approve it, or every branch can use it"
    answer="$(gh api "$place/deployment-branch-policies" 2> /dev/null)" || true
    only_these "$@" <<< "$answer" 2> /dev/null \
      || stop "The environment '$name' is open for more than: $*"
    echo "Somebody has to approve '$name', and only these can use it: $*"
    ;;
esac
