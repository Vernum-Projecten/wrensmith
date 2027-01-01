#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Checks which crate may use what. No specification governs this: our own design.
#   - only the shell, the terminal and wrensmith_ui_* use GPUI, and only through gpui-kit
#   - only the engine and wrensmith_loader use Bevy
#   - nothing uses the shell or the engine
#   - only wrensmith_process uses a crate that starts programs. A clippy lint watches the code
#   - wrensmith_place and wrensmith_bsn use none of our crates, wrensmith_project only the first of the
#     two, wrensmith_link only wrensmith_project, and wrensmith_scene only wrensmith_project and wrensmith_bsn
#   - the engine never uses wrensmith_desk, because the app holds the scenes (ADR 0048). Its code names
#     nothing of wrensmith_scene that keeps undo, reads a scene from its file or writes one. Its tests may
#   - wrensmith_loader goes into the games of other people, so it uses only wrensmith_bsn
#   - only wrensmith_windows calls Windows itself and may have unsafe code. It uses none of our
#     crates, and only wrensmith_process and wrensmith_moment use it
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
      elif ($uses | test("^bevy(_|$)")) and ($crate | IN("wrensmith_engine", "wrensmith_loader") | not) then
        "\($crate) uses \($uses). Only wrensmith_engine and wrensmith_loader may"
      elif ($uses | IN("process-wrap", "command-group", "win32job", "shared_child", "duct", "subprocess",
          "async-process", "portable-pty", "xshell")) and ($crate != "wrensmith_process") then
        "\($crate) uses \($uses). Start programs with wrensmith_process"
      elif $uses | IN("wrensmith", "wrensmith_engine") then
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
      elif ($crate == "wrensmith_link") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_project") then
        "\($crate) uses \($uses). The app and the engine both need it, so it may only use wrensmith_project"
      elif ($crate == "wrensmith_bsn") and ($uses | test("^wrensmith_")) then
        "\($crate) uses \($uses). A game loads its scenes with it, so it uses none of our crates"
      elif ($crate == "wrensmith_scene") and ($uses | test("^wrensmith_"))
          and ($uses | IN("wrensmith_project", "wrensmith_bsn") | not) then
        "\($crate) uses \($uses). It may only use wrensmith_project and wrensmith_bsn"
      elif ($uses == "wrensmith_desk") and ($crate == "wrensmith_engine") and ($kind != "dev") then
        "\($crate) uses \($uses). The app holds the scenes, and the engine only follows (ADR 0048)"
      elif ($crate == "wrensmith_loader") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_bsn") then
        "\($crate) uses \($uses). It goes into games, so it may only use wrensmith_bsn"
      elif ($uses | IN("windows-sys", "windows", "winapi", "windows-targets")) and ($crate != "wrensmith_windows") then
        "\($crate) uses \($uses). Only wrensmith_windows calls Windows itself (ADR 0044)"
      elif ($uses == "wrensmith_windows") and ($crate | IN("wrensmith_process", "wrensmith_moment") | not) then
        "\($crate) uses \($uses). Only wrensmith_process and wrensmith_moment may"
      elif ($crate == "wrensmith_moment") and ($uses | test("^wrensmith_")) and ($uses != "wrensmith_windows") then
        "\($crate) uses \($uses). It only writes days and times, so it may only use wrensmith_windows"
      elif ($crate == "wrensmith_windows") and ($uses != "windows-sys") then
        "\($crate) uses \($uses). It holds calls to Windows and nothing else (ADR 0044)"
      else empty end'
}

# Prints each place below a folder that switches the lint against unsafe code off, and may not.
unsafe_places() {
  grep -rn --include='*.rs' --include='Cargo.toml' 'unsafe_code' "$1" | grep -v "^$1/wrensmith_windows/src/" || true
}

# Prints each line of the engine that keeps, reads or writes a scene. What has the list of undo is `OpenScene`, and
# each edit, save and look at a file goes through it. Tests play the app, so they may: files and folders of tests, the
# two rooms for them, and what stands behind `#[cfg(test)]` at the end of a file.
held_scenes() {
  find "$1" -name '*.rs' ! -name 'tests.rs' ! -path '*/tests/*' ! -path '*/tools/table/*' ! -path "$1/desk.rs" -exec awk '
    FNR == 1 { in_test = 0; last = "" }
    last == "#[cfg(test)]" && /^mod [a-z_]+ \{/ { in_test = 1 }
    { last = $0 }
    !in_test && /(^|[^A-Za-z_])(OpenScene|save_in_project)([^A-Za-z_]|$)|wrensmith_scene::file/ {
      print FILENAME ":" FNR ": " $0
    }' {} +
}

if [[ "${1:-}" = "--self-test" ]]; then
  try() { printf '{"packages":[{"name":"%s","dependencies":[{"name":"%s","kind":"%s"}]}]}' "$1" "$2" "${3:-}" | broken; }
  for pair in "wrensmith gpui" "wrensmith_project gpui-kit" "wrensmith_project gpui-component" \
    "wrensmith bevy" "wrensmith_link bevy_ecs" "wrensmith wrensmith_engine" "wrensmith_mcp wrensmith" "wrensmith_ui_tree wrensmith" \
    "wrensmith_ui_tree gpui" "wrensmith_uikit gpui-kit" "wrensmith_agents process-wrap" "wrensmith_terminal portable-pty" \
    "wrensmith_project wrensmith_link" "wrensmith_place wrensmith_project" "wrensmith_link wrensmith_desktop" "wrensmith_link gpui-kit" \
    "wrensmith_bsn wrensmith_project" "wrensmith_scene wrensmith_link" "wrensmith_scene bevy_scene" \
    "wrensmith_process windows-sys" "wrensmith_terminal wrensmith_windows" "wrensmith_windows wrensmith_project" \
    "wrensmith_loader wrensmith_scene" "wrensmith_loader wrensmith_link" \
    "wrensmith_windows winsafe" "wrensmith_moment wrensmith_project" "wrensmith_moment gpui-kit" "wrensmith_project wrensmith_test_disks" \
    "wrensmith_test_disks wrensmith_project" "wrensmith_update gpui-updater-core" \
    "wrensmith_update gpui-kit" "wrensmith_engine wrensmith_desk" "wrensmith_desk bevy_ecs" \
    "wrensmith_desk gpui-kit"; do
    read -r crate uses <<< "$pair"
    [[ -n "$(try "$crate" "$uses")" ]] || { echo "self-test: $crate may not use $uses" >&2; exit 1; }
  done
  for pair in "wrensmith gpui-kit" "wrensmith_terminal gpui-kit" "wrensmith_ui_tree gpui-kit" "wrensmith_engine bevy" \
    "wrensmith_engine bevy_remote" "wrensmith wrensmith_project" "wrensmith_process process-wrap" \
    "wrensmith_agents wrensmith_process" "wrensmith_link wrensmith_project" "wrensmith_project wrensmith_place" "wrensmith_engine wrensmith_link" \
    "wrensmith_desktop wrensmith_link" "wrensmith_scene wrensmith_project" "wrensmith_scene wrensmith_bsn" \
    "wrensmith_engine wrensmith_scene" "wrensmith_process wrensmith_windows" "wrensmith_windows windows-sys" \
    "wrensmith_moment wrensmith_windows" "wrensmith wrensmith_moment" \
    "wrensmith wrensmith_desk" "wrensmith_desk wrensmith_scene" \
    "wrensmith_loader wrensmith_bsn" "wrensmith_loader bevy" "wrensmith_engine wrensmith_loader" \
    "wrensmith_project wrensmith_test_disks dev" "wrensmith_engine wrensmith_desk dev"; do
    read -r crate uses kind <<< "$pair"
    [[ -z "$(try "$crate" "$uses" "$kind")" ]] || { echo "self-test: $crate may use $uses" >&2; exit 1; }
  done
  folder="$(mktemp -d)"
  mkdir -p "$folder/wrensmith_windows/src" "$folder/wrensmith/src"
  echo '#[expect(unsafe_code)]' > "$folder/wrensmith_windows/src/lib.rs"
  [[ -z "$(unsafe_places "$folder")" ]] || { echo "self-test: wrensmith_windows may have unsafe code" >&2; exit 1; }
  echo '#[expect(unsafe_code)]' > "$folder/wrensmith/src/lib.rs"
  [[ -n "$(unsafe_places "$folder")" ]] || { echo "self-test: wrensmith may not have unsafe code" >&2; exit 1; }
  engine="$folder/engine"
  mkdir -p "$engine/scene/tests"
  printf '%s\n' 'use wrensmith_scene::{Document, Handover};' '#[cfg(test)]' 'mod tests {' '    use wrensmith_scene::OpenScene;' '}' \
    > "$engine/scene/copy.rs"
  echo 'use wrensmith_scene::OpenScene;' > "$engine/scene/tests/mod.rs"
  [[ -z "$(held_scenes "$engine")" ]] || { echo "self-test: a test of the engine may hold a scene" >&2; exit 1; }
  for line in 'use wrensmith_scene::{Document, OpenScene};' 'use wrensmith_scene::file::read;' \
    'let scene = wrensmith_scene::OpenScene::from_file(text)?;' 'use wrensmith_project::save_in_project;'; do
    echo "$line" > "$engine/scene/open.rs"
    [[ -n "$(held_scenes "$engine")" ]] || { echo "self-test: the engine may not have $line" >&2; exit 1; }
  done
  find "$folder" -delete
  echo "crate-borders: self-test passed"
  exit 0
fi

found="$(cargo metadata --locked --no-deps --format-version 1 | broken)"
if [[ -n "$found" ]]; then
  echo "$found" >&2
  exit 1
fi
found="$(unsafe_places crates)"
if [[ -n "$found" ]]; then
  echo "$found" >&2
  echo "Only wrensmith_windows may have unsafe code (ADR 0044)" >&2
  exit 1
fi
found="$(held_scenes crates/wrensmith_engine/src)"
if [[ -n "$found" ]]; then
  echo "$found" >&2
  echo "The app holds the scenes, their undo and their files. The engine only shows a copy (ADR 0048)" >&2
  exit 1
fi
echo "crate-borders: every crate stays inside its border"
