#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Tells about a workflow that failed: opens an issue, or adds to the one that is open. For jobs of GitHub.
#   tell.sh <title> <what has to work again>
set -euo pipefail
title="$1" wanted="$2"
: "${GH_REPO:?}" "${GITHUB_SHA:?}" "${GITHUB_SERVER_URL:?}" "${GITHUB_RUN_ID:?}" "${GITHUB_WORKFLOW:?}"

text="It failed on \`${GITHUB_SHA:0:8}\`: $GITHUB_SERVER_URL/$GH_REPO/actions/runs/$GITHUB_RUN_ID"
open="$(gh issue list --state open --limit 500 --json number,title \
  | jq -r --arg title "$title" 'map(select(.title == $title))[0].number // empty')"
if [[ -n "$open" ]]; then
  gh issue comment "$open" --body "$text"
  exit
fi
body="$(mktemp)"
trap 'rm "$body"' EXIT
cat > "$body" <<EOF
$text

Set the type, priority and effort of this issue when you pick it up.

## Acceptance criteria
- [ ] The cause is known and repaired
- [ ] $wanted

## AI statement

No AI wrote this. The workflow "$GITHUB_WORKFLOW" opened it.
EOF
gh issue create --title "$title" --body-file "$body" --label ci
