#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# The priority and the effort of an issue. `gh` sets every other field itself, and has nothing for these two:
# https://docs.github.com/en/graphql/reference/mutations#setissuefieldvalue
#   fields.sh new <bug|feature|task> <urgent|high|medium|low> <high|medium|low> <arguments of gh issue create>
#   fields.sh priority <n> <urgent|high|medium|low>
#   fields.sh effort   <n> <high|medium|low>
#   fields.sh show     <n>
# shellcheck disable=SC2016 # The words with a $ in a query belong to GraphQL.
set -euo pipefail

die() { echo "fields: $*" >&2; exit 1; }
usage() { sed -n 's/^#   \(fields\.sh .*\)/\1/p' "$0" >&2; exit 2; }
# bug -> Bug
titled() { printf '%s%s' "$(printf '%s' "${1:0:1}" | tr '[:lower:]' '[:upper:]')" "${1:1}"; }

# "<field> <option>", the two ids for a name such as Priority and high.
option() {
  local ids
  ids="$(gh api graphql -F owner='{owner}' -f query='query($owner:String!){ organization(login:$owner){
      issueFields(first:20){ nodes{ ... on IssueFieldSingleSelect{ id name options{ id name } } } } } }' |
    jq -r --arg field "$1" --arg want "$(titled "$2")" '.data.organization.issueFields.nodes[]
      | select(.name == $field) | .id as $id | .options[] | select(.name == $want) | "\($id) \(.id)"')"
  [[ -n "$ids" ]] || die "there is no $1 '$2'"
  echo "$ids"
}

# put <n> <Priority|Effort> <ids>
put() {
  local issue field choice
  issue="$(gh issue view "$1" --json id --jq .id)"
  read -r field choice <<< "$3"
  gh api graphql --silent -f issue="$issue" -f field="$field" -f choice="$choice" \
    -f query='mutation($issue:ID!,$field:ID!,$choice:ID!){ setIssueFieldValue(input:{issueId:$issue,
      issueFields:[{fieldId:$field, singleSelectOptionId:$choice}]}){ issue{ id } } }'
  echo "ok: $2 of #$1"
}

case "${1:-}:$#" in
  priority:3 | effort:3)
    name="$(titled "$1")"
    ids="$(option "$name" "$3")"
    put "$2" "$name" "$ids"
    ;;
  show:2)
    gh api graphql -F owner='{owner}' -F name='{repo}' -F n="$2" -f query='query($owner:String!,$name:String!,$n:Int!){
        repository(owner:$owner, name:$name){ issue(number:$n){ title issueType{ name } issueFieldValues(first:10){
          nodes{ ... on IssueFieldSingleSelectValue{ value field{ ... on IssueFieldSingleSelect{ name } } } } } } } }' \
      --jq '.data.repository.issue | .title, "Type: \(.issueType.name)",
        (.issueFieldValues.nodes[] | select(.field) | "\(.field.name): \(.value)")'
    ;;
  new:*)
    [[ $# -ge 5 ]] || usage
    # Both names are looked up first, so a wrong word makes no issue.
    priority="$(option Priority "$3")"
    effort="$(option Effort "$4")"
    url="$(gh issue create --type "$(titled "$2")" "${@:5}")"
    put "${url##*/}" Priority "$priority"
    put "${url##*/}" Effort "$effort"
    echo "$url"
    ;;
  *) usage ;;
esac
