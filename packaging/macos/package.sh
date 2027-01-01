#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes the .dmg for macOS from the two programs, and the archive with which an installed app updates
# itself (ADR 0047). It prints both names.
#   package.sh <folder of the programs and the licences> <new folder for the result>
# The version is the one in Cargo.toml, so that no other can stand in the name.
# It reads these, and a file of the repository never holds them:
#   WRENSMITH_SIGNING_IDENTITY  name of a "Developer ID Application" certificate. Without it the app is
#                               only sealed, and macOS warns people about it.
#   WRENSMITH_NOTARY_PROFILE    profile that `notarytool store-credentials` made. Without it Apple
#                               does not look at the app.
#   WRENSMITH_KEYCHAIN          keychain that holds both, when it is not the usual one.
#   WRENSMITH_MAKE_DISK         "yes" lets it make its disk outside of CI.
# It needs dmgbuild, which requirements.txt names.
# https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
set -euo pipefail

say() { printf '%s\n' "$*" >&2; }
fail() { say "error: $*"; exit 1; }

# Says no to a program that is not for Apple Silicon, and only for that.
check_program() {
  local made_for
  made_for="$(lipo -archs "$1" 2> /dev/null)" || made_for="no program"
  [[ "$made_for" = arm64 ]] || fail "$(basename "$1") is for: $made_for. It has to be arm64"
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

notarize() {
  local answer
  answer="$(xcrun notarytool submit "$1" --keychain-profile "$WRENSMITH_NOTARY_PROFILE" \
    ${WRENSMITH_KEYCHAIN:+--keychain "$WRENSMITH_KEYCHAIN"} --wait --output-format plist)" \
    || fail "Apple could not be asked: $answer"
  # `--wait` also ends well when Apple says no.
  answer="$(plutil -extract status raw - <<< "$answer")"
  [[ "$answer" = Accepted ]] || fail "Apple answered: $answer. notarytool log has the reasons"
}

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
  identity="$WRENSMITH_SIGNING_IDENTITY"
  stamp=--timestamp note=-not-notarized
elif [[ -n "${WRENSMITH_NOTARY_PROFILE:-}" ]]; then
  fail "Apple only looks at an app that a certificate signed"
fi

app="$out/Wrensmith.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out/work"
# Apple allows three numbers there: https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundleshortversionstring
sed "s/@VERSION@/${version%%-*}/g" "$here/Info.plist" > "$app/Contents/Info.plist"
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
if [[ -z "$note" ]]; then
  xcrun stapler validate -q "$out/work/unpacked/Wrensmith.app"
  # The app asks the same before it installs an update.
  team="$(sed -n 's/^pub const TEAM: &str = "\(.*\)";$/\1/p' "$here/../../crates/wrensmith_update/src/setup.rs")"
  codesign --verify --test-requirement \
    "=notarized and anchor apple generic and certificate leaf[subject.OU] = \"${team:?}\"" "$out/work/unpacked/Wrensmith.app"
fi

named="$out/Wrensmith-$version-macos-arm64$note"
mv "$dmg" "$named.dmg"
mv "$out/work/update.tar.gz" "$named.tar.gz"
printf '%s\n' "$named.dmg" "$named.tar.gz"
