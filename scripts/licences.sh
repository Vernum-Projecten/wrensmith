#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Writes the licences of all that Wrensmith holds into a new folder: one page, and the texts that it links
# to. The website and every package take this folder as it is, so there is one list.
#   licences.sh <new folder>
# It needs cargo-about, and the internet for texts that a library leaves out of its package.
# https://embarkstudios.github.io/cargo-about/
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir "${1:?usage: licences.sh <new folder>}"
folder="$(cd "$1" && pwd)"
log="$(mktemp)"
# It fails for a licence that about.toml does not know.
cargo about generate --workspace --locked --fail \
  --manifest-path "$root/Cargo.toml" --output-file "$folder/index.html" "$root/site/licences.hbs" \
  2> "$log" || { cat "$log" >&2; exit 1; }
cat "$log" >&2
# cargo-about only warns when a text differs from about.toml, and then leaves it out.
if grep -q "specified in clarification" "$log"; then
  echo "about.toml does not fit a library any more. Read its new licence, and change the checksum." >&2
  exit 1
fi
cp "$root/crates/wrensmith/fonts/"*-LICENSE.txt "$root/site/licences/"*.txt "$folder/"
cp "$root/LICENSE-MIT" "$folder/LICENSE-MIT.txt"
cp "$root/LICENSE-APACHE" "$folder/LICENSE-APACHE.txt"
# Rust makes this page itself, for its own library that is in every program.
cp "$(cd "$root" && rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$folder/rust-library.html"
"$root/scripts/checks/notices.py" --write "$folder/notices.txt"
chmod 644 "$folder"/*
