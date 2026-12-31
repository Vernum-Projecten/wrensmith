#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs packages of Ubuntu in a job, also when its servers are slow.
#   packages.sh read "<list>..."                print the packages of these lists
#   packages.sh install <folder> <package>...   from the mirror in this folder, or else from Ubuntu
#   packages.sh mirror <folder> <package>...    ask Ubuntu, and make the mirror
#   packages.sh --self-test
# The mirror has the signed lists of Ubuntu as they came. So apt checks the signature and the hash of each package every
# time. In its own folder of packages it only compares the size, so keeping that one would lose this.
# https://manpages.ubuntu.com/manpages/resolute/man5/sources.list.5.html
# https://manpages.ubuntu.com/manpages/resolute/man8/apt-secure.8.html
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
# The first one is what the computers of GitHub use. apt changes the server when one is silent, and never when one is slow.
# So the first two get two minutes each, and the last one gets the rest. What is there already stays, and the next one goes
# on from it. All together it is six minutes, because the tests need the time of the job.
servers=("http://azure.archive.ubuntu.com/ubuntu" "https://archive.ubuntu.com/ubuntu" "http://azure.archive.ubuntu.com/ubuntu")
each=120
all=360
# Ubuntu changes its lists nearly each day, and they never end by themselves. So an old mirror has to say so.
old=14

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

# parts_of <folder of a system>   prints which parts it has. Only these two, because the names go into a file for apt, and
# the name of a folder can hold a line that turns the check of the signature off
parts_of() {
  local part found=""
  for part in main universe; do
    if [[ -d "$1/$part" ]]; then found="$found $part"; fi
  done
  printf '%s\n' "${found# }"
}

# in_time <command>...   until the time of this server is over
in_time() {
  local left=$((until - SECONDS))
  ((left > 0)) || return 1
  sudo timeout -k 10 "$left" "$@"
}

# say_date <folder>   how old the lists are
say_date() {
  local date days
  date="$(sed -n 's/^Date: //p' "$1/dists/$system-security/InRelease" | head -1)"
  days=$((($(date +%s) - $(date -d "$date" +%s)) / 86400))
  echo "The lists of Ubuntu are of $date"
  ((days <= old)) || echo "::warning::The packages of Ubuntu are $days days old. Look at why the workflow Packages of Ubuntu fails"
}

# from_folder <folder> <package>...
from_folder() {
  local folder="$1"
  shift
  [[ -d "$folder/dists/$system" ]] || return 1
  parts="$(parts_of "$folder/dists/$system")"
  # Its own empty folder, because apt would not look at the hash of a package that a download left.
  use "file:$folder" "$work/none"
  options+=(-o Acquire::By-Hash=no)
  [[ -z "${only_look:-}" ]] || options+=(--download-only)
  sudo apt-get "${options[@]}" update && sudo apt-get "${options[@]}" install "$@" && say_date "$folder"
}

# fetch <uri> <package>...   everything that is not on this computer yet
fetch() {
  local uri="$1"
  shift
  # The list of universe has 20 MB, and few of our packages are in there.
  for parts in main "main universe"; do
    use "$uri" "$work/packages"
    in_time apt-get "${options[@]}" update || return 1
    # From an empty folder, because this names only what is missing.
    if sudo apt-get "${options[@]}" -o "Dir::Cache::Archives=$work/none" --print-uris -qq install "$@" \
      | cat > "$work/uris"; then break; fi
    [[ "$parts" = main ]] || fail "Ubuntu has no such packages together: $*"
  done
  in_time apt-get "${options[@]}" --download-only install "$@"
}

# keep <new folder>   makes the mirror
keep() {
  local folder="$1" file place uri package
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

# ask <new folder> <package>...   asks one server after the other, and makes the mirror
ask() {
  local folder="$1" server number=0 end=$((SECONDS + all))
  shift
  for server in "${servers[@]}"; do
    number=$((number + 1)) until=$((SECONDS + each))
    if ((number == ${#servers[@]} || until > end)); then until="$end"; fi
    if fetch "$server" "$@"; then keep "$folder"; return; fi
    echo "::warning::$server did not give everything in time"
  done
  fail "The servers of Ubuntu are too slow or away: $((all / 60)) minutes were not enough. This has nothing to do with your" \
    "change. Look at https://status.canonical.com, and run this job again later"
}

begin() {
  system="$(sed -n 's/^VERSION_CODENAME=//p' /etc/os-release)"
  work="$(mktemp -d /var/tmp/ubuntu-XXXXXX)"
  chmod a+rx "$work"
  mkdir -p "$work/none/partial"
}

install() {
  local folder="$1"
  shift
  begin
  if from_folder "$folder" "$@"; then return; fi
  ask "$work/mirror" "$@"
  # The same way as from the night, so that it is checked in the same way.
  from_folder "$work/mirror" "$@" || fail "apt does not take what it fetched"
}

mirror() {
  begin
  [[ ! -e "$1" ]] || fail "$1 is there already"
  ask "$@"
  # apt reads every package and installs none, before anybody takes this mirror for the old one.
  only_look=yes from_folder "$@" || fail "apt does not take the new mirror"
}

self_test() {
  local name work
  [[ "$(place_of /x/lists/_var_tmp_dists_resolute_InRelease)" = dists/resolute/InRelease ]] || fail "the place of InRelease"
  [[ "$(place_of a.ubuntu.com_ubuntu_dists_resolute-updates_main_binary-amd64v3_Packages.xz)" \
    = dists/resolute-updates/main/binary-amd64v3/Packages.xz ]] || fail "the place of a list"
  [[ "$(path_of "'https://a.ubuntu.com/ubuntu/pool/main/f/fonts/fonts_1.0%2brepack1-1_all.deb'")" \
    = pool/main/f/fonts/fonts_1.0+repack1-1_all.deb ]] || fail "the path of a package"
  if place_of lock > /dev/null; then fail "a file that is no list has a place"; fi
  for name in "$here"/lists/*; do (read_lists "$(basename "$name")") > /dev/null; done
  if (read_lists ../action.yml) > /dev/null 2>&1; then fail "it reads a file elsewhere"; fi
  work="$(mktemp -d)"
  mkdir "$work/main" "$work/universe" "$work/main
Trusted: yes" "$work/by-hash"
  [[ "$(parts_of "$work")" = "main universe" ]] || fail "it takes a part that Ubuntu does not have"
  if (read_lists nothing) > /dev/null 2>&1; then fail "it reads a list that is not there"; fi
  echo "packages.sh: self-test passed"
}

case "${1:-}" in
  read) read_lists "${2:?which lists}" ;;
  install) shift; install "${1:?which folder}" "${@:2}" ;;
  mirror) shift; mirror "${1:?which folder}" "${@:2}" ;;
  --self-test) self_test ;;
  *) echo "usage: packages.sh read | install | mirror | --self-test" >&2; exit 2 ;;
esac
