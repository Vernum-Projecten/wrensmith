#!/bin/bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Proves owner-keys.sh with a false GitHub, Apple, Finder and minisign, on a Mac. All keys are made here
# and thrown away, and nothing leaves the folder.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/owner-keys.sh"
T="$(mktemp -d)"
export T
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin" "$T/down" "$T/github" "$T/home"
issuer=11111111-2222-3333-4444-555555555555

cat > "$T/bin/gh" <<'GH'
#!/bin/bash
echo "gh $*" >> "$T/calls"
case "$*" in
  "auth status") ;;
  "api user -q .id") echo 42 ;;
  "api user -q .login") echo pretend ;;
  *permissions.admin | *immutable-releases*) echo true ;;
  "api -X PUT"*) cat > "$T/github/$(basename "$4").json" ;;
  "api -X POST"*) sed -E 's/.*"type":"([^"]*)","name":"([^"]*)".*/\1:\2/' >> "$T/github/$(basename "$(dirname "$4")").places"
    echo >> "$T/github/$(basename "$(dirname "$4")").places" ;;
  *deployment-branch-policies*) sed '/^$/d' "$T/github/$(basename "$(dirname "$2")").places" 2> /dev/null || true ;;
  "secret set"*) cat > "$T/github/$5.$3" ;;
  "secret list"*)
    [ ! -f "$T/offline" ] || { echo "error connecting to api.github.com" >&2; exit 1; }
    for file in "$T/github/$4".*_*; do [ ! -f "$file" ] || printf '%s\tnow\n' "${file##*.}"; done ;;
  *) echo "unknown: $*" >&2; exit 1 ;;
esac
GH
cat > "$T/bin/minisign" <<'MINISIGN'
#!/bin/bash
[ "$1 $2" = "-R -f" ] || { echo "only the owner makes a new key" >&2; exit 1; }
while [ $# -gt 0 ]; do
  case "$1" in -p) public="$2" ;; -s) secret="$2" ;; esac
  shift
done
printf 'untrusted comment: pretended\nRW%s\n' "$(sed -n 's/^SECRET //p' "$secret")" > "$public"
MINISIGN
cat > "$T/bin/open" <<'OPEN'
#!/bin/bash
# certificate <authority> <kind> <file>, for the request of the script
certificate() {
  /usr/bin/openssl req -new -key "$T/keys/certificate.key" -subj "/CN=$2: Pretend (ABC)/O=Pretend" -out "$T/request"
  /usr/bin/openssl x509 -req -in "$T/request" -CA "$T/$1.pem" -CAkey "$T/$1.key" -set_serial "$RANDOM" -days 365 \
    -out "$T/pem" 2> /dev/null
  /usr/bin/openssl x509 -in "$T/pem" -outform DER -out "$T/down/$3"
}
case "$*" in
  *certificates/add)
    # The two wrong ones come first in the folder.
    certificate old "Developer ID Application" a.cer
    certificate g2 "Developer ID Installer" b.cer
    [ -f "$T/only-wrong" ] || certificate g2 "Developer ID Application" c.cer
    # A person can be quicker than the script, and have the key for the notary before it asks.
    sleep 1
    echo "SECRET ours" > "$T/down/AuthKey_OURS123456.p8" ;;
esac
OPEN
cat > "$T/bin/xcrun" <<'XCRUN'
#!/bin/bash
case "$*" in *history*) case "$*" in *11111111-*) ;; *) echo "Error: HTTP 401" >&2; exit 1 ;; esac ;; esac
XCRUN
cat > "$T/bin/curl" <<'CURL'
#!/bin/bash
while [ $# -gt 0 ]; do [ "$1" != -o ] || /usr/bin/openssl x509 -in "$T/g2.pem" -outform DER -out "$2"; shift; done
CURL
printf '#!/bin/bash\n' > "$T/bin/tmutil"
chmod +x "$T"/bin/*
for name in old g2; do
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -keyout "$T/$name.key" -out "$T/$name.pem" -days 900 \
    -subj "/CN=Developer ID Certification Authority/OU=$(echo "$name" | tr '[:lower:]' '[:upper:]')/O=Pretend" 2> /dev/null
done

# run <answers> [<word>]   runs the script, and keeps what it says and how it ended
run() {
  local answers="$1"
  shift
  ended=0
  # shellcheck disable=SC2059 # The answers hold the ends of the lines.
  printf "$answers" | PATH="$T/bin:/usr/bin:/bin" HOME="$T/home" WRENSMITH_REPO=a/b WRENSMITH_KEYS="$T/keys" \
    WRENSMITH_SETUP="$T/setup.rs" WRENSMITH_DOWNLOADS="$T/down" /bin/bash "$script" "$@" > "$T/out" 2>&1 || ended=$?
}
ok() { # <what> <command>...
  local what="$1"
  shift
  if ! "$@"; then
    echo "wrong: $what" >&2
    cat "$T/out" >&2
    exit 1
  fi
}
says() { grep -qF "$1" "$T/out"; }
no() { ! "$@"; }
secrets() { cksum "$T"/github/*.*_*; }

echo "SECRET of another app" > "$T/down/AuthKey_OTHERAPP99.p8"
touch -t 202001010000 "$T/down/AuthKey_OTHERAPP99.p8"

# The app trusts these two, as in setup.rs, and the owner has their copies.
mkdir -m 700 "$T/keys"
for name in packages versions; do
  printf 'untrusted comment: pretended\nSECRET of-%s\n' "$name" > "$T/keys/update-$name.key"
  printf 'pub fn of_%s() -> Self {\n    Self::only("RWof-%s")\n}\n' "$name" "$name"
done > "$T/setup.rs"
chmod 600 "$T"/keys/*
touch "$T/only-wrong"
run '\n\n'
ok "a certificate from the old Sub-CA is passed over" says "Passed over a.cer"
ok "a certificate of another kind is passed over" says "Passed over b.cer"
rm "$T/only-wrong"

run "\n\n\n\nnonsense\n\n99999999-2222-3333-4444-555555555555\n\n$issuer\n\n"
ok "it goes on where it was, past two wrong certificates and answers" [ "$ended" = 0 ]
ok "seven secrets are there" [ "$(secrets | wc -l | tr -d ' ')" = 7 ]
ok "a person approves a release" grep -q '"reviewers":\[{"type":"User","id":42}\]' "$T/github/release.json"
ok "release takes main and v*" [ "$(sed '/^$/d' "$T/github/release.places" | paste -sd, -)" = "branch:main,tag:v*" ]
ok "versions takes main alone" [ "$(sed '/^$/d' "$T/github/versions.places")" = branch:main ]
ok "the key of another app stays" [ -f "$T/down/AuthKey_OTHERAPP99.p8" ]
ok "the key for Apple is ours" grep -q ours "$T/github/release.NOTARY_KEY"
ok "nobody else can read the files" [ -z "$(find "$T/keys" -type f -perm +077)" ]
ok "no secret stands in a command" no grep -qE "SECRET|$(cat "$T/keys/certificate.password")" "$T/calls"
ok "no secret is shown" no grep -qE "SECRET|$(cat "$T/keys/certificate.password")" "$T/out"

for word in certificate notary; do
  run '' "$word"
  ok "old files are not taken for new ones" says "still stand in"
done

run 'saved\n'
ok "the folder is deleted" [ ! -e "$T/keys" ]
secrets > "$T/before"
run ''
ok "nothing changes after that" [ "$(secrets)" = "$(cat "$T/before")" ]

# Without an answer of GitHub it once made new keys, and no installed app would have taken an update again.
touch "$T/offline"
run '\n\n'
ok "it stops without an answer of GitHub" [ "$ended" != 0 ]
ok "and keeps every secret" [ "$(secrets)" = "$(cat "$T/before")" ]
rm "$T/offline"

rm "$T"/down/*.cer
run '\n\nsaved\n' certificate
ok "a new certificate comes" [ "$ended" = 0 ]
ok "and only that changes" [ "$(secrets | grep -vFxf "$T/before" | sed 's/.*\.//' | sort | paste -sd, -)" = MACOS_CERTIFICATE,MACOS_CERTIFICATE_PASSWORD ]

# A folder from another day has other keys. They look right, also with the file of the right one beside them.
mkdir -p "$T/keys"
printf 'untrusted comment: pretended\nSECRET 7\n' > "$T/keys/update-packages.key"
printf 'untrusted comment: pretended\n%s\n' RWof-packages > "$T/keys/update-packages.pub"
secrets > "$T/before"
run ''
ok "another update key is refused" says "is another key than the one that the app trusts"
ok "and GitHub keeps its own" [ "$(secrets)" = "$(cat "$T/before")" ]
# The same when the script cannot read the source any more, here with the key on a line of its own.
cp "$T/setup.rs" "$T/right.rs"
tr '(' '\n' < "$T/right.rs" > "$T/setup.rs"
run ''
ok "a source without a readable key stops it" says "that this script can read"
ok "and GitHub keeps its own again" [ "$(secrets)" = "$(cat "$T/before")" ]
mv "$T/right.rs" "$T/setup.rs"
rm "$T/keys/update-packages.key" "$T/keys/update-packages.pub"
mv "$T/github/release.UPDATE_PACKAGES_KEY" "$T/copy"
run ''
ok "a lost one is asked for, and no new one is made" says "Take update-packages.key from your password manager"
ok "so none is there" [ ! -e "$T/github/release.UPDATE_PACKAGES_KEY" ]
cp "$T/copy" "$T/keys/update-packages.key"
run ''
ok "the copy of the owner goes back" cmp -s "$T/copy" "$T/github/release.UPDATE_PACKAGES_KEY"

echo 'branch:*' >> "$T/github/versions.places"
run ''
ok "a place that is open for more stops it" says "is also open for 'branch:*'"
echo "owner-keys.sh: self-test passed"
