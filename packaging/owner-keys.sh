#!/bin/bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes the keys for the releases of Wrensmith and puts them in the protected places at GitHub.
#
#   bash packaging/owner-keys.sh
#
# You can stop at any moment and run it again: it goes on where it was. What is at GitHub already is
# never replaced. For a new certificate or a new key of Apple, when the old one ends:
#
#   bash packaging/owner-keys.sh certificate
#   bash packaging/owner-keys.sh notary
#
# It never asks for your Apple password, and it never shows a secret.
set -Eeuo pipefail
umask 077

again="${1:-}"
started="$(mktemp)"
trap 'rm -f "$started"' EXIT
case "$again" in '' | certificate | notary) ;; *) echo "usage: owner-keys.sh [certificate | notary]" >&2; exit 2 ;; esac
repo="${WRENSMITH_REPO:-Vernum-Projecten/wrensmith}"
work="${WRENSMITH_KEYS:-$HOME/Wrensmith release keys}"
public="${WRENSMITH_PUBLIC:-$HOME/Downloads/wrensmith-public-keys.txt}"
downloads="${WRENSMITH_DOWNLOADS:-$HOME/Downloads}"
# The one of macOS makes a certificate file that the keychain of macOS can read.
openssl=/usr/bin/openssl

title() { printf '\n\033[1m%s\033[0m\n' "$*"; }
say() { printf '%s\n' "$*"; }
stop() { printf '\n\033[1mStopped:\033[0m %s\n' "$*" >&2; exit 1; }
wait_for_enter() { printf '\n%s ' "${1:-Press Enter to go on.}"; read -r _ || stop "no answer"; }
trap 'printf "\nThis step failed. Nothing is lost: run the same command again.\n" >&2' ERR

[[ "$(uname)" = Darwin ]] || stop "this only works on a Mac."

# ------------------------------------------------------------------ 1
title "1 of 6. Look at this Mac and at GitHub"
command -v gh > /dev/null || stop "the program gh is missing. Install it with: brew install gh"
xcrun --find notarytool > /dev/null 2>&1 || stop "Apple's tools are missing. Install them with: xcode-select --install"
gh auth status > /dev/null 2>&1 || stop "you are not signed in at GitHub. Run: gh auth login"
[[ "$(gh api "repos/$repo" -q .permissions.admin)" = true ]] || stop "this GitHub account is no administrator of $repo."
me="$(gh api user -q .id)"
login="$(gh api user -q .login)"
if ! command -v minisign > /dev/null; then
  command -v brew > /dev/null || stop "the program minisign is missing, and Homebrew too. See https://jedisct1.github.io/minisign/"
  say "Installing minisign, which makes the keys for updates."
  brew install minisign
fi
mkdir -p "$work"
chmod 700 "$work"
# The folder is deleted at the end, so no copy may stay in Time Machine.
tmutil addexclusion "$work" 2> /dev/null || say "Time Machine may copy this folder: $work"
say "Signed in as $login. The keys stand in: $work"

# The old files would be taken for the new ones.
if { [[ "$again" = certificate ]] && [[ -f "$work/certificate.p12" ]]; } \
  || { [[ "$again" = notary ]] && [[ -f "$work/notary.issuer" ]]; }; then
  stop "the files of the last time still stand in $work. Run this without the word '$again', type 'saved' at the end, and then run it again with the word."
fi

# ------------------------------------------------------------------ 2
title "2 of 6. The protected places at GitHub"
# place <name> <reviewers as JSON> <type:name>...
place() {
  local name="$1" reviewers="$2" there wanted found
  shift 2
  printf '{"wait_timer":0,"prevent_self_review":false,"reviewers":%s,"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' \
    "$reviewers" | gh api -X PUT "repos/$repo/environments/$name" --input - > /dev/null
  there="$(gh api "repos/$repo/environments/$name/deployment-branch-policies" -q '.branch_policies[] | .type + ":" + .name')"
  for wanted in "$@"; do
    if ! printf '%s\n' "$there" | grep -qxF "$wanted"; then
      printf '{"type":"%s","name":"%s"}' "${wanted%%:*}" "${wanted#*:}" \
        | gh api -X POST "repos/$repo/environments/$name/deployment-branch-policies" --input - > /dev/null
    fi
  done
  # Anything else that may use the place would be a hole.
  there="$(gh api "repos/$repo/environments/$name/deployment-branch-policies" -q '.branch_policies[] | .type + ":" + .name')"
  while IFS= read -r found; do
    [[ -n "$found" ]] || continue
    printf '%s\n' "$@" | grep -qxF "$found" || stop "the place $name is also open for '$found'. Remove that at https://github.com/$repo/settings/environments"
  done <<< "$there"
}
place release "[{\"type\":\"User\",\"id\":$me}]" branch:main 'tag:v*'
place versions '[]' branch:main
say "release   each use waits for your click. Only main and the tags v* can ask."
say "versions  signs the small file about the newest version, from main only."
if [[ "$(gh api "repos/$repo/immutable-releases" -q .enabled 2> /dev/null)" = true ]]; then
  say "A release cannot be changed after it is published. That was on already."
else
  say "Turn on 'Release immutability' yourself at https://github.com/$repo/settings"
fi

# at_github <environment> <name>   says whether this secret is there. No answer is not a no: with a no,
# a new key takes the place of the one that every installed app trusts.
at_github() {
  local there
  there="$(gh secret list --env "$1" --repo "$repo")" || stop "GitHub does not say which secrets it has. Try again later."
  printf '%s\n' "$there" | cut -f1 | grep -qxF "$2"
}
# keep <environment> <name>   takes the value from standard input, so it never stands in a command
keep() { gh secret set "$2" --env "$1" --repo "$repo" > /dev/null; say "  saved at GitHub: $2 (in $1)"; }

# ------------------------------------------------------------------ 3
title "3 of 6. The two keys for updates"
setup="${WRENSMITH_SETUP:-$(dirname "$0")/../crates/wrensmith_update/src/setup.rs}"
[[ -f "$setup" ]] || stop "run this inside the project, because it compares the keys with those that the app trusts."
# trusted <file name>   prints the public key that the app has, or nothing
trusted() { sed -n "/fn of_${1#update-}()/,/}/s/.*only(\"\(RW[^\"]*\)\").*/\1/p" "$setup"; }
update_key() { # <file name> <environment> <secret>
  local wanted
  wanted="$(trusted "$1")"
  if [[ ! -f "$work/$1.key" ]]; then
    if at_github "$2" "$3"; then say "  is at GitHub already, and stays: $3"; return; fi
    # A new key would stop the updates of every app that is installed.
    [[ -z "$wanted" ]] || stop "$3 is not at GitHub, and the app trusts a key already. Take $1.key from your password manager, put it in $work, and run this again."
    # -E: the app reads Ed25519, and minisign 2 makes another kind without it.
    # -W: without a password, because GitHub keeps it as a secret.
    minisign -G -E -W -p "$work/$1.pub" -s "$work/$1.key" > /dev/null
  fi
  # From the key itself, because an old file can lie beside it.
  rm -f "$work/$1.pub"
  minisign -R -s "$work/$1.key" -p "$work/$1.pub" > /dev/null
  case "$(tail -1 "$work/$1.pub")" in RW*) ;; *) stop "$1 is not an Ed25519 key. Remove $work/$1.key and run this again." ;; esac
  if [[ -n "$wanted" ]] && [[ "$(tail -1 "$work/$1.pub")" != "$wanted" ]]; then
    stop "$work/$1.key is another key than the one that the app trusts, so nothing was changed at GitHub. Move that file away and run this again."
  fi
  keep "$2" "$3" < "$work/$1.key"
}
update_key update-packages release UPDATE_PACKAGES_KEY
update_key update-versions versions UPDATE_VERSIONS_KEY
if [[ -f "$work/update-packages.pub" ]] && [[ -f "$work/update-versions.pub" ]]; then
  {
    echo "Public keys of Wrensmith. These are no secret."
    echo "packages: $(tail -1 "$work/update-packages.pub")"
    echo "versions: $(tail -1 "$work/update-versions.pub")"
  } > "$public"
fi

# ------------------------------------------------------------------ 4
title "4 of 6. The certificate of Apple, for Wrensmith alone"
key="$work/certificate.key"
request="$work/Wrensmith.certSigningRequest"
certificate="$work/certificate.pem"
# fits <file>   says whether this is the certificate for our key, of the right kind
fits() {
  "$openssl" x509 -inform DER -in "$1" -out "$certificate.new" 2> /dev/null || cp "$1" "$certificate.new"
  "$openssl" x509 -in "$certificate.new" -noout 2> /dev/null || return 1
  [[ "$("$openssl" x509 -in "$certificate.new" -noout -pubkey)" = "$("$openssl" rsa -in "$key" -pubout 2> /dev/null)" ]] || return 1
  case "$("$openssl" x509 -in "$certificate.new" -noout -subject)" in *"Developer ID Application"*) ;; *)
    say "Passed over $(basename "$1"): this is another kind of certificate. Make one of the kind 'Developer ID Application'."
    return 1 ;; esac
  case "$("$openssl" x509 -in "$certificate.new" -noout -issuer)" in *G2*) ;; *)
    say "Passed over $(basename "$1"): it is from the old Sub-CA, which ends on 1 February 2027. Make one and choose G2."
    return 1 ;; esac
}
make_certificate() {
if [[ ! -f "$certificate" ]]; then
  [[ -f "$key" ]] || "$openssl" genrsa -out "$key" 2048 2> /dev/null
  [[ -f "$request" ]] || "$openssl" req -new -key "$key" -out "$request" -subj "/CN=Wrensmith releases"
  cat <<TEXT
The website of Apple opens now. Sign in there as you always do, and choose the right team at the
top right when you have more than one. Then:
  1. Choose "Developer ID Application" and click Continue.
  2. When it asks for a Profile Type, choose "G2 Sub-CA (Xcode 11.4.1 or later)".
  3. Click "Choose File" and take this file. The Finder shows it to you:
     $request
  4. Click Continue, and then Download.
Only the Account Holder of the team can do this. Do not remove your other certificates.
TEXT
  wait_for_enter "Press Enter to open the website and the Finder."
  open -R "$request"
  open "https://developer.apple.com/account/resources/certificates/add"
  while [[ ! -f "$certificate" ]]; do
    wait_for_enter "Press Enter when the certificate is downloaded."
    for file in "$downloads"/*.cer; do
      [[ -f "$file" ]] || continue
      if fits "$file"; then mv "$certificate.new" "$certificate"; break; fi
    done
    rm -f "$certificate.new"
    [[ -f "$certificate" ]] || say "There is no certificate for this request in $downloads yet."
  done
fi
"$openssl" x509 -in "$certificate" -noout -checkend 2592000 > /dev/null || stop "this certificate ends within 30 days."
say "It is right, and counts until $("$openssl" x509 -in "$certificate" -noout -enddate | cut -d= -f2)."
# The certificate between ours and Apple, so that signing works on every computer of GitHub.
between="$work/between.pem"
if [[ ! -f "$between" ]]; then
  curl --proto '=https' --fail --silent --show-error --max-time 60 -o "$between.cer" "https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer"
  "$openssl" x509 -inform DER -in "$between.cer" -out "$between"
  rm "$between.cer"
fi
[[ -f "$work/certificate.password" ]] || "$openssl" rand -hex 24 | tr -d '\n' > "$work/certificate.password"
"$openssl" pkcs12 -export -inkey "$key" -in "$certificate" -certfile "$between" -name "Wrensmith releases" \
  -out "$work/certificate.p12" -passout "file:$work/certificate.password"
base64 -i "$work/certificate.p12" | tr -d '\n' | keep release MACOS_CERTIFICATE
keep release MACOS_CERTIFICATE_PASSWORD < "$work/certificate.password"
}
if [[ "$again" != certificate ]] && [[ ! -f "$key" ]] && at_github release MACOS_CERTIFICATE; then
  say "  is at GitHub already, and stays: MACOS_CERTIFICATE"
else
  make_certificate
fi

# ------------------------------------------------------------------ 5
title "5 of 6. The key that lets Apple check the app"
make_notary() {
# Only a key that came after the start of this script is ours. Keys of your other apps stay where they are.
[[ -f "$work/notary.asked" ]] || touch -r "$started" "$work/notary.asked"
if [[ ! -f "$work/notary.issuer" ]]; then
  cat <<TEXT
Another website of Apple opens now. Then:
  1. Open "Users and Access", then "Integrations", then "Team Keys". An individual key does not work.
     The first time, Apple may ask you to request access. That can take a while: run this again later.
  2. Click the plus. Name: Wrensmith releases. Access: Developer.
  3. Click Generate, and then Download. Apple gives the file only once.
  4. Copy the "Issuer ID" on that page. It is a long number with dashes, and no secret.
TEXT
  [[ ! -f "$certificate" ]] || say "Take the same team as for the certificate:$("$openssl" x509 -in "$certificate" -noout -subject | sed -E 's/.*O ?= ?([^\/,]*).*/ \1/')"
  wait_for_enter "Press Enter to open the website."
  open "https://appstoreconnect.apple.com/access/integrations/api"
  while :; do
    wait_for_enter "Press Enter when the key is downloaded."
    for found in "$downloads"/AuthKey_*.p8; do
      if [[ -f "$found" ]] && [[ "$found" -nt "$work/notary.asked" ]]; then rm -f "$work"/AuthKey_*.p8; mv "$found" "$work/"; fi
    done
    file=""
    for found in "$work"/AuthKey_*.p8; do [[ ! -f "$found" ]] || file="$found"; done
    if [[ -z "$file" ]]; then say "There is no AuthKey_....p8 in $downloads that came after the start of this script."; continue; fi
    id="$(basename "$file" .p8)"
    id="${id#AuthKey_}"
    printf 'Paste the Issuer ID and press Enter: '
    read -r issuer || stop "no answer"
    issuer="$(printf '%s' "$issuer" | tr -d '[:space:]')"
    if ! printf '%s' "$issuer" | grep -qiE '^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$'; then
      say "That is no Issuer ID. It looks like 12345678-1234-1234-1234-123456789012."
      continue
    fi
    say "Asking Apple whether this key works."
    if xcrun notarytool history --key "$file" --key-id "$id" --issuer "$issuer" > /dev/null 2> "$work/apple-says.txt"; then
      rm -f "$work/apple-says.txt"
      printf '%s' "$id" > "$work/notary.id"
      printf '%s' "$issuer" > "$work/notary.issuer"
      break
    fi
    say "Apple does not accept it. This is what it says:"
    head -5 "$work/apple-says.txt"
    say "Look whether it is a Team Key with the access Developer, and whether the Issuer ID is right."
  done
fi
keep release NOTARY_KEY < "$work/AuthKey_$(cat "$work/notary.id").p8"
keep release NOTARY_KEY_ID < "$work/notary.id"
keep release NOTARY_ISSUER_ID < "$work/notary.issuer"
}
if [[ "$again" != notary ]] && [[ ! -f "$work/notary.asked" ]] && at_github release NOTARY_KEY; then
  say "  is at GitHub already, and stays: NOTARY_KEY"
else
  make_notary
fi

# ------------------------------------------------------------------ 6
title "6 of 6. Your own copy"
have="$(gh secret list --env release --repo "$repo" | cut -f1; gh secret list --env versions --repo "$repo" | cut -f1)"
for secret in UPDATE_PACKAGES_KEY UPDATE_VERSIONS_KEY MACOS_CERTIFICATE MACOS_CERTIFICATE_PASSWORD NOTARY_KEY NOTARY_KEY_ID NOTARY_ISSUER_ID; do
  printf '%s\n' "$have" | grep -qxF "$secret" || stop "$secret is not at GitHub. Run this again."
done
say "All seven secrets are at GitHub."
copies=""
for file in "$work"/update-*.key "$work"/certificate.p12 "$work"/certificate.password "$work"/AuthKey_*.p8; do
  [[ ! -f "$file" ]] || copies="$copies  $(basename "$file")
"
done
if [[ -n "$copies" ]]; then
  printf '\nNow put these files in your password manager, as attachments:\n%s' "$copies"
  say "update-packages.key is the most important one. Without it, nobody can update the app any more."
  say "The Finder shows the folder."
  open "$work"
  printf '\nType "saved" when they are in your password manager. Then the folder is deleted.\nPress only Enter to keep it: '
  read -r answer || answer=""
  if [[ "$answer" = saved ]]; then
    rm -f "$work"/update-*.key "$work"/update-*.pub "$work"/certificate.* "$work"/between.pem "$work"/notary.* \
      "$work"/AuthKey_*.p8 "$work"/Wrensmith.certSigningRequest "$work"/.DS_Store
    rmdir "$work" 2> /dev/null || say "There are other files in $work, so the folder stays."
  else
    say "The folder stays. Run this again when the copies are saved."
  fi
fi
title "Done"
[[ ! -f "$public" ]] || say "The public keys, which are no secret, are in $public. Tell Claude that you are ready."
