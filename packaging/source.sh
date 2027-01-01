#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Puts the source of a release here, in a clone that a workflow made and that is thrown away.
#   source.sh <commit> <version>
# The app comes from that commit, and the scripts that pack it stay as they are. So a newer workflow can make a
# release whose tag has a fault in one of them. Such a tag stays where it is for good.
# A version 0.0.N belongs to a test release, and is written into the source.
set -euo pipefail

commit="${1:?which commit}"
version="${2:?which version}"
[[ -n "${GITHUB_ACTIONS:-}" ]] || { echo "error: it throws away what is here, so only a workflow may start it" >&2; exit 1; }
cd "$(dirname "$0")/.."
now="$(git rev-parse HEAD)"
if [[ "$commit" != "$now" ]]; then
  git fetch --quiet --depth 1 origin "$commit"
  git checkout --quiet --detach "$commit"
  # What a version needs from the system belongs to the app.
  git checkout --quiet "$now" -- packaging scripts .github
  git checkout --quiet "$commit" -- packaging/oldest.json
  echo "the app comes from $commit, and the scripts from $now"
fi
if [[ "$version" = 0.0.* ]]; then
  packaging/version.sh --test "$version"
elif [[ "$(packaging/version.sh)" != "$version" ]]; then
  echo "error: this source is $(packaging/version.sh), and not $version" >&2
  exit 1
fi
echo "this is $version"
