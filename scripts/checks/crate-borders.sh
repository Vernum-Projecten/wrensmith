#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Checks which crate may use what. No specification governs this: our own design.
#   - only the shell, the terminal and wrensmith_ui_* use GPUI, and only through gpui-kit
#   - only the engine, wrensmith_game and wrensmith_loader use Bevy
#   - nothing uses the shell, and only wrensmith_game uses the engine
#   - wrensmith_game is the engine inside a game, so it uses only that, and nothing uses it
#   - only wrensmith_process uses a crate that starts programs. A clippy lint watches the code
#   - wrensmith_place and wrensmith_bsn use none of our crates, wrensmith_project only the first of the
#     two, wrensmith_link only wrensmith_place, and wrensmith_scene only wrensmith_place, wrensmith_bsn and, for
#     saving, wrensmith_project
#   - the engine becomes a part of a game (ADR 0046), so it never uses wrensmith_project outside of its tests
#   - the engine never uses wrensmith_desk, because the app holds the scenes (ADR 0048)
#   - wrensmith_loader goes into the games of other people, so it uses only wrensmith_bsn
#   - only wrensmith_windows calls Windows itself and may have unsafe code. It uses none of our
#     crates, and only wrensmith_process, wrensmith_moment and wrensmith_desktop use it
#   - wrensmith_moment uses only wrensmith_windows of our crates
#   - only tests use wrensmith_test_disks, and it uses none of our crates
#   crate-borders.sh              check the workspace
#   crate-borders.sh --self-test  prove that each broken border is found
# Needs cargo and jq.
set -euo pipefail

# Reads `cargo metadata --no-deps` and prints one line per broken border.
broken() {
  jq -r '
    .packages[] | .name as $crate | .dependencies[] | .name as $uses | .kind as $kind
    | if ($uses | test("^gpui")) and ($uses != "gpui-kit") then
        "\($crate) uses \($uses). Use gpui-kit, which brings the GPUI that belongs to it"
      elif ($uses == "gpui-kit") and ($crate | test("^wrensmith(_terminal|_ui_.+)?$") | not) then
        "\($crate) uses \($uses). Only wrensmith, wrensmith_terminal and wrensmith_ui_* may"
      elif ($uses | test("^bevy(_|$)")) and ($crate | IN("wrensmith_engine", "wrensmith_game", "wrensmith_loader") | not) then
        "\($crate) uses \($uses). Only wrensmith_engine, wrensmith_game and wrensmith_loader may"
      elif ($uses | IN("process-wrap", "command-group", "win32job", "shared_child", "duct", "subprocess",
          "async-process", "portable-pty", "xshell")) and ($crate != "wrensmith_process") then
        "\($crate) uses \($uses). Start programs with wrensmith_process"
      elif ($crate == "wrensmith_game") and ($uses == "wrensmith_engine") then empty
      elif ($crate == "wrensmith_game") and ($uses | test("^wrensmith_")) then
        "\($crate) uses \($uses). It may only use wrensmith_engine"
      elif $uses | IN("wrensmith", "wrensmith_engine", "wrensmith_game") then
        "\($crate) uses \($uses). Nothing may depend on it"
      elif ($uses == "wrensmith_test_disks") and ($kind != "dev") then
        "\($crate) uses \($uses) in the app. Only tests may"
      elif ($crate == "wrensmith_test_disks") and ($uses | test("^wrensmith_")) then
        "\($crate) uses \($uses). The tests of every crate can need it, so it uses none of our crates"
      elif $uses == "wrensmith_test_disks" then empty
      elif ($crate == "wrensmith_place") and ($uses | test("^wrensmith_")) then
        "\($crate) uses \($uses). It stands below all our crates"
      elif ($crate == "wrensmith_project") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_place") then
        "\($crate) uses \($uses). It may only use wrensmith_place"
      elif ($crate | IN("wrensmith_link", "wrensmith_engine")) and ($uses == "wrensmith_project") and ($kind == "dev") then empty
      elif ($crate == "wrensmith_link") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_place") then
        "\($crate) uses \($uses). The app and the engine both need it, so it may only use wrensmith_place"
      elif ($crate == "wrensmith_engine") and ($uses == "wrensmith_project") then
        "\($crate) uses \($uses). It becomes a part of a game (ADR 0046). wrensmith_place has the paths"
      elif ($crate == "wrensmith_bsn") and ($uses | test("^wrensmith_")) then
        "\($crate) uses \($uses). A game loads its scenes with it, so it uses none of our crates"
      elif ($crate == "wrensmith_scene") and ($uses | test("^wrensmith_"))
          and ($uses | IN("wrensmith_place", "wrensmith_project", "wrensmith_bsn") | not) then
        "\($crate) uses \($uses). It may only use wrensmith_place, wrensmith_project and wrensmith_bsn"
      elif ($uses == "wrensmith_desk") and ($crate == "wrensmith_engine") and ($kind != "dev") then
        "\($crate) uses \($uses). The app holds the scenes, and the engine only follows (ADR 0048)"
      elif ($crate == "wrensmith_loader") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_bsn") then
        "\($crate) uses \($uses). It goes into games, so it may only use wrensmith_bsn"
      elif ($uses | IN("windows-sys", "windows", "windows-core", "winapi", "windows-targets")) and ($crate != "wrensmith_windows") then
        "\($crate) uses \($uses). Only wrensmith_windows calls Windows itself (ADR 0044)"
      elif ($uses == "wrensmith_windows") and ($crate | IN("wrensmith_process", "wrensmith_moment", "wrensmith_desktop") | not) then
        "\($crate) uses \($uses). Only wrensmith_process, wrensmith_moment and wrensmith_desktop may"
      elif ($crate == "wrensmith_moment") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_windows") then
        "\($crate) uses \($uses). It only writes days and times, so it may only use wrensmith_windows"
      elif ($crate == "wrensmith_windows") and ($uses | IN("windows-sys", "windows", "windows-core") | not) then
        "\($crate) uses \($uses). It holds calls to Windows and nothing else (ADR 0044)"
      else empty end'
}

# Reads `cargo tree` of the engine and prints the large crate when it comes along through another one, such as through
# `wrensmith_scene` with its feature `saving`.
large_in_games() {
  grep -o '^wrensmith_project ' | sort -u || true
}

# Prints each place below a folder that switches the lint against unsafe code off, and may not.
unsafe_places() {
  grep -rn --include='*.rs' --include='Cargo.toml' 'unsafe_code' "$1" | grep -v "^$1/wrensmith_windows/src/" || true
}

if [[ "${1:-}" = "--self-test" ]]; then
  try() { printf '{"packages":[{"name":"%s","dependencies":[{"name":"%s","kind":"%s"}]}]}' "$1" "$2" "${3:-}" | broken; }
  for pair in "wrensmith gpui" "wrensmith_project gpui-kit" "wrensmith_project gpui-component" \
    "wrensmith bevy" "wrensmith_link bevy_ecs" "wrensmith wrensmith_engine" "wrensmith_mcp wrensmith" "wrensmith_ui_tree wrensmith" \
    "wrensmith_ui_tree gpui" "wrensmith_uikit gpui-kit" "wrensmith_agents process-wrap" "wrensmith_terminal portable-pty" \
    "wrensmith_project wrensmith_link" "wrensmith_place wrensmith_project" "wrensmith_link wrensmith_desktop" "wrensmith_link wrensmith_project" "wrensmith_engine wrensmith_project" "wrensmith_link gpui-kit" \
    "wrensmith_bsn wrensmith_project" "wrensmith_scene wrensmith_link" "wrensmith_scene bevy_scene" \
    "wrensmith_process windows-sys" "wrensmith_process windows-core" "wrensmith_terminal wrensmith_windows" "wrensmith_windows wrensmith_project" \
    "wrensmith_game wrensmith_link" "wrensmith_engine wrensmith_game" "wrensmith_loader wrensmith_scene" "wrensmith_loader wrensmith_link" \
    "wrensmith_windows winsafe" "wrensmith_moment wrensmith_project" "wrensmith_moment gpui-kit" "wrensmith_project wrensmith_test_disks" \
    "wrensmith_test_disks wrensmith_project" "wrensmith_update gpui-updater-core" \
    "wrensmith_update gpui-kit" "wrensmith_engine wrensmith_desk" "wrensmith_desk bevy_ecs" \
    "wrensmith_desk gpui-kit"; do
    read -r crate uses <<< "$pair"
    [[ -n "$(try "$crate" "$uses")" ]] || { echo "self-test: $crate may not use $uses" >&2; exit 1; }
  done
  for pair in "wrensmith gpui-kit" "wrensmith_terminal gpui-kit" "wrensmith_ui_tree gpui-kit" "wrensmith_engine bevy" \
    "wrensmith_engine bevy_remote" "wrensmith wrensmith_project" "wrensmith_process process-wrap" \
    "wrensmith_agents wrensmith_process" "wrensmith_link wrensmith_place" "wrensmith_link wrensmith_project dev" "wrensmith_engine wrensmith_project dev" "wrensmith_scene wrensmith_place" "wrensmith_project wrensmith_place" "wrensmith_engine wrensmith_link" "wrensmith_game wrensmith_engine" "wrensmith_game bevy" \
    "wrensmith_desktop wrensmith_link" "wrensmith_scene wrensmith_project" "wrensmith_scene wrensmith_bsn" \
    "wrensmith_engine wrensmith_scene" "wrensmith_process wrensmith_windows" "wrensmith_windows windows-sys" \
    "wrensmith_moment wrensmith_windows" "wrensmith wrensmith_moment" "wrensmith_desktop wrensmith_windows" \
    "wrensmith_windows windows" "wrensmith_windows windows-core" \
    "wrensmith wrensmith_desk" "wrensmith_desk wrensmith_scene" \
    "wrensmith_loader wrensmith_bsn" "wrensmith_loader bevy" "wrensmith_engine wrensmith_loader" \
    "wrensmith_project wrensmith_test_disks dev" "wrensmith_engine wrensmith_desk dev"; do
    read -r crate uses kind <<< "$pair"
    [[ -z "$(try "$crate" "$uses" "$kind")" ]] || { echo "self-test: $crate may use $uses" >&2; exit 1; }
  done
  [[ -n "$(printf 'wrensmith_engine v1\nwrensmith_scene v1\nwrensmith_project v1 (/a)\n' | large_in_games)" ]] ||
    { echo "self-test: a game may not get wrensmith_project through another crate" >&2; exit 1; }
  [[ -z "$(printf 'wrensmith_engine v1\nwrensmith_scene v1\n' | large_in_games)" ]] ||
    { echo "self-test: a game may get wrensmith_scene" >&2; exit 1; }
  folder="$(mktemp -d)"
  mkdir -p "$folder/wrensmith_windows/src" "$folder/wrensmith/src"
  echo '#[expect(unsafe_code)]' > "$folder/wrensmith_windows/src/lib.rs"
  [[ -z "$(unsafe_places "$folder")" ]] || { echo "self-test: wrensmith_windows may have unsafe code" >&2; exit 1; }
  echo '#[expect(unsafe_code)]' > "$folder/wrensmith/src/lib.rs"
  [[ -n "$(unsafe_places "$folder")" ]] || { echo "self-test: wrensmith may not have unsafe code" >&2; exit 1; }
  find "$folder" -delete
  echo "crate-borders: self-test passed"
  exit 0
fi

found="$(cargo metadata --locked --no-deps --format-version 1 | broken)"
if [[ -n "$found" ]]; then
  echo "$found" >&2
  exit 1
fi
found="$(cargo tree --locked --package wrensmith_engine --edges normal,build --target all --prefix none | large_in_games)"
if [[ -n "$found" ]]; then
  echo "wrensmith_engine gets wrensmith_project through another crate. It becomes a part of a game (ADR 0046)" >&2
  echo "See it with: cargo tree -p wrensmith_engine -e normal -i wrensmith_project" >&2
  exit 1
fi
found="$(unsafe_places crates)"
if [[ -n "$found" ]]; then
  echo "$found" >&2
  echo "Only wrensmith_windows may have unsafe code (ADR 0044)" >&2
  exit 1
fi
echo "crate-borders: every crate stays inside its border"
