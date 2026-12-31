#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs packages of Ubuntu in a job, also when its servers are slow.
#   packages.sh read "<list>..."                print the packages of these lists
#   packages.sh install <folder> <package>...   from the folder, or else from Ubuntu, and then the folder has them
#   packages.sh --self-test
# The folder is a small mirror of Ubuntu, with its signed lists as they came. So apt checks the signature and the hash of
# each package every time. In its own folder of packages it only compares the size, so keeping that one would lose this.
# https://manpages.ubuntu.com/manpages/resolute/man5/sources.list.5.html
# https://manpages.ubuntu.com/manpages/resolute/man8/apt-secure.8.html
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
# The first one is what the computers of GitHub use. apt changes the server when one is silent, and never when one is slow,
# so each gets a time limit. What is there already stays, and the next one goes on from it.
servers=("120 http://azure.archive.ubuntu.com/ubuntu" "120 https://archive.ubuntu.com/ubuntu" "300 http://azure.archive.ubuntu.com/ubuntu")

fail() { echo "::error::$*" >&2; exit 1; }

# read_lists "<list>..."
read_lists() {
  local name found
  for name in $1; do
    [[ "$name" =~ ^[a-z]+$ && -f "$here/lists/$name" ]] || fail "there is no list $name"
    found="$(sed -e 's/#.*//' -e 's/[[:space:]]*$//' -e '/^$/d' "$here/lists/$name")"
    [[ -n "$found" ]] || fail "the list $name is empty"
    ! grep -qvE '^[a-z0-9][a-z0-9.+-]+$' <<< "$found" || fail "the list $name has something that is no package"
    printf '%s\n' "$found"
  done | sort -u
}

# place_of <file in the lists of apt>   prints its path in a mirror, such as dists/resolute/InRelease
place_of() {
  local rest="${1##*/}"
  [[ "$rest" = *_dists_* ]] || return 1
  rest="${rest#*_dists_}"
  printf 'dists/%s\n' "${rest//_//}"
}

# path_of <address of a package>   prints its path in a mirror. apt gives it in quotes, and with %2b for a plus
path_of() {
  local path="${1#\'}"
  path="${path%\'}"
  path="${path//%/\\x}"
  printf 'pool/%b\n' "${path#*/pool/}"
}

# use <uri> <folder for packages>   makes apt read only this one, and nothing that the computer knew before
use() {
  lists="$(mktemp -d "$work/lists-XXXXXX")"
  chmod a+rx "$lists"
  mkdir -p "$lists/partial" "$2/partial"
  cat > "$lists.sources" <<END
Types: deb
URIs: $1
Suites: $system $system-updates $system-security
Components: $parts
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
END
  # The lists stay as they came. Unpacked or packed again, the signature does not cover them.
  # https://github.com/Debian/apt/blob/main/doc/acquire-additional-files.md
  local kind=Acquire::IndexTargets::deb::Packages
  options=(-y -o "Dir::Etc::sourcelist=$lists.sources" -o Dir::Etc::sourceparts=/dev/null
    -o "Dir::State::lists=$lists" -o "Dir::Cache::Archives=$2" -o Dir::Cache::pkgcache= -o Dir::Cache::srcpkgcache=
    -o "$kind::CompressionTypes=xz" -o "$kind::KeepCompressed=true" -o "$kind::KeepCompressedAs=xz"
    -o Acquire::Languages=none -o Acquire::IndexTargets::deb::CNF::DefaultEnabled=false
    -o APT::Update::Error-Mode=any -o APT::Install-Recommends=false)
}

# from_folder <folder> <package>...
from_folder() {
  local folder="$1"
  shift
  [[ -d "$folder/dists/$system" ]] || return 1
  parts="$(cd "$folder/dists/$system" && printf '%s ' */)"
  parts="${parts//\//}"
  # Its own empty folder, because apt would not look at the hash of a package that a download left.
  use "file:$folder" "$work/none"
  options+=(-o Acquire::By-Hash=no)
  sudo apt-get "${options[@]}" update && sudo apt-get "${options[@]}" install "$@"
}

# fetch <seconds> <uri> <package>...   everything that is not on this computer yet
fetch() {
  local seconds="$1" uri="$2"
  shift 2
  # The list of universe has 20 MB, and few of our packages are in there.
  for parts in main "main universe"; do
    use "$uri" "$work/packages"
    sudo timeout -k 10 60 apt-get "${options[@]}" update || return 1
    # From an empty folder, because this names only what is missing.
    if sudo apt-get "${options[@]}" -o "Dir::Cache::Archives=$work/none" --print-uris -qq install "$@" \
      | cat > "$work/uris"; then break; fi
    [[ "$parts" = main ]] || fail "Ubuntu has no such packages together: $*"
  done
  sudo timeout -k 10 "$seconds" apt-get "${options[@]}" --download-only install "$@"
}

# keep <folder>   makes the mirror
keep() {
  local folder="$1" file place uri package
  [[ ! -e "$folder" ]] || mv "$folder" "$work/old"
  for file in "$lists"/*_InRelease "$lists"/*_Packages.xz; do
    place="$folder/$(place_of "$file")"
    mkdir -p "$(dirname "$place")"
    cp "$file" "$place"
  done
  while read -r uri package _; do
    place="$folder/$(path_of "$uri")"
    mkdir -p "$(dirname "$place")"
    cp "$work/packages/$package" "$place"
  done < "$work/uris"
  chmod -R a+rX "$folder"
}

install() {
  local folder="$1" server
  shift
  system="$(sed -n 's/^VERSION_CODENAME=//p' /etc/os-release)"
  work="$(mktemp -d /var/tmp/ubuntu-XXXXXX)"
  chmod a+rx "$work"
  mkdir -p "$work/none/partial"
  if from_folder "$folder" "$@"; then return; fi
  for server in "${servers[@]}"; do
    if fetch "${server% *}" "${server#* }" "$@"; then
      keep "$folder"
      from_folder "$folder" "$@" || fail "apt does not take what it fetched"
      echo "fetched=true" >> "${GITHUB_OUTPUT:-/dev/null}"
      return
    fi
    echo "::warning::${server#* } did not give everything in time"
  done
  fail "The servers of Ubuntu are too slow or away. This has nothing to do with your change. Look at" \
    "https://status.canonical.com, and run this job again later"
}

self_test() {
  local name
  [[ "$(place_of /x/lists/_var_tmp_dists_resolute_InRelease)" = dists/resolute/InRelease ]] || fail "the place of InRelease"
  [[ "$(place_of a.ubuntu.com_ubuntu_dists_resolute-updates_main_binary-amd64v3_Packages.xz)" \
    = dists/resolute-updates/main/binary-amd64v3/Packages.xz ]] || fail "the place of a list"
  [[ "$(path_of "'http://a.ubuntu.com/ubuntu/pool/main/f/fonts/fonts_1.0%2brepack1-1_all.deb'")" \
    = pool/main/f/fonts/fonts_1.0+repack1-1_all.deb ]] || fail "the path of a package"
  if place_of lock > /dev/null; then fail "a file that is no list has a place"; fi
  for name in "$here"/lists/*; do (read_lists "$(basename "$name")") > /dev/null; done
  if (read_lists ../action.yml) > /dev/null 2>&1; then fail "it reads a file elsewhere"; fi
  if (read_lists nothing) > /dev/null 2>&1; then fail "it reads a list that is not there"; fi
  echo "packages.sh: self-test passed"
}

case "${1:-}" in
  read) read_lists "${2:?which lists}" ;;
  install) shift; install "${1:?which folder}" "${@:2}" ;;
  --self-test) self_test ;;
  *) echo "usage: packages.sh read | install | --self-test" >&2; exit 2 ;;
esac
