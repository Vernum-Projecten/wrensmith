#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Puts the certificate and the sign-in for Apple in a keychain that lives as long as the job of CI,
# and tells the next steps where they are. Without any secret it does nothing. With only some it fails.
#   keychain.sh make | keychain.sh delete
# https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications
set -euo pipefail

keychain="${RUNNER_TEMP:?only for a job of GitHub}/wrensmith.keychain-db"
if [[ "${1:-}" = delete ]]; then
  # Also what a step left that failed halfway.
  rm -f "$RUNNER_TEMP/certificate.p12" "$RUNNER_TEMP/notary.p8"
  if [[ -f "$keychain" ]]; then security delete-keychain "$keychain"; fi
  exit
fi
[[ "${1:-}" = make ]] || { echo "usage: keychain.sh make | delete" >&2; exit 2; }

given() { # says whether none, all or some of the values are there
  local value filled=0
  for value in "$@"; do if [[ -n "$value" ]]; then filled=$((filled + 1)); fi; done
  case "$filled" in 0) echo none ;; "$#") echo all ;; *) echo some ;; esac
}
signing="$(given "${MACOS_CERTIFICATE:-}" "${MACOS_CERTIFICATE_PASSWORD:-}")"
notary="$(given "${NOTARY_KEY:-}" "${NOTARY_KEY_ID:-}" "${NOTARY_ISSUER_ID:-}")"
if [[ "$signing" = some || "$notary" = some ]]; then
  echo "::error::Some secrets for signing are there and others are missing" >&2
  exit 1
fi
if [[ "$signing" = none ]]; then
  echo "::warning::No certificate, so macOS will warn about this download"
  exit
fi

umask 077
password="$(/usr/bin/openssl rand -hex 24)"
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MACOS_CERTIFICATE" | base64 --decode > "$RUNNER_TEMP/certificate.p12"
security import "$RUNNER_TEMP/certificate.p12" -P "$MACOS_CERTIFICATE_PASSWORD" \
  -T /usr/bin/codesign -t cert -f pkcs12 -k "$keychain"
rm "$RUNNER_TEMP/certificate.p12"
security set-key-partition-list -S apple-tool:,apple: -k "$password" "$keychain" > /dev/null
security list-keychains -d user -s "$keychain" login.keychain-db
{
  echo "WRENSMITH_KEYCHAIN=$keychain"
  echo "WRENSMITH_SIGNING_IDENTITY=Developer ID Application"
} >> "$GITHUB_ENV"

if [[ "$notary" = all ]]; then
  printf '%s\n' "$NOTARY_KEY" > "$RUNNER_TEMP/notary.p8"
  xcrun notarytool store-credentials wrensmith --key "$RUNNER_TEMP/notary.p8" \
    --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID" --keychain "$keychain"
  rm "$RUNNER_TEMP/notary.p8"
  echo "WRENSMITH_NOTARY_PROFILE=wrensmith" >> "$GITHUB_ENV"
fi
