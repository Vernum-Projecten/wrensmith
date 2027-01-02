#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Finds what our engine makes a game build twice (ADR 0046). The app builds a game with the engine in it, and a person
# who types `cargo run` builds it without. Cargo takes a crate from the first build for the second one only when both ask
# for the same features of it, and nearly all of a game stands on a few crates.
#   built-twice.sh              ask for a new game, on the three systems, with the versions in built-twice.lock
#   built-twice.sh --newest     ask with the newest versions, which a new game gets. This can turn red by itself
#   built-twice.sh --update     write built-twice.lock again, with the newest versions
#   built-twice.sh --self-test  prove that a crate with another feature is found
# It builds nothing: https://doc.rust-lang.org/cargo/reference/unstable.html#unit-graph
# Needs cargo and jq.
set -euo pipefail

# These features are known, and ADR 0046 has the price: on Windows, `cap-std`, the pipes and `winapi-util`, with which
# `wrensmith_place` tells files apart, need what Bevy does not ask for.
# `libc` is for the script that builds `libproc`, and no part of Bevy stands on it there. The loader gets the components
# that the view shows. Any other feature of the same crates is a new cause.
KNOWN='{
  "a-game": ["wrensmith"],
  "libc": [],
  "windows-sys": [
    "Wdk", "Wdk_Foundation", "Wdk_Storage", "Wdk_Storage_FileSystem",
    "Win32_Networking", "Win32_Networking_WinSock", "Win32_Security_Authorization", "Win32_Storage",
    "Win32_Storage_FileSystem", "Win32_System_Console", "Win32_System_IO", "Win32_System_Ioctl", "Win32_System_Kernel",
    "Win32_System_LibraryLoader", "Win32_System_Memory", "Win32_System_Performance", "Win32_System_Pipes",
    "Win32_System_SystemInformation", "Win32_System_SystemServices", "Win32_System_WindowsProgramming"
  ],
  "wrensmith_loader": [
    "bevy_camera", "bevy_camera_controller", "bevy_core_pipeline", "bevy_light", "bevy_pbr", "bevy_post_process",
    "bevy_text", "free_camera", "pan_camera", "pan_orbit_camera", "pan_orbit_gizmo"
  ]
}'

# Fails when a graph lacks what every one of them has, because then there is nothing to compare.
#   whole <file> <crate>...
whole() {
  local file="$1" crate
  shift
  for crate in "$@"; do
    jq -e --arg crate "$crate" 'any(.units[].pkg_id; test("[/#]\($crate)[#@]"))' "$file" > /dev/null ||
      { echo "built-twice: $crate is missing in what Cargo would build" >&2; return 1; }
  done
}

# Reads two graphs and prints each crate that the second one asks for with other features, apart from those we know.
# What is only in the second graph is new, and not built twice.
twice() {
  jq -n -r --slurpfile game "$1" --slurpfile view "$2" --argjson known "$KNOWN" '
    def wanted: [.units[] | {
        crate: (.pkg_id | split("#")[-1] | split("@")[0]), whole: .pkg_id,
        for: (if .platform then "the game" else "this computer" end), features: (.features | sort)
      } | .crate = (if (.crate | test("^[0-9]")) then (.whole | split("#")[0] | split("/")[-1]) else .crate end)]
      | group_by([.whole, .for]);
    ($game[0] | wanted | map({key: (.[0] | "\(.whole) \(.for)"), value: map(.features)}) | from_entries) as $first
    | $view[0] | wanted[][] | . as $it
    | $first["\(.whole) \(.for)"] | select(. != null and (any(. == $it.features) | not))
    | (map($it.features - .) | min_by(length)) as $more
    | ($more - ($known[$it.crate] // [])) as $new
    | select(($known | has($it.crate) | not) or $new != [])
    | "\($it.whole | split("/")[-1]) is built twice for \($it.for), because of " +
      (if $more == [] then "fewer features" else ($new | join(", ")) end)
  ' | sort -u
}

if [[ "${1:-}" = "--self-test" ]]; then
  folder="$(mktemp -d)"
  unit() { printf '{"pkg_id":"registry+https://crates.io#%s@1.0.0","platform":"x","features":%s}' "$1" "$2"; }
  printf '{"units":[%s,%s]}' "$(unit alike '["std"]')" "$(unit windows-sys '[]')" > "$folder/game"
  printf '{"units":[%s,%s,%s]}' "$(unit alike '["std"]')" "$(unit windows-sys '["Win32_System_Pipes"]')" "$(unit new '[]')" > "$folder/view"
  [[ -z "$(twice "$folder/game" "$folder/view")" ]] || { echo "self-test: nothing here is built twice" >&2; exit 1; }
  printf '{"units":[%s]}' "$(unit alike '["debug","std"]')" > "$folder/view"
  found="$(twice "$folder/game" "$folder/view")"
  [[ "$found" = *"alike@1.0.0 is built twice for the game, because of debug" ]] || { echo "self-test: $found" >&2; exit 1; }
  printf '{"units":[%s]}' "$(unit windows-sys '["Win32_System_Pipes","net"]')" > "$folder/view"
  found="$(twice "$folder/game" "$folder/view")"
  [[ "$found" = *"windows-sys@1.0.0 is built twice for the game, because of net" ]] || { echo "self-test: $found" >&2; exit 1; }
  whole "$folder/game" alike windows-sys || { echo "self-test: both are there" >&2; exit 1; }
  if whole "$folder/game" alike other 2> /dev/null; then echo "self-test: one is missing" >&2; exit 1; fi
  echo '{"units":[]}' > "$folder/game"
  if whole "$folder/game" alike 2> /dev/null; then echo "self-test: an empty answer says nothing" >&2; exit 1; fi
  find "$folder" -delete
  echo "built-twice: self-test passed"
  exit 0
fi

here="$(cd "$(dirname "$0")/../.." && pwd)"
versions="$here/scripts/checks/built-twice.lock"
case "${1:-}" in
  # Cargo changes only what it has to, such as the version of our own crates after a release.
  "") lock="$versions" ;;
  # What we have too stays at our version, because a game gets the same Bevy.
  --newest | --update) lock="$here/Cargo.lock" ;;
  *) echo "usage: built-twice.sh [--newest | --update | --self-test]" >&2; exit 1 ;;
esac
folder="$(mktemp -d)"
trap 'find "$folder" -delete' EXIT
mkdir -p "$folder/game/src"
echo 'fn main() {}' > "$folder/game/src/main.rs"
touch "$folder/game/src/lib.rs"
cp "$here/rust-toolchain.toml" "$folder/game/"
cp "$lock" "$folder/game/Cargo.lock"
bevy="$(sed -n 's/^bevy = { version = "=*\([0-9.]*\)".*/\1/p' "$here/Cargo.toml")"
library="wrensmith_game = { path = \"$here/crates/wrensmith_game\", optional = true }"
# A new game as the app makes it, with our library behind a feature.
sed -e 's/{{name}}/a-game/; s/{{crate}}/a_game/; s/{{title in TOML}}/"A game"/' -e "s/{{bevy}}/$bevy/" \
  -e '/^rust-version/d' -e "s#{{loader}}#{ path = \"$here/crates/wrensmith_loader\" }\\
$library#" -e 's|^\[features\]$|[features]\
wrensmith = ["dep:wrensmith_game", "wrensmith_game/bevy_audio"]|' \
  "$here/crates/wrensmith_project/templates/every/Cargo.toml.template" > "$folder/game/Cargo.toml"

if [[ "${1:-}" = "--update" ]]; then
  (cd "$folder/game" && cargo metadata --format-version 1 > /dev/null)
  cp "$folder/game/Cargo.lock" "$versions"
  echo "built-twice: wrote the newest versions"
  exit 0
fi

graph() {
  (cd "$folder/game" && RUSTC_BOOTSTRAP=1 cargo build --unit-graph -Z unstable-options --target "$1" --features "$2")
}

failed=0
for target in x86_64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc; do
  graph "$target" dev > "$folder/one"
  graph "$target" dev,wrensmith > "$folder/two"
  whole "$folder/one" bevy_ecs wrensmith_loader
  whole "$folder/two" bevy_ecs wrensmith_loader wrensmith_engine
  found="$(twice "$folder/one" "$folder/two")"
  if [[ -n "$found" ]]; then
    printf '%s:\n%s\n' "$target" "$found" >&2
    failed=1
  fi
done
if [[ $failed = 1 ]]; then
  echo "built-twice: the engine asks for more than a game has. Put it behind its feature \`own\`, or ask for less" >&2
  exit 1
fi
echo "built-twice: a game with our engine builds nothing twice that we do not know"
