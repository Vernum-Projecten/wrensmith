#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes the .dmg for macOS from the two programs, and the archive with which an installed app updates
# itself (ADR 0047). It prints both names.
#   package.sh <folder of the programs and the licences> <new folder for the result>
#   package.sh --self-test    prove the answers about certificates and programs
# The version is the one in Cargo.toml, so that no other can stand in the name.
# It reads these, and a file of the repository never holds them:
#   WRENSMITH_SIGNING_IDENTITY  name or hash of a "Developer ID Application" certificate. Without
#                               it the app is only sealed, and macOS warns people about it.
#   WRENSMITH_NOTARY_PROFILE    profile that `notarytool store-credentials` made. Without it Apple
#                               does not look at the app.
#   WRENSMITH_KEYCHAIN          keychain that holds both, when it is not the usual one.
#   WRENSMITH_MAKE_DISK         "yes" lets it make its disk outside of CI.
# It needs dmgbuild, which requirements.txt names.
# https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
set -euo pipefail

say() { printf '%s\n' "$*" >&2; }
fail() { say "error: $*"; exit 1; }

# Prints ended, soon or good for the certificate in a file. Soon is within 30 days. The second word
# is a number of seconds to look ahead, for the test.
lasts() {
  local ahead="${2:-0}"
  if ! /usr/bin/openssl x509 -in "$1" -noout -checkend "$ahead" > /dev/null; then
    echo ended
  elif ! /usr/bin/openssl x509 -in "$1" -noout -checkend $((ahead + 2592000)) > /dev/null; then
    echo soon
  else
    echo good
  fi
}

# Writes the certificate with this hash to a file. Only its public part is read.
certificate() {
  security find-certificate -a -Z -p ${keychain[@]+"${keychain[@]}"} | awk -v wanted="$1" '
    /^SHA-1 hash:/ { found = ($3 == wanted && !done) }
    # It reads to the end, because `security` fails when nobody listens any more.
    found && /BEGIN CERTIFICATE/ { inside = 1 }
    inside { print }
    inside && /END CERTIFICATE/ { inside = 0; done = 1 }' > "$2"
  [[ -s "$2" ]] || fail "the certificate cannot be read"
}

# Says no to a program that is not for Apple Silicon, and only for that.
check_program() {
  local made_for
  made_for="$(lipo -archs "$1" 2> /dev/null)" || made_for="no program"
  [[ "$made_for" = arm64 ]] || fail "$(basename "$1") is for: $made_for. It has to be arm64"
}

# Prints the hash of the one certificate that the name or hash stands for. One that has ended counts,
# so that the message can say so.
choose() {
  local hashes
  hashes="$(security find-identity -p codesigning ${keychain[@]+"${keychain[@]}"} \
    | grep -F "Developer ID Application" | grep -F -- "$1" | awk '{ print $2 }' | sort -u)" || true
  [[ -n "$hashes" ]] || fail "no Developer ID Application certificate fits WRENSMITH_SIGNING_IDENTITY"
  [[ "$hashes" != *$'\n'* ]] || fail "more than one certificate fits. Give its hash"
  printf '%s\n' "$hashes"
}

check_certificate() {
  local file="$1" until
  until="$(/usr/bin/openssl x509 -in "$file" -noout -enddate)"
  case "$(lasts "$file" "${2:-0}")" in
    ended) fail "the certificate has ended (${until#notAfter=}). Make a new one at Apple" ;;
    soon) say "${GITHUB_ACTIONS:+::warning::}The certificate ends within 30 days (${until#notAfter=}). Make a new one at Apple" ;;
    good) say "The certificate lasts until ${until#notAfter=}" ;;
  esac
}

self_test() {
  local folder one days wanted got
  folder="$(mktemp -d)"
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=test -days 100 \
    -keyout "$folder/key.pem" -out "$folder/test.pem" 2> /dev/null
  # The certificate lasts 100 days, seen from today and from later days.
  for one in "0 good" "69 good" "71 soon" "99 soon" "101 ended"; do
    days="${one% *}" wanted="${one#* }"
    got="$(lasts "$folder/test.pem" $((days * 86400)))"
    [[ "$got" = "$wanted" ]] || fail "after $days days it is $got, not $wanted"
  done
  if (check_certificate "$folder/test.pem" 8726400) 2> /dev/null; then fail "an ended certificate was taken"; fi
  (check_certificate "$folder/test.pem" 6134400) 2>&1 | grep -q "within 30 days" || fail "no warning"
  printf 'text' > "$folder/text"
  if (check_program "$folder/text") 2> /dev/null; then fail "a text was taken as a program"; fi
  # A program of macOS holds more than one processor, and we ship one.
  if (check_program /bin/ls) 2> /dev/null; then fail "a program for two processors was taken"; fi
  lipo /bin/ls -thin x86_64 -output "$folder/intel"
  if (check_program "$folder/intel") 2> /dev/null; then fail "a program for Intel was taken"; fi
  mkdir -p "$folder/one"
  printf 'text' > "$folder/one/file"
  ln -s file "$folder/one/link"
  cp -RP "$folder/one" "$folder/two"
  same "$folder/one" "$folder/two" || fail "two equal folders differ"
  chmod 755 "$folder/two/file"
  if same "$folder/one" "$folder/two" 2> /dev/null; then fail "other rights were not seen"; fi
  chmod 644 "$folder/two/file"
  rm "$folder/two/link"
  cp "$folder/two/file" "$folder/two/link"
  if same "$folder/one" "$folder/two" 2> /dev/null; then fail "a lost link was not seen"; fi
  say "package.sh: self-test passed"
}

icon() {
  local size work="$2"
  # The size in the picture, so that each one is drawn sharp.
  mkdir -p "$work/app.iconset"
  for size in 16 32 128 256 512; do
    draw "$1" "$size" "$work/app.iconset/icon_${size}x${size}.png"
    draw "$1" $((size * 2)) "$work/app.iconset/icon_${size}x${size}@2x.png"
  done
  iconutil --convert icns --output "$3" "$work/app.iconset"
}

draw() { # <picture> <width> <result> [<height>]
  local svg="$3.svg"
  sed "s|<svg |<svg width=\"$2\" height=\"${4:-$2}\" |" "$1" > "$svg"
  sips -s format png "$svg" --out "$3" > /dev/null
  rm "$svg"
}

# Compares two apps: every file, with the ticket of Apple, every link, and the rights.
same() {
  diff -r --no-dereference "$1" "$2" >&2 || return 1
  diff <(rights "$1") <(rights "$2") >&2
}

rights() { (cd "$1" && find . -exec stat -f '%N %HT %Lp %Y' {} + | LC_ALL=C sort); }

notarize() {
  local answer
  answer="$(xcrun notarytool submit "$1" --keychain-profile "$WRENSMITH_NOTARY_PROFILE" \
    ${WRENSMITH_KEYCHAIN:+--keychain "$WRENSMITH_KEYCHAIN"} --wait --output-format plist)" \
    || fail "Apple could not be asked: $answer"
  # `--wait` also ends well when Apple says no.
  answer="$(plutil -extract status raw - <<< "$answer")"
  [[ "$answer" = Accepted ]] || fail "Apple answered: $answer. notarytool log has the reasons"
}

keychain=()
if [[ -n "${WRENSMITH_KEYCHAIN:-}" ]]; then keychain=("$WRENSMITH_KEYCHAIN"); fi

if [[ "${1:-}" = --self-test ]]; then
  self_test
  exit
fi
[[ $# = 2 ]] || fail "usage: package.sh <folder of the programs> <new folder>"
# dmgbuild 2.0.0 formats and ejects its disk by the name of the device, and macOS gives that name again. At GitHub
# nothing else connects a disk meanwhile.
[[ -n "${CI:-}" || "${WRENSMITH_MAKE_DISK:-}" = yes ]] \
  || fail "this makes a disk. Let nothing else connect or eject one meanwhile, and say so with WRENSMITH_MAKE_DISK=yes"
programs="$1" out="$2"
here="$(cd "$(dirname "$0")" && pwd)"
brand="$here/../../docs/design/brand/icon.svg"
version="$("$here/../version.sh")"
check_program "$programs/wrensmith"
check_program "$programs/wrensmith_engine"
[[ -f "$programs/licences/index.html" ]] || fail "scripts/licences.sh has not made $programs/licences"
mkdir "$out"
out="$(cd "$out" && pwd)"

identity=- stamp=--timestamp=none note=-not-signed
if [[ -n "${WRENSMITH_SIGNING_IDENTITY:-}" ]]; then
  identity="$(choose "$WRENSMITH_SIGNING_IDENTITY")"
  certificate "$identity" "$out/certificate.pem"
  check_certificate "$out/certificate.pem"
  stamp=--timestamp note=-not-notarized
elif [[ -n "${WRENSMITH_NOTARY_PROFILE:-}" ]]; then
  fail "Apple only looks at an app that a certificate signed"
fi

app="$out/Wrensmith.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out/work"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
install -m 755 "$programs/wrensmith" "$programs/wrensmith_engine" "$app/Contents/MacOS/"
icon "$brand" "$out/work" "$app/Contents/Resources/Wrensmith.icns"
cp -R "$programs/licences" "$app/Contents/Resources/licences"

seal() {
  codesign --force --options runtime "$stamp" --sign "$identity" \
    ${WRENSMITH_KEYCHAIN:+--keychain "$WRENSMITH_KEYCHAIN"} "$@"
}
# From the inside to the outside, as Apple asks.
seal --identifier eu.wrensmith.Wrensmith.Engine "$app/Contents/MacOS/wrensmith_engine"
seal "$app"
codesign --verify --deep --strict "$app"

if [[ -n "${WRENSMITH_NOTARY_PROFILE:-}" ]]; then
  # The app gets its own ticket, because an update takes it out of the image.
  ditto -c -k --keepParent "$app" "$out/work/app.zip"
  notarize "$out/work/app.zip"
  xcrun stapler staple -q "$app"
  note=
fi
# It gets its real name when everything about it is right.
dmg="$out/work/finished.dmg"
draw "$here/window.svg" 660 "$out/work/window.png" 400
draw "$here/window.svg" 1320 "$out/work/window@2x.png" 800
dmgbuild --settings "$here/window.py" -D "app=$app" -D "background=$out/work/window.png" \
  Wrensmith "$dmg" >&2
if [[ "$identity" != - ]]; then seal "$dmg"; fi
if [[ -z "$note" ]]; then
  notarize "$dmg"
  xcrun stapler staple -q "$dmg"
  spctl --assess --type open --context context:primary-signature "$dmg"
fi

# People take the app out of the image, so the seal has to hold there and in a copy.
image="$out/work/image"
mkdir "$image"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$image" "$dmg"
trap 'hdiutil detach -quiet -force "$image"' EXIT
codesign --verify --deep --strict "$image/Wrensmith.app"
ditto "$image/Wrensmith.app" "$out/work/copy.app"
codesign --verify --deep --strict "$out/work/copy.app"
if [[ -z "$note" ]]; then spctl --assess --type execute "$out/work/copy.app"; fi

# An update gets the same app, with its ticket, and no files with marks of this computer beside it.
tar --no-mac-metadata --no-xattrs -czf "$out/work/update.tar.gz" -C "$out" Wrensmith.app
mkdir "$out/work/unpacked"
tar -xzf "$out/work/update.tar.gz" -C "$out/work/unpacked"
codesign --verify --deep --strict "$out/work/unpacked/Wrensmith.app"
same "$app" "$out/work/unpacked/Wrensmith.app" || fail "the archive changed the app"
if [[ -z "$note" ]]; then xcrun stapler validate -q "$out/work/unpacked/Wrensmith.app"; fi

named="$out/Wrensmith-$version-macos-arm64$note"
mv "$dmg" "$named.dmg"
mv "$out/work/update.tar.gz" "$named.tar.gz"
printf '%s\n' "$named.dmg" "$named.tar.gz"
