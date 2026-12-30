#!/usr/bin/env bash

# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# scripts/gh/findings.sh <pull request>: prints what the scans and bots say about a pull request.
# It ends with 1 when there is something to decide on, and with 2 when a place did not answer or a
# scan has not looked at the newest commit yet.
#
# Official docs:
#   https://docs.github.com/en/rest/code-scanning/code-scanning
#   https://docs.sonarsource.com/sonarqube-cloud/advanced-setup/web-api

set -euo pipefail

die() { echo "findings: $*" >&2; exit 2; }

[[ $# -eq 1 && "$1" =~ ^[0-9]+$ ]] || die "usage: findings.sh <pull request>"
number="$1"
repository="$(gh repo view --json nameWithOwner --jq .nameWithOwner)" || die "no repository"
project="${repository/\//_}"
sonar="https://sonarcloud.io/api"

ask_sonar() {
  curl --proto '=https' --fail --silent --show-error --max-time 30 "$sonar/$1" || die "Sonar did not answer"
}

head="$(gh api "repos/$repository/pulls/$number" --jq .head.sha)" || die "no pull request #$number"

# Each scan says with a check that it looked at this commit.
checks="$(gh api --paginate "repos/$repository/commits/$head/check-runs?per_page=100" \
  --jq '.check_runs[] | "\(.name)|\(.status)"')" || die "GitHub did not answer"
for scan in "SonarCloud Code Analysis" "CodeQL"; do
  grep -qxF "$scan|completed" <<< "$checks" || die "$scan has not looked at ${head:0:8} yet"
done
# CodeQL can say that it is done while it still looks at one of the languages.
! grep -E '^Analyze \(.*\|' <<< "$checks" | grep -qv '|completed$' ||
  die "CodeQL has not looked at every language in ${head:0:8} yet"

found="$(
  ask_sonar "issues/search?componentKeys=$project&pullRequest=$number&resolved=false&ps=500" |
    jq -r '.issues[] | "Sonar \(.rule) \(.component | sub("^[^:]*:"; "")):\(.line // "-") \(.message)"'
  ask_sonar "hotspots/search?projectKey=$project&pullRequest=$number&status=TO_REVIEW&ps=500" |
    jq -r '.hotspots[] | "Sonar hotspot \(.component | sub("^[^:]*:"; "")):\(.line // "-") \(.message)"'
  # A conversation is resolved by GitHub when its alert is repaired or closed.
  # shellcheck disable=SC2016
  gh api graphql --paginate -F owner="${repository%/*}" -F name="${repository#*/}" -F number="$number" -f query='
    query($owner: String!, $name: String!, $number: Int!, $endCursor: String) {
      repository(owner: $owner, name: $name) { pullRequest(number: $number) {
        reviewThreads(first: 100, after: $endCursor) {
          pageInfo { hasNextPage endCursor }
          nodes { isResolved isOutdated path line comments(first: 1) {
            nodes { body author { __typename login } } } } } } } }' \
    --jq '.data.repository.pullRequest.reviewThreads.nodes[]
      | select((.isResolved or .isOutdated) | not) | . as $thread | .comments.nodes[0]
      | select(.author.__typename == "Bot")
      | "\(.author.login) \($thread.path):\($thread.line) \(.body | gsub("\\s+"; " ") | .[0:300])"'
)" || die "a place did not answer"

gate="$(ask_sonar "qualitygates/project_status?projectKey=$project&pullRequest=$number" |
  jq -r .projectStatus.status)"

# The summary of Sonar says the same as its answers above.
said="$(gh api --paginate "repos/$repository/issues/$number/comments?per_page=100" \
  --jq '.[] | select(.user.type == "Bot" and .user.login != "sonarqubecloud[bot]") |
    "\(.user.login): \(.body | gsub("\\s+"; " ") | .[0:600])"')" || die "GitHub did not answer"

echo "quality gate of Sonar: $gate"
[[ -z "$said" ]] || printf '%s\n' "$said"
if [[ -n "$found" ]]; then printf '%s\n' "$found"; fi
[[ -z "$found$said" && "$gate" = "OK" ]] || exit 1
echo "findings: nothing to decide on for ${head:0:8}"
