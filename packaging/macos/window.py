# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# How the .dmg looks when it opens. dmgbuild writes this without Finder, so it works in CI:
# https://dmgbuild.readthedocs.io/en/latest/settings.html
import os.path

app = defines["app"]  # noqa: F821
files = [app]
symlinks = {"Applications": "/Applications"}
# No `hide_extensions`: it writes on the app, and that breaks its seal. Finder shows no ending of an app.
# The picture for a Retina screen lies beside it, with @2x in its name.
background = defines["background"]  # noqa: F821
# The height includes the bar with the title.
window_rect = ((200, 200), (660, 428))
icon_locations = {os.path.basename(app): (170, 175), "Applications": (490, 175)}
default_view = "icon-view"
icon_size = 112
text_size = 13
show_toolbar = show_sidebar = show_status_bar = show_tab_view = show_pathbar = False
format = "UDZO"
