#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes a release with release.sh and source.sh, with a repository, a key and a false GitHub of its own.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
T="$(mktemp -d)"
export T
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin" "$T/home" "$T/work" "$T/drafts" "$T/www"
export TMPDIR="$T/work" HOME="$T/home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="$T/home/git" GH_REPO=a/b GITHUB_REF=refs/tags/v0.2.0
unset GITHUB_ACTIONS

# A false GitHub. The files in $T say what it knows.
cat > "$T/bin/gh" <<'GH'
#!/usr/bin/env bash
set -euo pipefail
echo "$*" >> "$T/asked"
picked() { # the answer, through the --jq of the question
  local filter="."
  while [ $# -gt 0 ]; do if [ "$1" = --jq ]; then filter="$2"; fi; shift; done
  jq -r "$filter"
}
case "$*" in
  *"/compare/main..."*) printf '{"status": "%s"}' "$(cat "$T/compare")" | picked "$@" ;;
  *check_name=conclusion*) picked "$@" < "$T/checks" ;;
  *"git/ref/tags/"*) printf '{"object": {"type": "%s", "sha": "of-the-tag"}}' "$(cat "$T/kind")" | picked "$@" ;;
  *git/tags/of-the-tag*) printf '{"verification": {"verified": %s}, "object": {"sha": "%s"}}' \
    "$(cat "$T/verified")" "$(cat "$T/commit")" | picked "$@" ;;
  *"--method DELETE"*) rm -r "$T/drafts/files"; echo '[]' > "$T/releases" ;;
  *"releases?per_page"*) picked "$@" < "$T/releases" ;;
  *"releases/tags/"*) jq '.[0]' "$T/releases" | picked "$@" ;;
  *"releases/7") jq '.[0]' "$T/releases" ;;
  "release create"*)
    mkdir "$T/drafts/files"
    tag="$3" last=""
    while [ $# -gt 0 ]; do
      case "$last $1" in --notes-file*) cp "$1" "$T/notes" ;; *" $T/"*) cp "$1" "$T/drafts/files/" ;; esac
      last="$1"
      shift
    done
    jq -n --arg tag "$tag" '[{id: 7, tag_name: $tag, draft: true, immutable: false}]' > "$T/releases" ;;
  "release download"*) cp "$T/drafts/files/"* "$5/"; if [ -f "$T/spoil" ]; then echo x >> "$5/SHA256SUMS"; fi ;;
  "release edit"*) jq --slurpfile fixed "$T/immutable" '.[0].draft = false | .[0].immutable = $fixed[0]' \
    "$T/releases" > "$T/more" && mv "$T/more" "$T/releases" ;;
  "release verify"* | "attestation verify"*) ;;
  *) echo "unknown: $*" >&2; exit 1 ;;
esac
GH
cat > "$T/bin/curl" <<'CURL'
#!/usr/bin/env bash
while [ $# -gt 0 ]; do case "$1" in -o) out="$2" ;; https://*) name="${1##*/}" ;; esac; shift; done
cp "$T/www/$name" "$out"
CURL
chmod +x "$T/bin/gh" "$T/bin/curl"
export PATH="$T/bin:$PATH"

run() { "$here/release.sh" "$@" > "$T/out" 2> "$T/errors"; }
ok() { # <what> <command>...
  local what="$1"
  shift
  "$@" || { echo "wrong: $what" >&2; cat "$T/out" "$T/errors" >&2; exit 1; }
}
no() { ! "$@"; }
says() { grep -qF -- "$1" "$T/errors"; }
good() { # what GitHub says when all is right
  echo identical > "$T/compare"
  echo '{"check_runs": [{"app": {"slug": "github-actions"}, "status": "completed", "conclusion": "success"}]}' > "$T/checks"
  echo tag > "$T/kind"
  echo true > "$T/verified"
  echo true > "$T/immutable"
  echo '[]' > "$T/releases"
}
good

ssh-keygen -q -t ed25519 -N '' -f "$T/home/key"
echo "a@b $(cat "$T/home/key.pub")" > "$T/home/signers"
git config --global user.name A
git config --global user.email a@b
git config --global gpg.format ssh
git config --global user.signingkey "$T/home/key.pub"
git config --global gpg.ssh.allowedSignersFile "$T/home/signers"
git config --global init.defaultBranch main
git init -q --bare "$T/origin"
git clone -q "$T/origin" "$T/clone" 2> /dev/null
cd "$T/clone"
mkdir -p docs/releases packaging scripts .github
cp "$here/version.sh" "$here/source.sh" packaging/
touch scripts/one .github/one
printf '[workspace.package]\nversion = "0.2.0"\n' > Cargo.toml
printf 'version = 4\n\n[[package]]\nname = "wrensmith"\nversion = "0.2.0"\n' > Cargo.lock
printf '<!-- SPDX -->\n\n## New\n- One\n' > docs/releases/0.2.0.md
echo old > packaging/oldest.json
echo old > packaging/tool
echo old > app
save() { git add -A && git commit --quiet --message "$1" && git push -q origin HEAD:main; }
save first
first="$(git rev-parse HEAD)"

# answers <first> <second>   starts the script of a person with these answers
answers() { printf '%s\n%s\n' "$1" "$2" | run tag "${3:-0.2.0}"; }
ok "without the number nothing is made" no answers no send
ok "really" [ -z "$(git tag)" ]
ok "without the word nothing is sent" no answers 0.2.0 no
ok "and no tag stays here" [ -z "$(git tag)$(git ls-remote --tags origin)" ]
ok "it shows the text" says "- One"
ok "and the commit" says "$first"
ok "another version than the app" no answers 0.3.0 send 0.3.0
ok "is named" says "the app says that it is 0.2.0, and not 0.3.0"
in_a_workflow() { GITHUB_ACTIONS=true run tag 0.2.0; }
ok "a workflow makes no tag" no in_a_workflow
ok "and says so" says "a workflow never makes a tag"
wrong() { # <what> <file> <text> <what it says>
  printf '%s\n' "$3" > "$T/$2"
  ok "$1" no answers 0.2.0 send
  ok "$1 has a name" says "$4"
  good
}
wrong "a commit that main lacks" compare diverged "main does not have"
wrong "checks that failed" checks '{"check_runs": [{"app": {"slug": "github-actions"}, "conclusion": "failure"}]}' "say: failure"
wrong "checks that run" checks '{"check_runs": [{"app": {"slug": "github-actions"}, "status": "queued"}]}' "say: queued"
wrong "no checks" checks '{"check_runs": []}' "say: nothing"
wrong "checks of somebody else" checks '{"check_runs": [{"app": {"slug": "x"}, "conclusion": "success"}]}' "say: nothing"
for one in v0.2.0 v0.10.0; do
  wrong "$one is out" releases "[{\"tag_name\": \"$one\", \"draft\": false}]" "is published already"
done
for one in $'# 0.2.0\n## New\n- One' $'Words\n## New\n- One' $'## Changed\n- One' '## New' $'## New\n- One\n```\ncode' ''; do
  printf '%s\n' "$one" > docs/releases/0.2.0.md
  save text
  ok "a text like: $one" no answers 0.2.0 send
  ok "names the file" says "docs/releases/0.2.0.md: "
done
# shellcheck disable=SC2016 # These are signs of Markdown.
printf '<!-- SPDX -->\n\n## New\n- One\n```\n# code\n```\n' > docs/releases/0.2.0.md
save good
commit="$(git rev-parse HEAD)"
# An older line, another kind of tag and a draft hold nothing back.
echo '[{"tag_name": "v1.0.0", "draft": false}, {"tag_name": "dxc-9.9.9-1", "draft": false},
  {"tag_name": "v0.9.0", "draft": true}, {"tag_name": "v0.1.9", "draft": false}]' > "$T/releases"
ok "the tag is made and sent" answers 0.2.0 send
ok "for the right commit" [ "$(git ls-remote origin 'refs/tags/v0.2.0^{}' | cut -f1)" = "$commit" ]
good
ok "once" no answers 0.2.0 send
ok "because a tag never moves" says "is there already"

# What the workflow asks.
echo "$commit" > "$T/commit"
ok "the tag is right" run look v0.2.0
ok "and names its commit" [ "$(cat "$T/out")" = "$commit" ]
echo commit > "$T/kind"
ok "a tag without a signature" no run look v0.2.0
echo tag > "$T/kind"
echo false > "$T/verified"
ok "one that nobody knows" no run look v0.2.0
good
ok "a tag of another kind" no run look dxc-1.0.0-1

# The scripts of a newer commit pack the app of the tag.
echo new | tee app packaging/tool packaging/oldest.json > /dev/null
save newer
source_of() { # <new folder> <commit> <version>
  git clone -q "$T/origin" "$T/$1" 2> /dev/null
  (cd "$T/$1" && GITHUB_ACTIONS=true packaging/source.sh "$2" "$3") > "$T/out" 2> "$T/errors"
}
git -C "$T/origin" config uploadpack.allowAnySHA1InWant true
ok "an older tag" source_of older "$commit" 0.2.0
ok "gives the app" [ "$(cat "$T/older/app" "$T/older/packaging/oldest.json" "$T/older/packaging/tool" | tr '\n' ' ')" = "old old new " ]
ok "a test has its own number" source_of test "$(git rev-parse HEAD)" 0.0.7
ok "in the source" grep -q 'version = "0.0.7"' "$T/test/Cargo.toml"
ok "another version than the source" no source_of other "$commit" 0.3.0
by_a_person() { packaging/source.sh "$commit" 0.2.0 > "$T/out" 2> "$T/errors"; }
ok "never on the computer of a person" no by_a_person
ok "which stays as it was" [ "$(git rev-parse HEAD)" != "$commit" ]

# The files.
mkdir -p "$T/in/macos" "$T/in/others"
while IFS= read -r name; do echo "$name" > "$T/in/others/$name"; done <<< "$("$here/versions.sh" packages 0.2.0)"
mv "$T/in/others/"*macos* "$T/in/macos/"
ok "all packages come together" run gather "$T/in" "$T/files" 0.2.0
ok "with their hashes" [ "$(wc -l < "$T/files/SHA256SUMS" | tr -d ' ')" = 5 ]
ok "for the page of the approval" run list "$T/files"
ok "each one" [ "$(grep -c '0.2.0' "$T/out")" = 5 ]
touch "$T/in/more"
ok "one more than that" no run gather "$T/in" "$T/more files" 0.2.0
rm "$T/in/more"
mv "$T/in/macos/Wrensmith-0.2.0-macos-arm64.dmg" "$T/in/macos/Wrensmith-0.2.0-macos-arm64-not-signed.dmg"
ok "a package that Apple did not sign" no run gather "$T/in" "$T/less files" 0.2.0
ok "is named" says "Wrensmith-0.2.0-macos-arm64.dmg is not there"
while read -r _ name; do echo signature > "$T/files/$name.minisig"; done < "$T/files/SHA256SUMS"

# The draft and the release.
ok "a draft" run draft "$T/files" v0.2.0 "$commit" 0.2.0
ok "has our text" [ "$(head -1 "$T/notes")" = "## New" ]
ok "and is made again after a stop" run draft "$T/files" v0.2.0 "$commit" 0.2.0
touch "$T/spoil"
ok "a file that changed on the way is heard" no run draft "$T/files" v0.2.0 "$commit" 0.2.0
rm "$T/spoil"
ok "a draft can be fetched" run fetch v0.2.0 "$T/fetched"
ok "with the release" [ "$(jq .id "$T/fetched/release.json")" = 7 ]
echo "$first" > "$T/commit"
ok "a tag that moved gets no release" no run publish "$T/files" v0.2.0 "$commit"
ok "and says so" says "does not name $commit any more"
ok "and no draft" no run draft "$T/files" v0.2.0 "$commit" 0.2.0
echo "$commit" > "$T/commit"
ok "a draft after that" run draft "$T/files" v0.2.0 "$commit" 0.2.0
echo x >> "$T/drafts/files/wrensmith_0.2.0_amd64.deb"
ok "a draft with another file is not published" no run publish "$T/files" v0.2.0 "$commit"
ok "and says so" says "other files than we sent"
ok "it stays a draft" [ "$(jq '.[0].draft' "$T/releases")" = true ]
cp "$T/files/wrensmith_0.2.0_amd64.deb" "$T/drafts/files/"
ok "it is published" run publish "$T/files" v0.2.0 "$commit"
ok "and once more after a stop" run publish "$T/files" v0.2.0 "$commit"
ok "no second draft takes its place" no run draft "$T/files" v0.2.0 "$commit" 0.2.0
ok "nobody removes it" no run forget v0.2.0
echo false > "$T/immutable"
jq '.[0].draft = true' "$T/releases" > "$T/more" && mv "$T/more" "$T/releases"
ok "a release that can change is heard" no run publish "$T/files" v0.2.0 "$commit"
good
cp "$T/files/"* "$T/www/"
ok "a stranger gets the same files" run stranger v0.2.0 "$T/files/SHA256SUMS"
ok "and asks who built each" [ "$(grep -c -- '--signer-workflow a/b/.github/workflows/.*-download.yml' "$T/asked")" = 5 ]
ok "and from which tag" [ "$(grep -c -- '--source-ref refs/tags/v0.2.0 ' "$T/asked")" = 5 ]
echo x >> "$T/www/wrensmith_0.2.0_amd64.deb"
ok "another file is heard" no run stranger v0.2.0 "$T/files/SHA256SUMS"
rm "$T/asked"
rm -r "$T/drafts/files"
ok "a test has a draft too" run draft "$T/files" test-0.0.7 "$commit" 0.0.7
ok "with a name that says so" grep -q 'Test 0.0.7. Never publish this' "$T/asked"
ok "nobody publishes it" no run publish "$T/files" test-0.0.7 "$commit"
ok "it goes away" run forget test-0.0.7
ok "and nothing is left" [ ! -e "$T/drafts/files" ]

# A job takes the files of another one by number, because a name can get other files.
for one in release macos-download windows-download linux-download; do
  one="$here/../.github/workflows/$one.yml"
  all="$(grep -c 'actions/download-artifact@' "$one")"
  ok "$one takes a file by its name" [ "$(grep -cE 'artifact-ids: \$\{\{ needs\.' "$one")" = "$all" ]
done
echo "release.sh: a tag becomes a release, and a test leaves none"
