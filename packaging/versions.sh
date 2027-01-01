#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes and signs the files that tell installed apps about a new version, one for each line such as 0.x.
# https://wrensmith.eu/updates/0.x.json is one (ADR 0047).
#   versions.sh make <new folder>            from the published releases, after a look at every package
#   versions.sh fits                         the key in UPDATE_VERSIONS_KEY belongs to the one in the app
#   versions.sh sign <folder>                with the key in UPDATE_VERSIONS_KEY
#   versions.sh sign-packages <folder> <version>   the packages of a release, with the key in UPDATE_PACKAGES_KEY
#   versions.sh packages <version>           print the names of all packages of a release
#   versions.sh from <release> <folder> <new file>   the file for a release that nobody else sees, from its
#                                            packages in a folder
#   versions.sh gather <site> <new> <old> <keep>   put them in the site. The website, or else what an earlier
#                                            run kept, gives what is not new. Ends with 3 when the website lost one
#   versions.sh earlier <artifact> <folder>  fetch what an earlier run on this branch kept
#   versions.sh check <days>                 the website has them, and they count for so many days more
#   versions.sh tool <new folder>            fetch minisign by its hash, and print where it is
#   versions.sh --self-test
# MINISIGN names the program. `make` and `check` ask GitHub with `gh`, about GH_REPO.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
crate="$here/../crates/wrensmith_update/src"
site="${WRENSMITH_SITE:-https://wrensmith.eu}"
minisign="${MINISIGN:-minisign}"

fail() { echo "error: $*" >&2; exit 1; }

# key packages|versions   prints the public key that the app trusts
key() {
  local given="WRENSMITH_KEY_$1" found
  found="${!given:-}" # Only a test gives one.
  [[ -n "$found" ]] || found="$(sed -n "/fn of_$1()/,/}/s/.*only(\"\(RW[^\"]*\)\").*/\1/p" "$crate/setup.rs")"
  [[ "$found" = RW* ]] || fail "setup.rs has no key for $1"
  printf '%s\n' "$found"
}

# How long the app trusts a file.
days() {
  local found
  found="$(sed -n 's/^pub const VALID_DAYS: u64 = \([0-9]*\);$/\1/p' "$crate/versions.rs")"
  [[ -n "$found" ]] || fail "versions.rs does not say how long a file counts"
  printf '%s\n' "$found"
}

# made <releases> <line> <seconds since 1970> <oldest systems> <signatures>   prints the file
made() {
  local expires file told wanted
  expires="$(jq -nr --argjson end "$(($3 + $(days) * 86400))" '$end | todate')"
  file="$(jq --arg line "$2" --arg expires "$expires" --slurpfile oldest "$4" --slurpfile signatures "$5" \
    '$oldest[0] as $oldest | $signatures[0] as $signatures | '"$(cat "$here/versions.jq")" "$1")" || return 1
  # The app takes a version for withdrawn when its heading is missing, and removes it although it is ready.
  told="$(jq -r .notes <<< "$file" | headings | sort -V)"
  wanted="$(jq -r --arg line "$2" '.[] | select((.draft or .prerelease) | not) | .tag_name
    | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$")) | ltrimstr("v") | select(split(".")[0] + ".x" == $line)' "$1" | sort -V)"
  if [[ "$told" != "$wanted" ]]; then
    echo "error: the app would read other versions in the text than there are. Look for a code block without an end" >&2
    diff <(echo "$wanted") <(echo "$told") >&2 || true
    return 1
  fi
  printf '%s\n' "$file"
}

# headings   reads a text, and prints each version that the app finds in it, by the rule of offer.rs
headings() {
  awk '
    { line = $0; sub(/^[ \t]+/, "", line); mark = substr(line, 1, 3) }
    mark == "```" || mark == "~~~" { if (!open) open = mark; else if (open == mark) open = ""; next }
    !open && /^# v?[0-9]/ { version = $2; sub(/,.*/, "", version); sub(/^v/, "", version); print version }'
}

# lines <releases>   prints each line that has a release
lines() {
  jq -r '[.[] | select((.draft or .prerelease) | not) | .tag_name
    | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$")) | ltrimstr("v") | split(".")[0] + ".x"] | unique[]' "$1"
}

releases() { gh api --paginate --slurp "repos/{owner}/{repo}/releases?per_page=100" | jq 'add // []' > "$1"; }

# verified <file> <public key> <comment that has to be in the signature>
verified() {
  local said
  said="$("$minisign" -V -Q -P "$2" -x "$1.minisig" -m "$1")" || fail "$(basename "$1") has a wrong signature"
  [[ "$said" = "$3" ]] || fail "the signature of $(basename "$1") is for '$said'"
}

# packages <version>
packages() {
  printf '%s\n' "Wrensmith-$1-macos-arm64.dmg" "Wrensmith-$1-macos-arm64.tar.gz" "Wrensmith-$1-windows-x86_64.msi" \
    "Wrensmith-$1-linux-x86_64.AppImage" "wrensmith_$1_amd64.deb"
}

# signed_packages <releases> <tag> <folder>   checks every package in a folder, and prints their signatures as JSON
signed_packages() {
  local version="${2#v}" public name names
  public="$(key packages)"
  names="$(packages "$version")"
  while IFS= read -r name; do
    # GitHub counted this hash, and the app compares it with its download.
    [[ "sha256:$(shasum -a 256 "$3/$name" | cut -d' ' -f1)" \
      = "$(jq -r --arg tag "$2" --arg name "$name" '.[] | select(.tag_name == $tag) | .assets[]
        | select(.name == $name) | .digest' "$1")" ]] || fail "$name has another hash than GitHub says"
    verified "$3/$name" "$public" "version:$version file:$name"
    jq -Rs --arg name "$name" '{($name): .}' "$3/$name.minisig"
  done <<< "$names" | jq -s add
}

# make_line <releases> <line> <new file>
make_line() {
  local all="$1" line="$2" work tag version name names
  work="$(mktemp -d)"
  tag="$(jq -r --arg line "$line" '[.[] | select((.draft or .prerelease) | not) | .tag_name
    | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$")) | select(ltrimstr("v") | split(".")[0] + ".x" == $line)]
    | sort_by(ltrimstr("v") | split(".") | map(tonumber)) | last' "$all")"
  version="${tag#v}"
  mkdir "$work/$tag"
  names="$(packages "$version")"
  while IFS= read -r name; do
    gh release download "$tag" --dir "$work/$tag" --pattern "$name" --pattern "$name.minisig" < /dev/null
  done <<< "$names"
  signed_packages "$all" "$tag" "$work/$tag" > "$work/signatures.json"
  # What this version needs stands in its own source.
  gh api -H "Accept: application/vnd.github.raw" "repos/{owner}/{repo}/contents/packaging/oldest.json?ref=$tag" \
    > "$work/oldest.json"
  made "$all" "$line" "$(date +%s)" "$work/oldest.json" "$work/signatures.json" > "$work/made.json"
  mv "$work/made.json" "$3"
  echo "$line.json names $version" >&2
}

# from_release <release as JSON> <folder> <new file>   a test looks at a draft with it, so its tag counts for nothing
from_release() {
  local work version
  version="$(jq -r '.tag_name | sub("^[a-z-]*"; "")' "$1")"
  work="$(mktemp -d)"
  jq --arg tag "v$version" '[. + {tag_name: $tag, draft: false, prerelease: false,
    published_at: (.published_at // .created_at)}]' "$1" > "$work/all.json"
  signed_packages "$work/all.json" "v$version" "$2" > "$work/signatures.json"
  made "$work/all.json" "${version%%.*}.x" "$(date +%s)" "$here/oldest.json" "$work/signatures.json" > "$work/made.json"
  mv "$work/made.json" "$3"
}

make_files() {
  local all line bad=0
  mkdir "$1"
  all="$(mktemp)"
  releases "$all"
  # A release that is wrong holds back its own line alone. In a program of its own, because Bash goes on after
  # an error in a function that stands in a condition.
  while IFS= read -r line; do
    if ! "$0" make-line "$all" "$line" "$1/$line.json"; then
      echo "::error::There is no new $line.json, because its newest release is not right" >&2
      bad=1
    fi
  done < <(lines "$all")
  return "$bad"
}

# secret_file <key>   writes it where only this user can read it, until the script ends. The path is in $secret
secret_file() {
  umask 077
  secret="$(mktemp)"
  # shellcheck disable=SC2064 # The name has to be the one of now.
  trap "rm -f '$secret'" EXIT
  printf '%s\n' "$1" > "$secret"
}

# sign_one <file> <comment> <versions|packages>
sign_one() {
  "$minisign" -S -W -s "$secret" -t "$2" -x "$1.minisig" -m "$1" > /dev/null
  # With the key that the app has. Another one would stop every app from hearing anything.
  verified "$1" "$(key "$3")" "$2"
  # Everybody may read it, whatever the umask is.
  chmod 644 "$1" "$1.minisig"
}

sign_files() {
  local file secret
  secret_file "${UPDATE_VERSIONS_KEY:?the key is not here}"
  for file in "$1"/*.json; do sign_one "$file" "file:$(basename "$file")" versions; done
}

# Signs a text that the app can never read as a list of versions, and throws both away.
key_fits() {
  local work secret wrong=""
  secret_file "${UPDATE_VERSIONS_KEY:?the key is not here}"
  work="$(mktemp -d)"
  cp "$here/tests/trial-of-a-key.txt" "$work/trial"
  # Without an answer, so that a key with a password fails too.
  (sign_one "$work/trial" "a trial, and no list of versions" versions) < /dev/null > /dev/null 2>&1 || wrong=yes
  rm -r "$work"
  [[ -z "$wrong" ]] || fail "UPDATE_VERSIONS_KEY in the environment \"versions\" does not fit the key of_versions in setup.rs," \
    "so no installed app would hear about a new version"
  echo "the key for the list of versions fits the one in the app"
}

# sign_packages <folder> <version>
sign_packages() {
  local name names secret
  secret_file "${UPDATE_PACKAGES_KEY:?the key is not here}"
  names="$(packages "$2")"
  while IFS= read -r name; do sign_one "$1/$name" "version:$2 file:$name" packages; done <<< "$names"
}

# days_left <file>   prints for how many whole days it counts
days_left() { jq -r '((.expires | fromdate) - now) / 86400 | floor' "$1"; }

# fetch <line> <folder>   takes the file of the website, and says 1 when there is none
fetch() {
  local code name work found=0
  work="$(mktemp -d)"
  for name in "$1.json" "$1.json.minisig"; do
    code="$(curl --proto '=https' --silent --show-error --max-time 60 --retry 3 -o "$work/$name" \
      --write-out '%{http_code}' "$site/updates/$name")" || fail "$site does not answer"
    case "$code" in 200) found=$((found + 1)) ;; 404) ;; *) fail "$site answers $code for $name" ;; esac
  done
  case "$found" in 0) return 1 ;; 1) fail "$site has only half of $1.json" ;; esac
  verified "$work/$1.json" "$(key versions)" "file:$1.json"
  mv "$work/$1.json" "$work/$1.json.minisig" "$2/"
}

# gather_files <site> <new files> <what an earlier run kept> <what to keep>   says 3 when a line lost its file
gather_files() {
  local target="$1/updates" all line lost=0 had="$4/lines.txt"
  [[ -d "$1" ]] || fail "there is no site in $1"
  [[ ! -e "$target" ]] || fail "the site has a folder updates of its own"
  mkdir "$target" "$4"
  # Each line that ever had a file. So a loss stays an error in every later run, until there is a file again.
  if [[ -f "$3/lines.txt" ]]; then cp "$3/lines.txt" "$had"; else : > "$had"; fi
  all="$(mktemp)"
  releases "$all"
  # Each line stands alone, so that one with a wrong release never holds back another.
  while IFS= read -r line; do
    # In a shell of its own, because these end when something is wrong.
    if [[ -f "$2/$line.json" ]] && (put "$line" "$2" "$target"); then
      echo "$line.json is new" >&2
    # A new site takes the place of the whole old one, so what is there now has to come along.
    elif (fetch "$line" "$target"); then
      echo "$line.json stays as it is" >&2
    elif grep -qxF "$line" "$had"; then
      echo "::error::$site gives no $line.json. The one of an earlier run takes its place" >&2
      lost=3
      (put "$line" "$3" "$target") || echo "::error::That one is not right either, so there is no $line.json" >&2
    else
      # Its first release was never right, or could not be signed.
      echo "::warning::$line.json is not there. This line never had a file" >&2
    fi
    if [[ -f "$target/$line.json" ]]; then
      cp "$target/$line.json" "$target/$line.json.minisig" "$4/"
      grep -qxF "$line" "$had" || echo "$line" >> "$had"
    fi
  done < <(lines "$all")
  rmdir "$target" 2> /dev/null || true
  return "$lost"
}

# put <line> <from> <to>   takes a signed file
put() {
  verified "$2/$1.json" "$(key versions)" "file:$1.json"
  cp "$2/$1.json" "$2/$1.json.minisig" "$3/"
}

# earlier <artifact> <new folder>   fetches it from the last run of this branch that has one. Without one the
# folder stays empty. A branch of somebody else can have the same name, so the repository counts too.
earlier() {
  local run found
  mkdir "$2"
  found="$(gh api --paginate "repos/{owner}/{repo}/actions/artifacts?name=$1&per_page=100" --jq '.artifacts[]
    | select((.expired | not) and .workflow_run.head_branch == env.GITHUB_REF_NAME
        and .workflow_run.head_repository_id == .workflow_run.repository_id)
    | "\(.created_at) \(.workflow_run.id)"')"
  run="$(sort -r <<< "$found" | head -1)"
  if [[ -n "$run" ]]; then
    gh run download "${run#* }" --name "$1" --dir "$2"
    echo "$1 comes from the run ${run#* }" >&2
  fi
}

# compiler_only <workflow> <words that publish>   whether it is the one of the compiler for DirectX (ADR 0040), which starts only for its
# own tags and publishes nothing but the tag that started it. No app looks for those.
compiler_only() {
  local starts
  [[ "$(basename "$1")" = directx-compiler.yml ]] || return 1
  starts="$(sed -n '/^on:/,/^$/p' "$1")"
  [[ "$starts" = "$(printf 'on:\n  push:\n    tags: ["dxc-*"]\n  workflow_dispatch:')" ]] || return 1
  [[ "$(grep -c '^on:' "$1")" = 1 ]] || return 1
  # It only reads the name of the tag, and nothing gives it another one.
  ! sed 's/[$]{*GITHUB_REF_NAME//g' "$1" | grep -q GITHUB_REF_NAME || return 1
  # Word for word, with the line after each, because an option such as --tag or --latest changes what it does.
  # shellcheck disable=SC2016 # These are the words of the workflow.
  [[ "$(grep -E -A1 "$2" "$1")" = '          gh release create "$GITHUB_REF_NAME" --draft --prerelease --verify-tag \
            --title "DirectX compiler ${GITHUB_REF_NAME#dxc-}" --notes-file notes.md made/dxcompiler.dll made/licences.txt
          gh release edit "$GITHUB_REF_NAME" --draft=false
          sha256sum made/dxcompiler.dll' ]]
}

# publishing <root>   prints each workflow that publishes a release, or starts a script that does, and does not
# call released.yml. GitHub starts no workflow for what a workflow publishes.
publishing() {
  local changes='gh ([^|;&]* )?release (create|edit|delete)|gh-release@|repos\.(create|update|delete)Release|repos/[^ "]*/releases' script file words
  words="$changes"
  while IFS= read -r script; do
    # This script and its test only read them.
    case "$script" in */versions.sh | */versions-test.sh) ;; *) words="$words|$(basename "$script")" ;; esac
  done < <(grep -rlE "$changes" "$1/packaging" "$1/scripts" || true)
  while IFS= read -r file; do
    if compiler_only "$file" "$words"; then continue; fi
    grep -q 'uses: ./.github/workflows/released.yml' "$file" || echo "$file"
  done < <(grep -lE "$words" "$1"/.github/workflows/*.yml || true)
}

check_site() {
  local work line left bad=0
  work="$(mktemp -d)"
  releases "$work/all.json"
  while IFS= read -r line; do
    if ! fetch "$line" "$work"; then
      echo "::error::$site/updates/$line.json is not there, and this line has a release" >&2
      bad=1
      continue
    fi
    left="$(days_left "$work/$line.json")"
    echo "$line.json names $(jq -r .version "$work/$line.json") and counts for $left days more"
    if ((left < $1)); then
      # Without the number, so that the same trouble has the same words each night.
      echo "::error::$line.json was not signed again, and counts for less than $1 days" >&2
      bad=1
    fi
  done < <(lines "$work/all.json")
  return "$bad"
}

tool() {
  local sha=a6e6f0eb5affcd13b730fcd04acc0537c9260ef03eee0b510af2c35255c4273d
  mkdir "$1"
  curl --proto '=https' --fail --silent --show-error --location --retry 3 -o "$1/minisign.tar.gz" \
    https://github.com/jedisct1/minisign/releases/download/2.0.1/minisign-2.0.1-linux.tar.gz
  echo "$sha  $1/minisign.tar.gz" | sha256sum --check --quiet >&2
  tar -xzf "$1/minisign.tar.gz" -C "$1" minisign-linux/x86_64/minisign
  echo "$1/minisign-linux/x86_64/minisign"
}

self_test() {
  local work given="$here/tests/releases.json" wanted="$here/tests/versions.json" change
  work="$(mktemp -d)"
  jq -n '{"Wrensmith-0.10.0-macos-arm64.tar.gz": "one\n", "Wrensmith-0.10.0-windows-x86_64.msi": "two\n",
    "Wrensmith-0.10.0-linux-x86_64.AppImage": "three\n", "wrensmith_0.10.0_amd64.deb": "four\n"}' > "$work/signatures.json"
  # The crate reads the same file in a test, so both sides agree about it.
  made "$given" 0.x 1803859200 "$here/oldest.json" "$work/signatures.json" > "$work/0.x.json"
  diff "$wanted" "$work/0.x.json" >&2 || fail "it makes another file"
  [[ "$(lines "$given")" = 0.x ]] || fail "it finds other lines: $(lines "$given")"
  # Nobody gets a draft or a version to try.
  jq '. + [{tag_name: "v8.0.0", draft: true, prerelease: false}, {tag_name: "v7.0.0", draft: false, prerelease: true}]' \
    "$given" > "$work/more.json"
  [[ "$(lines "$work/more.json")" = 0.x ]] || fail "a draft or a prerelease counts: $(lines "$work/more.json")"
  # A release that lacks something is never told to anybody.
  for change in 'del(.[1].assets[0])' '.[1].assets[1].digest = null' '.[1].assets[2].name = "other"' 'del(.[1].assets[4])' \
    '.[1].assets += [.[1].assets[0]]'; do
    jq "$change" "$given" > "$work/less.json"
    if made "$work/less.json" 0.x 1803859200 "$here/oldest.json" "$work/signatures.json" > /dev/null 2>&1; then
      fail "it takes a release after $change"
    fi
  done
  # A text that hides the heading of another version would let the app take that one for withdrawn.
  # shellcheck disable=SC2016 # These are signs of Markdown.
  for change in '```\ncode' '~~~\n```\ncode\n```' '  ```\ncode' '# 0.9.7\nNew'; do
    jq --arg text "$(printf '%b' "$change")" 'map(.body = $text)' "$given" > "$work/hides.json"
    if made "$work/hides.json" 0.x 1803859200 "$here/oldest.json" "$work/signatures.json" > /dev/null 2>&1; then
      fail "it takes the text: $change"
    fi
  done
  jq '.[1].body = "~~~\n# code\n~~~\n```\n# 1.0.0\n```"' "$given" > "$work/hides.json"
  made "$work/hides.json" 0.x 1803859200 "$here/oldest.json" "$work/signatures.json" > /dev/null \
    || fail "it refuses a whole code block"
  # The packages say the same about the oldest systems.
  grep -A1 LSMinimumSystemVersion "$here/macos/Info.plist" | grep -qF "<string>$(jq -r .macos "$here/oldest.json")</string>" \
    || fail "Info.plist has another oldest macOS"
  grep -qxF "glibc=$(jq -r .linux "$here/oldest.json")" "$here/linux/package.sh" || fail "package.sh has another glibc"
  key packages > /dev/null
  key versions > /dev/null
  change="$(publishing "$here/..")"
  [[ -z "$change" ]] || fail "this publishes a release and does not call released.yml: $change"
  mkdir -p "$work/.github/workflows" "$work/packaging" "$work/scripts"
  echo 'gh release create v1.0.0' > "$work/scripts/let-go.sh"
  for change in 'gh release edit v1 --draft=false' 'gh -R a/b release create v1' 'uses: a/action-gh-release@1' 'gh api -X POST repos/a/b/releases' \
    'await github.rest.repos.createRelease({' 'run: scripts/let-go.sh'; do
    echo "$change" > "$work/.github/workflows/one.yml"
    [[ -n "$(publishing "$work")" ]] || fail "it does not find: $change"
    echo 'uses: ./.github/workflows/released.yml' >> "$work/.github/workflows/one.yml"
    [[ -z "$(publishing "$work")" ]] || fail "it refuses a good workflow with: $change"
  done
  # The compiler for DirectX is no version of the app. Nothing else gets away with its name or its tag.
  local compiler="$work/.github/workflows/directx-compiler.yml" good="$here/../.github/workflows/directx-compiler.yml"
  rm "$work/.github/workflows/one.yml"
  cp "$good" "$compiler"
  [[ -z "$(publishing "$work")" ]] || fail "it refuses the release of the compiler"
  cp "$good" "$work/.github/workflows/one.yml"
  [[ "$(publishing "$work")" = */one.yml ]] || fail "another workflow gets away with a tag of the compiler"
  rm "$work/.github/workflows/one.yml"
  for change in 's/"\x24GITHUB_REF_NAME" --draft/"v9.9.9" --draft/' 's/^  workflow_dispatch:/$&\n  release:/' \
    's/dxc-\*/v*/' 's/^          set -euo pipefail/$&\n          GITHUB_REF_NAME=v9.9.9/' \
    's/^          set -euo pipefail/$&\n          gh api -X POST repos\/a\/b\/releases -f tag_name=v9.9.9/' \
    's/^          set -euo pipefail/$&\n          scripts\/let-go.sh/' \
    's/made\/licences.txt$/$& && gh release create v9.9.9/' 's/--draft=false/$& --tag v9.9.9/' \
    's/--draft=false/$& --prerelease=false --latest/' \
    's/^          set -euo pipefail/$&\n          gh -R a\/b release create v9.9.9/' \
    's/^          set -euo pipefail/$&\n          read -r GITHUB_REF_NAME <<< v9.9.9/'; do
    # Perl, because the sed of macOS knows no \n.
    perl -pe "$change" "$good" > "$compiler"
    if cmp -s "$good" "$compiler"; then fail "this changes nothing: $change"; fi
    [[ -n "$(publishing "$work")" ]] || fail "the workflow of the compiler can publish a version with: $change"
  done
  rm "$compiler"
  echo 'gh release list' > "$work/.github/workflows/one.yml"
  [[ -z "$(publishing "$work")" ]] || fail "reading is no publishing"
  rm -r "$work"
  echo "versions.sh: self-test passed"
}

case "${1:-}" in
  make) make_files "${2:?which folder}" ;;
  make-line) make_line "$2" "$3" "$4" ;;
  fits) key_fits ;;
  sign) sign_files "${2:?which folder}" ;;
  sign-packages) sign_packages "${2:?which folder}" "${3:?which version}" ;;
  packages) packages "${2:?which version}" ;;
  from) from_release "${2:?which release}" "${3:?which folder}" "${4:?which new file}" ;;
  gather) gather_files "${2:?which site}" "${3:?which folder}" "${4:?what an earlier run kept}" "${5:?where to keep}" ;;
  earlier) earlier "${2:?which artifact}" "${3:?which folder}" ;;
  check) check_site "${2:?how many days}" ;;
  tool) tool "${2:?which folder}" ;;
  --self-test) self_test ;;
  *) echo "usage: versions.sh make | fits | sign | sign-packages | packages | from | gather | check | tool | --self-test" >&2; exit 2 ;;
esac
