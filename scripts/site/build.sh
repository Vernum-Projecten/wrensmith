#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds wrensmith.eu into site/dist: the front page, the documentation under /docs/, and the
# licences of our libraries and fonts under /licences/. Needs mdBook, Cargo and cargo-about. Look at it with: python3 -m http.server --directory site/dist
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
dist="$root/site/dist"
work="$(mktemp -d)"
repo="https://github.com/Vernum-Projecten/wrensmith/blob/main"

# Every document has to be in the table of contents.
missing=0
while IFS= read -r file; do
  name="${file#docs/}"
  if [[ "$name" != "SUMMARY.md" ]] && ! grep -qF "]($name)" "$root/docs/SUMMARY.md"; then
    echo "docs/SUMMARY.md does not name $name" >&2
    missing=1
  fi
done < <(cd "$root" && git ls-files --cached --others --exclude-standard 'docs/*.md')
[[ "$missing" -eq 0 ]] || exit 1

cp -R "$root/docs" "$work/docs"
cp "$root/site/book/book.toml" "$root/site/book/wrensmith.css" "$work/"
# Links that leave the documents go to the file on GitHub.
while IFS= read -r file; do
  # mdBook names the page of a README index.html, and leaves links in the text alone.
  sed -E \
    -e "s#\]\((\.\./)+([A-Z][A-Za-z_-]*(\.md)?)(\#[^)]*)?\)#](${repo}/\2\4)#g" \
    -e "s#\]\((\.\./)+(data/[^)]*)\)#](${repo}/\2)#g" \
    -e "s#\]\(brand\)#](${repo}/docs/design/brand)#g" \
    -e "s#/README\.md(\#[^)]*)?\)#/index.html\1)#g" "$file" > "$file.new"
  mv "$file.new" "$file"
done < <(find "$work/docs" -name '*.md' ! -name SUMMARY.md)

find "$work" -name .DS_Store -delete
mkdir -p "$work/theme" "$dist/img"
cp "$root/docs/design/brand/icon.svg" "$work/theme/favicon.svg"
mdbook build "$work" --dest-dir "$dist/docs"
cp "$root/site/index.html" "$root/site/404.html" "$root/site/style.css" "$dist/"
cp -R "$root/site/fonts" "$dist/"
cp "$root/docs/design/brand/icon.svg" "$root/docs/design/brand/social-preview.jpg" "$dist/img/"
for name in scene several-things review-pictures code scene-2d terrain light-and-sky animation; do
  cp "$root/docs/design/$name.jpg" "$dist/img/"
done
mkdir -p "$dist/licences"
# The app links to this page. It fails for a licence that about.toml does not know.
cargo about generate --workspace --locked --fail \
  --manifest-path "$root/Cargo.toml" --output-file "$dist/licences/index.html" "$root/site/licences.hbs" \
  2> "$work/about.log" || { cat "$work/about.log" >&2; exit 1; }
cat "$work/about.log" >&2
# cargo-about only warns when a text differs from about.toml, and then leaves it out.
if grep -q "specified in clarification" "$work/about.log"; then
  echo "about.toml does not fit a library any more. Read its new licence, and change the checksum." >&2
  exit 1
fi
cp "$root/crates/wrensmith/fonts/"*-LICENSE.txt "$root/site/licences/"*.txt "$dist/licences/"
"$root/scripts/checks/notices.py" --write "$dist/licences/notices.txt"
echo "built: $dist"
