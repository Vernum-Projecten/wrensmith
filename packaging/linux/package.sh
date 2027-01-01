#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes the AppImage and the .deb from the two programs (ADR 0047), and prints their names.
#   package.sh <folder of the programs and the licences> <new folder for the result>
# It reads two files that tools.sh fetches, and never lets a tool fetch one itself:
#   APPIMAGETOOL      the program that makes an AppImage
#   APPIMAGE_RUNTIME  the first part of every AppImage, which opens it
# SOURCE_DATE_EPOCH is the time of the release, in seconds.
# https://docs.appimage.org/packaging-guide/manual.html
# https://www.debian.org/doc/debian-policy/ch-controlfields.html
set -euo pipefail

fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

[[ $# = 2 ]] || fail "usage: package.sh <folder of the programs> <new folder>"
: "${APPIMAGETOOL:?}" "${APPIMAGE_RUNTIME:?}" "${SOURCE_DATE_EPOCH:?}"
here="$(cd "$(dirname "$0")" && pwd)"
programs="$(cd "$1" && pwd)"
version="$("$here/../version.sh")"
debian="$("$here/../version.sh" --deb)"
type=stable
if [[ "$version" = *-* ]]; then type=development; fi
id=eu.wrensmith.Wrensmith
# The C library of Ubuntu 24.04, the oldest system that we support.
glibc=2.39
for name in wrensmith wrensmith_engine; do
  [[ "$(objdump -f "$programs/$name" 2> /dev/null)" = *elf64-x86-64* ]] || fail "$name is no program for x86-64"
done
asks="$(objdump -T "$programs/wrensmith" "$programs/wrensmith_engine" | grep -oE 'GLIBC_[0-9.]+' | sort -V | tail -1)"
[[ "$(printf '%s\n' "GLIBC_$glibc" "$asks" | sort -V | tail -1)" = "GLIBC_$glibc" ]] \
  || fail "the programs ask for $asks. Build them on Ubuntu 24.04"
[[ -f "$programs/licences/index.html" ]] || fail "scripts/licences.sh has not made $programs/licences"
mkdir "$2"
out="$(cd "$2" && pwd)"
work="$out/work"

# Puts the files that both packages have below a folder.
common() {
  local share="$1/usr/share"
  install -D -m 644 "$here/$id.desktop" "$share/applications/$id.desktop"
  install -D -m 644 "$here/../../docs/design/brand/icon.svg" "$share/icons/hicolor/scalable/apps/$id.svg"
  mkdir -p "$share/metainfo"
  sed -e "s/@VERSION@/$debian/" -e "s/@TYPE@/$type/" -e "s/@DATE@/$(date -u -d "@$SOURCE_DATE_EPOCH" +%F)/" \
    "$here/$id.metainfo.xml" > "$share/metainfo/$id.metainfo.xml"
  chmod 644 "$share/metainfo/$id.metainfo.xml"
  install -D -m 644 "$here/copyright" "$share/doc/wrensmith/copyright"
  cp -R "$programs/licences" "$share/doc/wrensmith/licences"
}

dir="$work/Wrensmith.AppDir"
common "$dir"
install -D -m 755 -t "$dir/usr/bin" "$programs/wrensmith" "$programs/wrensmith_engine"
# A desktop does not always have these. Everything else that the programs need stands on the list of what
# every desktop has: https://github.com/AppImageCommunity/pkg2appimage/blob/master/excludelist
mkdir -p "$dir/usr/lib"
for one in "libxkbcommon.so.0 libxkbcommon0 libxkbcommon" \
  "libxkbcommon-x11.so.0 libxkbcommon-x11-0 libxkbcommon" "libxcb-xkb.so.1 libxcb-xkb1 libxcb"; do
  read -r library package licence <<< "$one"
  # The list has the text of the version that goes in. Read a new one before you put it there.
  cmp "/usr/share/doc/$package/copyright" "$programs/licences/$licence.txt" >&2 \
    || fail "site/licences/$licence.txt is not the licence of this $package"
  found="$(ldd "$programs/wrensmith" | awk -v name="$library" '$1 == name { print $3 }')"
  [[ -f "$found" ]] || fail "$library is not on this computer"
  install -m 644 "$found" "$dir/usr/lib/$library"
  patchelf --set-rpath "\$ORIGIN" "$dir/usr/lib/$library"
done
# In the program itself, so that no variable changes where other programs look for their libraries.
patchelf --set-rpath "\$ORIGIN/../lib" "$dir/usr/bin/wrensmith" "$dir/usr/bin/wrensmith_engine"
sed "s/@GLIBC@/$glibc/" "$here/AppRun" > "$dir/AppRun"
chmod 755 "$dir/AppRun"
ln -s "usr/share/applications/$id.desktop" "$dir/$id.desktop"
ln -s "usr/share/icons/hicolor/scalable/apps/$id.svg" "$dir/$id.svg"
ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream \
  --runtime-file "$APPIMAGE_RUNTIME" "$dir" "$work/app" >&2

deb="$work/deb"
common "$deb"
install -D -m 755 -t "$deb/usr/lib/wrensmith" "$programs/wrensmith" "$programs/wrensmith_engine"
# With this file the app tells a person to open a new .deb.
install -m 644 /dev/null "$deb/usr/lib/wrensmith/deb-package"
mkdir -p "$deb/usr/bin" "$deb/DEBIAN" "$work/debian"
ln -s ../lib/wrensmith/wrensmith "$deb/usr/bin/wrensmith"
# The tool of Debian finds the libraries that the programs name. They load Vulkan while they run.
touch "$work/debian/control"
needs="$(cd "$work" && dpkg-shlibdeps -O "$deb/usr/lib/wrensmith/wrensmith" "$deb/usr/lib/wrensmith/wrensmith_engine")"
needs="${needs#shlibs:Depends=}"
[[ "$needs" = *"libc6 (>= "* ]] || fail "dpkg-shlibdeps names no libc6: $needs"
# The tool takes the oldest one that would do. An older system than ours has to say no before it installs.
needs="$(sed -E "s/libc6 \(>= [^)]*\)/libc6 (>= $glibc)/" <<< "$needs")"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: wrensmith
Version: $debian
Section: devel
Priority: optional
Architecture: amd64
Maintainer: Wrensmith contributors <info@vernumprojecten.nl>
Homepage: https://wrensmith.eu
Installed-Size: $(du -k -s --apparent-size "$deb/usr" | cut -f1)
Depends: $needs, libvulkan1
Recommends: mesa-vulkan-drivers | vulkan-icd
Description: game editor for Rust and Bevy
 Open your Bevy project, build its scenes by hand and play your game. Every
 step can be undone. The game stays a normal Cargo project.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "$work/deb.deb" >&2

mv "$work/app" "$out/Wrensmith-$version-linux-x86_64.AppImage"
mv "$work/deb.deb" "$out/wrensmith_${version}_amd64.deb"
printf '%s\n' "$out/Wrensmith-$version-linux-x86_64.AppImage" "$out/wrensmith_${version}_amd64.deb"
