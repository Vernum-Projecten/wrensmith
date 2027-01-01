#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Goes with versions.sh from a release to the website and back, with a false GitHub and a false website. The
# keys are made here and thrown away. MINISIGN names the real minisign.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
: "${MINISIGN:?names the program}"
T="$(mktemp -d)"
export T
trap 'rm -r "$T"' EXIT
mkdir -p "$T/bin" "$T/releases" "$T/www/updates" "$T/site" "$T/work"
export TMPDIR="$T/work"

for name in packages versions stranger; do
  "$MINISIGN" -G -E -W -p "$T/$name.pub" -s "$T/$name.key" > /dev/null
done
WRENSMITH_KEY_packages="$(tail -1 "$T/packages.pub")"
WRENSMITH_KEY_versions="$(tail -1 "$T/versions.pub")"
export WRENSMITH_KEY_packages WRENSMITH_KEY_versions WRENSMITH_SITE=https://website.test GH_REPO=a/b

cat > "$T/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$*" in
  *repos/*/releases*) jq -s . "$T/releases.json" ;;
  *contents/packaging/oldest.json*) printf '{"macos": "15.0", "windows": "22000", "linux": "2.39"}\n' ;;
  "release download"*) cp "$T/releases/$7" "$T/releases/$9" "$5/" ;;
  *) echo "unknown: $*" >&2; exit 1 ;;
esac
GH
cat > "$T/bin/curl" <<'CURL'
#!/usr/bin/env bash
while [ $# -gt 0 ]; do
  case "$1" in -o) out="$2" ;; https://website.test/*) path="${1#https://website.test/}" ;; esac
  shift
done
[ ! -e "$T/offline" ] || exit 7
if [ -f "$T/www/$path" ]; then cp "$T/www/$path" "$out"; printf 200; else echo none > "$out"; printf 404; fi
CURL
chmod +x "$T/bin/gh" "$T/bin/curl"
export PATH="$T/bin:$PATH"

# release <version> <key that signs> [<more releases as JSON>]
release() {
  local name hash assets="[]"
  for name in $("$here/versions.sh" packages "$1"); do
    echo "$name" > "$T/releases/$name"
    "$MINISIGN" -S -W -s "$T/$2.key" -t "version:$1 file:$name" -x "$T/releases/$name.minisig" \
      -m "$T/releases/$name" > /dev/null
    hash="$(shasum -a 256 "$T/releases/$name" | cut -d' ' -f1)"
    assets="$(jq --arg name "$name" --arg hash "$hash" \
      '. + [{name: $name, size: 9, digest: "sha256:\($hash)", browser_download_url: "https://x/\($name)"}]' <<< "$assets")"
  done
  jq -n --arg tag "v$1" --argjson assets "$assets" --argjson more "${3:-[]}" '$more + [{tag_name: $tag, draft: false, prerelease: false, body: "Text",
    published_at: "2026-01-01T00:00:00Z", html_url: "https://x", assets: $assets}]' > "$T/releases.json"
}
versions() { "$here/versions.sh" "$@" > "$T/out" 2>&1; }
ok() { # <what> <command>...
  local what="$1"
  shift
  "$@" || { echo "wrong: $what" >&2; cat "$T/out" >&2; exit 1; }
}
no() { ! "$@"; }
says() { grep -qF "$1" "$T/out"; }

echo '[]' > "$T/releases.json"
ok "no release is no mistake" versions check 14
ok "no release makes no file" versions make "$T/none"
mkdir "$T/earlier"
ok "a site without a release" versions gather "$T/site" "$T/none" "$T/earlier" "$T/keep1"
ok "has no folder for it" [ ! -e "$T/site/updates" ]

release 0.1.0 packages
ok "a file for a release" versions make "$T/new"
ok "a missing file is heard" no versions check 14
# Also when that first release came long ago.
ok "without a file so far, a text can go out" versions gather "$T/site" "$T/none" "$T/earlier" "$T/keep2"
ok "with a word about it" says "0.x.json is not there. This line never had a file"
UPDATE_VERSIONS_KEY="$(cat "$T/versions.key")"
export UPDATE_VERSIONS_KEY
ok "the key fits" versions fits
ok "it says so" says "the key for the list of versions fits"
ok "no key is shown" no grep -qF "$(tail -1 "$T/versions.key")" "$T/out"
ok "nothing of it stays" [ -z "$(grep -rl "trial of a key\|no list of versions" "$T/work")" ]
ok "it is signed" versions sign "$T/new"
ok "no key is shown" no grep -qF "$(tail -1 "$T/versions.key")" "$T/out"
cp "$T/new/0.x.json" "$T/copy"
sed -i.old 's/0.1.0/0.9.0/' "$T/new/0.x.json"
ok "a file that changed after it was signed stays out" versions gather "$T/site" "$T/new" "$T/earlier" "$T/keep3"
ok "really" [ ! -e "$T/site/updates" ]
cp "$T/copy" "$T/new/0.x.json"
ok "it goes in the site" versions gather "$T/site" "$T/new" "$T/earlier" "$T/keep4"
cp "$T/keep4/"* "$T/earlier/"
ok "the line is remembered" [ "$(cat "$T/earlier/lines.txt")" = 0.x ]
mv "$T/site/updates/"* "$T/www/updates/"
rmdir "$T/site/updates"
ok "the website has it" versions check 14
ok "with its version" says "names 0.1.0 and counts for 29 days"
ok "a file that ends soon is heard" no versions check 31

# The site is made again, and nothing could be signed.
ok "the old file comes along" versions gather "$T/site" "$T/none" "$T/none" "$T/keep5"
ok "byte for byte" cmp "$T/site/updates/0.x.json" "$T/www/updates/0.x.json"
rm -r "$T/site/updates"

# lost   the website does not give the file any more, and the one of an earlier run comes back
lost() {
  local code=0
  versions gather "$T/site" "$T/none" "$T/earlier" "$T/kept $1" || code=$?
  ok "$1: it is told" [ "$code" = 3 ]
  ok "$1: the earlier file is there" cmp "$T/site/updates/0.x.json.minisig" "$T/earlier/0.x.json.minisig"
  rm -r "$T/site/updates"
}
touch "$T/offline"
lost "without an answer"
rm "$T/offline"
mv "$T/www/updates/0.x.json.minisig" "$T/half"
lost "with half a file"
mv "$T/www/updates/0.x.json" "$T/whole"
lost "with nothing"
# The kept one is not right either. Each later run stays red, until there is a file again.
mv "$T/earlier" "$T/right"
mkdir "$T/earlier"
echo 0.x > "$T/earlier/lines.txt"
for run in 1 2; do
  code=0
  versions gather "$T/site" "$T/none" "$T/earlier" "$T/after $run" || code=$?
  ok "without any file it is told each time" [ "$code" = 3 ]
  ok "and nothing is in the site" [ ! -e "$T/site/updates" ]
  mv "$T/earlier" "$T/before $run"
  cp -R "$T/after $run" "$T/earlier"
done
mv "$T/earlier" "$T/last"
mv "$T/right" "$T/earlier"
mv "$T/half" "$T/www/updates/0.x.json.minisig"
mv "$T/whole" "$T/www/updates/0.x.json"

# An old release without packages in another line, which everybody who can write can make.
release 0.2.0 packages '[{"tag_name": "v9.9.9", "draft": false, "prerelease": false, "body": "",
  "published_at": "2026-01-01T00:00:00Z", "html_url": "https://x", "assets": []}]'
ok "a wrong release is heard" no versions make "$T/two"
ok "and the other line has its file" [ "$(cd "$T/two" && echo *)" = 0.x.json ]
ok "which can be signed" versions sign "$T/two"
ok "and goes out" versions gather "$T/site" "$T/two" "$T/earlier" "$T/keep7"
ok "alone" [ "$(cd "$T/site/updates" && echo *)" = "0.x.json 0.x.json.minisig" ]
ok "as the new one" grep -q '"version": "0.2.0"' "$T/site/updates/0.x.json"
rm -r "$T/site/updates"
release 0.1.0 packages

UPDATE_VERSIONS_KEY="$(cat "$T/stranger.key")"
ok "the key of a stranger does not fit" no versions fits
ok "and it says which one" says "UPDATE_VERSIONS_KEY in the environment \"versions\" does not fit the key of_versions in setup.rs"
ok "and shows nothing of it" no grep -qF "$(tail -1 "$T/stranger.key")" "$T/out"
ok "nothing of it stays either" [ -z "$(grep -rl "trial of a key\|no list of versions" "$T/work")" ]
UPDATE_VERSIONS_KEY="no key"
ok "something else does not fit" no versions fits
ok "in the same words" says "does not fit the key of_versions"
UPDATE_VERSIONS_KEY="$(cat "$T/stranger.key")"
ok "another key than the app has" versions make "$T/other"
ok "is refused" no versions sign "$T/other"
release 0.2.0 stranger
ok "a package of a stranger is told to nobody" no versions make "$T/strange"
release 0.2.0 packages
echo more >> "$T/releases/Wrensmith-0.2.0-windows-x86_64.msi"
ok "a changed package is told to nobody" no versions make "$T/changed"
sed -i.old 's/0.1.0/0.3.0/' "$T/www/updates/0.x.json"
ok "a changed file on the website is heard" no versions check 14
echo "versions.sh: a release comes to the website and back"
