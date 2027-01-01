#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Finds the installed app in the launcher of GNOME, starts it there with the keys, and asks GNOME whose window it is.
#   desktop.sh <new folder for the pictures>
# It needs the list "gnome" of .github/actions/ubuntu-packages and a driver for Vulkan. GNOME runs without a screen, and with
# --unsafe-mode it runs what anybody on its bus asks for, so the bus is a new one and only a workflow may start this.
# https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/main/js/ui/shellDBus.js
set -euo pipefail

[[ -n "${GITHUB_ACTIONS:-}" ]] || { echo "error: only a workflow may start it" >&2; exit 1; }
if [[ -z "${DESKTOP_INSIDE:-}" ]]; then
  mkdir "$1"
  XDG_RUNTIME_DIR="$(mktemp -d)"
  export XDG_RUNTIME_DIR DESKTOP_INSIDE=1 XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=ubuntu:GNOME GNOME_SHELL_SESSION_MODE=ubuntu
  unset DISPLAY WAYLAND_DISPLAY
  exec dbus-run-session -- "$0" "$(cd "$1" && pwd)"
fi
pictures="$1"
id=eu.wrensmith.Wrensmith
logo="/usr/share/icons/hicolor/scalable/apps/$id.svg"

ask() { # <code>   prints (true, 'the answer as JSON'), and fails when the code did
  local said
  said="$(gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval "$1" 2>&1)" || return 1
  printf '%s\n' "$said"
  [[ "$said" = "(true, "* ]]
}
# Only a person looks at them, so one that fails says nothing about the app.
picture() {
  gdbus call --session --dest org.gnome.Shell.Screenshot --object-path /org/gnome/Shell/Screenshot \
    --method org.gnome.Shell.Screenshot.Screenshot false false "$pictures/desktop-$1.png" > /dev/null || echo "there is no picture \"$1\""
}
fail() { picture failed; echo "error: $*" >&2; exit 1; }
wait_for() { # <what> <code> <text in the answer>
  for _ in $(seq 60); do
    if [[ "$(ask "$2" || true)" = *"$3"* ]]; then return; fi
    sleep 1
  done
  fail "$1 did not come. GNOME says: $(ask "$2" || true)"
}
key() { ask "global.hand.notify_keyval(GLib.get_monotonic_time(), $1, $2); 1" > /dev/null || fail "GNOME takes no key"; }
press() { key "$1" 1; key "$1" 0; }

gsettings set org.gnome.shell welcome-dialog-last-shown-version 999
gnome-shell --headless --unsafe-mode --virtual-monitor 1600x1000 > "$pictures/gnome.log" 2>&1 &
trap 'kill %1 2> /dev/null && wait %1 || true' EXIT
wait_for "the desktop" "Main.layoutManager._startingUp" "'false'"
ask "[Config.PACKAGE_VERSION, Main.sessionMode.currentMode]"
ask "global.hand = imports.gi.Clutter.get_default_backend().get_default_seat()
  .create_virtual_device(imports.gi.Clutter.InputDeviceType.KEYBOARD_DEVICE); 1" > /dev/null || fail "there is no keyboard"

# It loads the logo too, because the index of the icons can still name a file that is gone.
found="$(ask "(one => one.load_icon() && one.get_filename())(new imports.gi.St.IconTheme().lookup_icon('$id', 96, 0))")" \
  || fail "GNOME cannot load the logo: $found"
[[ "$found" = *"$logo"* ]] || fail "GNOME takes another logo: $found"

super=0xffeb enter=0xff0d
# GNOME 50 begins with the overview, and GNOME 46 with the desktop.
[[ "$(ask "Main.overview.visible")" = *"'true'"* ]] || press "$super"
wait_for "the overview" "Main.overview.visible && !Main.overview.animationInProgress" "'true'"
for letter in w r e n s m i t h; do press "0x$(printf %02x "'$letter")"; done
wait_for "Wrensmith in the launcher" "Main.overview.searchEntry.text + ' ' + Main.overview.searchController._searchResults._defaultResult?.id" \
  "wrensmith $id.desktop"
sleep 1
picture launcher
press "$enter"
# The app id of each window, and the app under which GNOME shows it. Without a match it makes one up, such as "window:1".
wait_for "the window of $id" "global.get_window_actors().map(({meta_window: one}) =>
  [one.get_wm_class(), imports.gi.Shell.WindowTracker.get_default().get_window_app(one)?.get_id()])" "[\"$id\",\"$id.desktop\"]"
sleep 5
picture window
echo "the launcher of GNOME shows the logo and starts the app, and the window belongs to it"
