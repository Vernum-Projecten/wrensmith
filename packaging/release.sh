#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes a release, and docs/releasing.md says how. A person or an agent starts only the first one:
#   release.sh tag <version>             look at everything, and make and send the signed tag after two answers
# .github/workflows/release.yml starts the others:
#   release.sh look <tag>                look at everything again, and print the commit
#   release.sh gather <from> <new folder> <version>   take exactly the packages of this version, with their hashes
#   release.sh list <folder>             print the files with their hashes, for the page of an approval
#   release.sh draft <folder> <tag> <commit> <version>   make the draft, and look at each file in it again
#   release.sh fetch <tag> <new folder>  fetch a draft, with the release as release.json
#   release.sh publish <tag>             let everybody see it. After that nothing can change it
#   release.sh stranger <tag> <SHA256SUMS>   look at it as somebody without rights does
#   release.sh forget <tag>              remove the draft of a test
# They ask GitHub with `gh`, about GH_REPO.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
site="${WRENSMITH_GITHUB:-https://github.com}"

fail() { echo "error: $*" >&2; exit 1; }
sha() { shasum -a 256 "$@"; }

# text <commit> <version>   prints the text of the release, which the app shows too
text() {
  git show "$1:docs/releases/$2.md" 2> /dev/null | sed '/^<!--.*-->$/d' | sed '/./,$!d'
}

# good_text   reads a text, and says what is wrong with it
good_text() {
  awk '
    # The same rule as in the app, and in versions.sh.
    { line = $0; sub(/^[ \t]+/, "", line); mark = substr(line, 1, 3) }
    mark == "```" || mark == "~~~" { if (!code) code = mark; else if (code == mark) code = ""; words++; next }
    code { next }
    /^# / { print "it has a heading with one #. The app writes the version there itself"; exit }
    /^## / { if ($0 !~ /^## (New|Better|Repaired)$/) { print "it has the part \"" $0 "\". Use New, Better and Repaired"; exit } parts++; next }
    /[^[:space:]]/ { if (!parts) { print "it has words before its first part"; exit } words++ }
    END { if (!words) print "it says nothing"; else if (code) print "it has a code block without an end" }' | head -1
}

# newer <version> <than>
newer() { [[ "$1" != "$2" && "$(printf '%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]]; }

# right <version> <commit>   looks at all that has to be right before a tag, and again before anything is built
right() {
  local version="$1" commit="$2" found wrong
  [[ "$version" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || fail "a version looks like 0.1.0, and not $version"
  [[ "$version" != 0.0.* ]] || fail "0.0.N is for test releases"
  found="$(git show "$commit:Cargo.toml" | "$here/version.sh" /dev/stdin)"
  [[ "$found" = "$version" ]] || fail "the app says that it is $found, and not $version"
  wrong="$(text "$commit" "$version" | good_text)"
  [[ -z "$wrong" ]] || fail "docs/releases/$version.md: $wrong"
  # "behind" means that main has this commit and more.
  found="$(gh api "repos/{owner}/{repo}/compare/main...$commit" --jq .status)"
  [[ "$found" = identical || "$found" = behind ]] || fail "main does not have $commit"
  found="$(gh api "repos/{owner}/{repo}/commits/$commit/check-runs?check_name=conclusion&filter=latest" \
    --jq '[.check_runs[] | select(.app.slug == "github-actions") | .conclusion // .status] | unique | join(" ")')"
  [[ "$found" = success ]] || fail "the checks of $commit say: ${found:-nothing}"
  # Of the same line, because an older line can get a repair after a newer one came.
  while IFS= read -r found; do
    [[ -z "$found" ]] || newer "$version" "$found" || fail "$found is published already"
  done < <(gh api --paginate "repos/{owner}/{repo}/releases?per_page=100" --jq '.[] | select(.draft | not) | .tag_name' \
    | sed -n "s/^v\(${version%%.*}\.[0-9]*\.[0-9]*\)\$/\1/p")
}

# commit_of <tag>   prints the commit of a signed tag, as GitHub has it now
commit_of() {
  local tag="$1" kind sha
  read -r kind sha < <(gh api "repos/{owner}/{repo}/git/ref/tags/$tag" --jq '.object | "\(.type) \(.sha)"')
  [[ "$kind" = tag ]] || fail "$tag has no signature"
  read -r kind sha < <(gh api "repos/{owner}/{repo}/git/tags/$sha" --jq '"\(.verification.verified) \(.object.sha)"')
  [[ "$kind" = true ]] || fail "GitHub does not know who signed $tag"
  [[ "$sha" =~ ^[0-9a-f]{40}$ ]] || fail "$tag names no commit"
  printf '%s\n' "$sha"
}

# still <tag> <commit>
still() { [[ "$(commit_of "$1")" = "$2" ]] || fail "$1 does not name $2 any more"; }

# look <tag>   prints the commit of a tag that is right
look() {
  local tag="$1" sha
  [[ "$tag" = v* ]] || fail "the tag of a release looks like v0.1.0"
  sha="$(commit_of "$tag")"
  git cat-file -e "$sha" 2> /dev/null || git fetch --quiet --depth 1 origin "$sha"
  right "${tag#v}" "$sha"
  printf '%s\n' "$sha"
}

# answered <question> <wanted answer>
answered() {
  local answer=""
  printf '\n%s\n> ' "$1" >&2
  IFS= read -r answer || true
  [[ "$answer" = "$2" ]] || fail "nothing was done"
}

tag() {
  local version="$1" commit
  [[ -z "${GITHUB_ACTIONS:-}" ]] || fail "a workflow never makes a tag"
  git fetch --quiet origin main
  commit="$(git rev-parse FETCH_HEAD)"
  [[ -z "$(git ls-remote origin "refs/tags/v$version")" ]] || fail "v$version is there already, and a tag never moves"
  if git rev-parse --quiet --verify "refs/tags/v$version" > /dev/null; then
    fail "v$version stands on this computer and not at GitHub. Look at it, and remove it with git tag -d v$version"
  fi
  right "$version" "$commit"
  {
    printf 'Wrensmith %s\n\n' "$version"
    git log -1 --format='The commit: %H%n  %s%n  %an, %ad' --date=iso "$commit"
    printf '\nIt is the newest one of main. Its checks are green, the app says %s, and no newer version is published.\n' "$version"
    printf '\nThe text, in docs/releases/%s.md:\n\n' "$version"
    text "$commit" "$version" | sed 's/^/  /'
    printf '\nA tag stays for good. Nobody can move or remove v%s, and its number is used up.\n' "$version"
  } >&2
  answered "Write $version to make the tag on this computer." "$version"
  git tag --sign --message "Wrensmith $version" "v$version" "$commit"
  git tag --verify "v$version" > /dev/null 2>&1 || { git tag --delete "v$version" >&2; fail "the tag has no good signature"; }
  if ! (answered "The tag is made and signed. Write send to send it to GitHub, where the release begins." send); then
    git tag --delete "v$version" >&2
    exit 1
  fi
  git push origin "refs/tags/v$version"
  echo "Now look at the workflow Release. It waits twice for an approval." >&2
}

# gather <folder with everything> <new folder> <version>
gather() {
  local name names found
  mkdir "$2"
  names="$("$here/versions.sh" packages "$3")"
  # A package without a signature of Apple has another name, so it is missing here.
  while IFS= read -r name; do
    found="$(find "$1" -type f -name "$name")"
    [[ -n "$found" && "$found" != *$'\n'* ]] || fail "$name is not there once. This is there: $(cd "$1" && find . -type f)"
    cp "$found" "$2/$name"
  done <<< "$names"
  found="$(find "$1" -type f | wc -l | tr -d ' ')"
  [[ "$found" = "$(wc -l <<< "$names" | tr -d ' ')" ]] || fail "there is more than the packages: $(cd "$1" && find . -type f)"
  (cd "$2" && while IFS= read -r name; do sha "$name"; done <<< "$names" > SHA256SUMS)
}

list() {
  local hash name
  printf '| File | Bytes | SHA-256 |\n| --- | --- | --- |\n'
  while read -r hash name; do
    # shellcheck disable=SC2016 # These are signs of Markdown.
    printf '| `%s` | %s | `%s` |\n' "$name" "$(wc -c < "$1/$name" | tr -d ' ')" "$hash"
  done < "$1/SHA256SUMS"
}

# state <tag>   prints the number and "draft" or "published" for each release with this tag
state() {
  gh api --paginate "repos/{owner}/{repo}/releases?per_page=100" \
    --jq ".[] | select(.tag_name == \"$1\") | \"\(.id) \(if .draft then \"draft\" else \"published\" end)\""
}

# forget <tag>   removes its drafts, and never something that people can see
forget() {
  local id kind all
  all="$(state "$1")"
  while read -r id kind; do
    case "$kind" in
      draft) gh api --method DELETE "repos/{owner}/{repo}/releases/$id" ;;
      published) fail "$1 is published, and nothing can change it" ;;
    esac
  done <<< "$all"
}

# draft <folder> <tag> <commit> <version>
draft() {
  local folder="$1" tag="$2" commit="$3" version="$4" notes title="Wrensmith $4"
  (cd "$folder" && sha --check --quiet SHA256SUMS) || fail "a file is not the one of the list"
  # One of a run that stopped halfway.
  forget "$tag"
  notes="$(mktemp)"
  if [[ "$tag" = v* ]]; then
    still "$tag" "$commit"
    git cat-file -e "$commit" 2> /dev/null || git fetch --quiet --depth 1 origin "$commit"
    text "$commit" "$version" > "$notes"
    [[ -s "$notes" ]] || fail "docs/releases/$version.md is empty"
    set -- --verify-tag
  else
    title="Test $version. Never publish this"
    printf '## New\n- This is a test of the release workflow, and not a version of Wrensmith\n' > "$notes"
    set -- --target "$commit" --prerelease
  fi
  gh release create "$tag" --draft --title "$title" --notes-file "$notes" "$@" "$folder"/*
  same "$folder" "$tag"
}

# same <folder> <tag>   compares the files of a draft with the ones that were signed
same() {
  local again
  again="$(mktemp -d)"
  fetch "$2" "$again/files"
  rm "$again/files/release.json"
  diff -r "$1" "$again/files" || fail "GitHub has other files than we sent"
}

# fetch <tag> <new folder>
fetch() {
  local id kind
  read -r id kind < <(state "$1") || fail "there is no release $1"
  [[ "$kind" = draft ]] || fail "$1 is no draft"
  mkdir "$2"
  gh release download "$1" --dir "$2"
  gh api "repos/{owner}/{repo}/releases/$id" > "$2/release.json"
}

# publish <folder> <tag> <commit>
publish() {
  local folder="$1" tag="$2" commit="$3" found kind
  [[ "$tag" = v* ]] || fail "$tag is a test, and nobody publishes that"
  read -r _ kind < <(state "$tag") || fail "there is no release $tag"
  # After a stop it can be published already.
  if [[ "$kind" = draft ]]; then
    still "$tag" "$commit"
    same "$folder" "$tag"
    gh release edit "$tag" --draft=false --verify-tag --latest
  fi
  found="$(gh api "repos/{owner}/{repo}/releases/tags/$tag" --jq '"\(.draft) \(.immutable)"')"
  [[ "$found" = "false true" ]] || fail "$tag is published, and GitHub says that it can still change"
}

# stranger <tag> <SHA256SUMS>   fetches without a token, and then checks with the commands of docs/releasing.md
stranger() {
  local tag="$1" work name hash one
  work="$(mktemp -d)"
  cp "$2" "$work/SHA256SUMS"
  while read -r hash name; do
    for one in "$name" "$name.minisig"; do
      curl --proto '=https' --fail --silent --show-error --location --retry 5 --retry-all-errors \
        -o "$work/$one" "$site/${GH_REPO:?}/releases/download/$tag/$one"
    done
  done < "$2"
  cd "$work"
  sha --check SHA256SUMS
  gh release verify "$tag"
  while read -r hash name; do
    gh release verify-asset "$tag" "$name"
    gh attestation verify "$name" --repo "$GH_REPO" --source-ref "${GITHUB_REF:?}" \
      --signer-workflow "$GH_REPO/.github/workflows/$(maker "$name")"
  done < SHA256SUMS
}

# maker <file>   prints the workflow that built it
maker() {
  case "$1" in
    *-macos-*) echo macos-download.yml ;;
    *-windows-*) echo windows-download.yml ;;
    *-linux-* | *.deb) echo linux-download.yml ;;
    *) fail "nobody knows who built $1" ;;
  esac
}

case "${1:-}" in
  tag) tag "${2:?which version}" ;;
  look) look "${2:?which tag}" ;;
  gather) gather "${2:?from where}" "${3:?which new folder}" "${4:?which version}" ;;
  list) list "${2:?which folder}" ;;
  draft) draft "${2:?which folder}" "${3:?which tag}" "${4:?which commit}" "${5:?which version}" ;;
  fetch) fetch "${2:?which tag}" "${3:?which new folder}" ;;
  publish) publish "${2:?which folder}" "${3:?which tag}" "${4:?which commit}" ;;
  stranger) stranger "${2:?which tag}" "${3:?which list}" ;;
  forget) forget "${2:?which tag}" ;;
  *) echo "usage: release.sh tag <version>, and docs/releasing.md says more" >&2; exit 2 ;;
esac
