#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Tells about a workflow that failed: opens an issue, or adds to the one that is open. For jobs of GitHub.
#   tell.sh <title> <what has to work again>
#   tell.sh --self-test
# NEEDS is `toJSON(needs)`. It says which jobs failed, and an output `why` says more. The same failure is told
# once, so that a new one stands out.
set -euo pipefail

# reason <needs>   prints what failed, in the same words each time for the same failure
reason() {
  jq -r '"What failed: " + ([to_entries[] | select(.value.result == "failure") | .key] | join(", ")),
    (.[].outputs.why // empty | gsub("\n+"; "\n"))' <<< "$1"
}

if [[ "${1:-}" = "--self-test" ]]; then
  work="$(mktemp -d)"
  export work
  mkdir "$work/bin"
  cat > "$work/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$1 $2" in
  "issue list") if [[ -f "$work/issue" ]]; then echo '[{"number":7,"title":"T"}]'; else echo '[]'; fi ;;
  "issue view") jq -Rs '{body: ., comments: []}' "$work/issue" ;;
  "issue comment") printf '%s' "$5" > "$work/issue"; echo comment >> "$work/told" ;;
  "issue create") cp "$6" "$work/issue"; echo new >> "$work/told" ;;
  *) exit 1 ;;
esac
GH
  chmod +x "$work/bin/gh"
  tell() {
    NEEDS="$1" PATH="$work/bin:$PATH" GH_REPO=a/b GITHUB_SHA=1234567890 GITHUB_SERVER_URL=https://x \
      GITHUB_RUN_ID="$RANDOM" GITHUB_WORKFLOW=W "$0" T "It works" > /dev/null
  }
  one='{"a":{"result":"failure","outputs":{}},"b":{"result":"success","outputs":{"why":"0.x is old"}}}'
  tell "$one"
  tell "$one"
  tell "${one/0.x/1.x}"
  tell "${one/0.x/1.x}"
  tell "${one/0.x is old/0.x is old\\n1.x is old}"
  tell "$one"
  tell '{"a":{"result":"failure","outputs":{}},"b":{"result":"failure","outputs":{}}}'
  [[ "$(paste -sd' ' "$work/told")" = "new comment comment comment comment" ]] || { echo "it told: $(cat "$work/told")" >&2; exit 1; }
  echo "tell.sh: self-test passed"
  exit
fi

title="$1" wanted="$2"
: "${GH_REPO:?}" "${GITHUB_SHA:?}" "${GITHUB_SERVER_URL:?}" "${GITHUB_RUN_ID:?}" "${GITHUB_WORKFLOW:?}" "${NEEDS:?}"
reason="$(reason "$NEEDS")"
text="It failed on \`${GITHUB_SHA:0:8}\`: $GITHUB_SERVER_URL/$GH_REPO/actions/runs/$GITHUB_RUN_ID

$reason"
open="$(gh issue list --state open --limit 500 --json number,title \
  | jq -r --arg title "$title" 'map(select(.title == $title))[0].number // empty')"
if [[ -n "$open" ]]; then
  # What a person writes in between does not count.
  last="$(gh issue view "$open" --json body,comments \
    | jq -r '[.body, .comments[].body] | map(select(contains("What failed: ")) | gsub("\r"; "")) | last // ""')"
  # The reason has no empty line in it, and ends at one.
  empty=$'\n\n'
  last="${last#*What failed: }"
  if [[ "What failed: ${last%%"$empty"*}" = "$reason" ]]; then
    echo "issue $open says this already"
  else
    gh issue comment "$open" --body "$text"
  fi
  exit
fi
body="$(mktemp)"
trap 'rm "$body"' EXIT
cat > "$body" <<EOF
$text

Set the type, priority and effort of this issue when you pick it up. The same failure is told here once.

## Acceptance criteria
- [ ] The cause is known and repaired
- [ ] $wanted

## AI statement

No AI wrote this. The workflow "$GITHUB_WORKFLOW" opened it.
EOF
gh issue create --title "$title" --body-file "$body" --label ci
