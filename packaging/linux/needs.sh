#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs what a game of Bevy needs to build on Ubuntu. The app asks a person to install these before the first game.
set -euo pipefail

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-x11-0 libwayland-dev libxkbcommon-dev
