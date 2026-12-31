#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes and signs the files that tell installed apps about a new version, one for each line such as 0.x.
# https://wrensmith.eu/updates/0.x.json is one (ADR 0047).
#   versions.sh make <new folder>            from the published releases, after a look at every package
#   versions.sh sign <folder>                with the key in UPDATE_VERSIONS_KEY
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
  local expires
  expires="$(jq -nr --argjson end "$(($3 + $(days) * 86400))" '$end | todate')"
  jq --arg line "$2" --arg expires "$expires" --slurpfile oldest "$4" --slurpfile signatures "$5" \
    '$oldest[0] as $oldest | $signatures[0] as $signatures | '"$(cat "$here/versions.jq")" "$1"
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

# make_line <releases> <line> <new file>
make_line() {
  local all="$1" line="$2" work tag version name packages
  packages="$(key packages)"
  work="$(mktemp -d)"
  tag="$(jq -r --arg line "$line" '[.[] | select((.draft or .prerelease) | not) | .tag_name
    | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$")) | select(ltrimstr("v") | split(".")[0] + ".x" == $line)]
    | sort_by(ltrimstr("v") | split(".") | map(tonumber)) | last' "$all")"
  version="${tag#v}"
  mkdir "$work/$tag"
  for name in "Wrensmith-$version-"{macos-arm64.tar.gz,windows-x86_64.msi,linux-x86_64.AppImage} "wrensmith_${version}_amd64.deb"; do
    gh release download "$tag" --dir "$work/$tag" --pattern "$name" --pattern "$name.minisig"
    # GitHub counted this hash, and the app compares it with its download.
    [[ "sha256:$(shasum -a 256 "$work/$tag/$name" | cut -d' ' -f1)" \
      = "$(jq -r --arg tag "$tag" --arg name "$name" '.[] | select(.tag_name == $tag) | .assets[]
        | select(.name == $name) | .digest' "$all")" ]] || fail "$name has another hash than GitHub says"
    verified "$work/$tag/$name" "$packages" "version:$version file:$name"
  done
  (cd "$work/$tag" && for name in *.minisig; do jq -Rs --arg name "${name%.minisig}" '{($name): .}' "$name"; done) \
    | jq -s add > "$work/signatures.json"
  # What this version needs stands in its own source.
  gh api -H "Accept: application/vnd.github.raw" "repos/{owner}/{repo}/contents/packaging/oldest.json?ref=$tag" \
    > "$work/oldest.json"
  made "$all" "$line" "$(date +%s)" "$work/oldest.json" "$work/signatures.json" > "$work/made.json"
  mv "$work/made.json" "$3"
  echo "$line.json names $version" >&2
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

sign_files() {
  local file secret
  : "${UPDATE_VERSIONS_KEY:?the key is not here}"
  umask 077
  secret="$(mktemp)"
  # shellcheck disable=SC2064 # The name has to be the one of now.
  trap "rm -f '$secret'" EXIT
  printf '%s\n' "$UPDATE_VERSIONS_KEY" > "$secret"
  for file in "$1"/*.json; do
    "$minisign" -S -W -s "$secret" -t "file:$(basename "$file")" -x "$file.minisig" -m "$file" > /dev/null
    # With the key that the app has. Another one would stop every app from hearing anything.
    verified "$file" "$(key versions)" "file:$(basename "$file")"
    # Everybody may read it, whatever the umask is.
    chmod 644 "$file" "$file.minisig"
  done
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
  sign) sign_files "${2:?which folder}" ;;
  gather) gather_files "${2:?which site}" "${3:?which folder}" "${4:?what an earlier run kept}" "${5:?where to keep}" ;;
  earlier) earlier "${2:?which artifact}" "${3:?which folder}" ;;
  check) check_site "${2:?how many days}" ;;
  tool) tool "${2:?which folder}" ;;
  --self-test) self_test ;;
  *) echo "usage: versions.sh make | sign | gather | check | tool | --self-test" >&2; exit 2 ;;
esac
