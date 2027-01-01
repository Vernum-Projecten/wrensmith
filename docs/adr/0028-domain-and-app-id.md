<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0028: wrensmith.eu, and one app id everywhere

Status: accepted, 2026-12-29

## Context

Every system knows an app by a permanent id. macOS ties permissions and settings to it,
Windows the taskbar and notifications, and Linux the menu entry. Changing it later makes
an installed app look like a different one. Such ids are built from a domain name that
the maker owns. The owner registered `wrensmith.eu` on 2026-12-29.

## Decision

1. The project's address is `wrensmith.eu`.
2. The app id is `eu.wrensmith.Wrensmith` on Windows, macOS and Linux. Helper programs add
   a part to it, such as `eu.wrensmith.Wrensmith.Engine`. Test builds use
   `eu.wrensmith.Wrensmith.Dev`, so they stand beside a normal installation.
3. The installed app asks GitHub for updates
   ([ADR 0054](0054-releases-and-updates-the-github-way.md)), and our signature decides whether an
   update is trusted ([ADR 0008](0008-platforms-and-signing.md)).
4. The site needs no account, sets no tracking cookies and counts no visitors without
   asking.

5. GitHub Pages serves the site. The front page is in `site/`, and mdBook makes the
   documentation from `docs/`, so every text exists once. Fonts and pictures come from our
   own address.

## Consequences

- The domain has to stay registered as long as people use the app. Someone who takes it
  over could stop updates, but could not make the app install something.
- The name has not been checked in the trademark registers. If it changes, the id and this
  record change before the first public release.
- `wrensmith.com` belongs to someone else, so our texts always write the full address.
