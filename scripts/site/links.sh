#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Checks that every link inside a built site leads to a file and to a place in it.
#   links.sh <folder>     check a site
#   links.sh --self-test  prove that a broken link is found
# Links to other sites are not opened.
set -euo pipefail

check() {
  local site="$1" bad=0 page link path place target
  while IFS=$'\t' read -r page link; do
    path="${link%%#*}"
    path="${path%%\?*}"
    place=""
    case "$link" in *'#'*) place="${link#*#}" ;; esac
    case "$path" in
      "") target="$page" ;;
      /*) target="$site$path" ;;
      *) target="$(dirname "$page")/$path" ;;
    esac
    [[ -d "$target" ]] && target="${target%/}/index.html"
    if [[ ! -f "$target" ]]; then
      echo "broken: ${page#"$site"/} -> $link" >&2
      bad=1
    elif [[ -n "$place" ]] && ! grep -qF "id=\"$place\"" "$target"; then
      echo "no such place: ${page#"$site"/} -> $link" >&2
      bad=1
    fi
  done < <(
    # print.html and toc.html repeat the other pages.
    find "$site" -name '*.html' ! -name print.html ! -name toc.html -print0 |
      xargs -0 grep -oE '(href|src)="[^"]*"' /dev/null |
      sed -E 's/^([^:]*):(href|src)="(.*)"$/\1	\3/; s/&amp;/\&/g' |
      grep -vE '	(https?:|mailto:|data:|javascript:)' | sort -u
  )
  return "$bad"
}

if [[ "${1:-}" = "--self-test" ]]; then
  folder="$(mktemp -d)"
  printf '<h1 id="top">a</h1><a href="b.html#here">b</a><a href="#top">up</a>' > "$folder/a.html"
  printf '<p id="here">b</p><a href="/a.html">a</a><a href="https://example.invalid/">x</a>' > "$folder/b.html"
  check "$folder" || { echo "self-test: a good site was refused" >&2; exit 1; }
  printf '<a href="gone.html">x</a>' > "$folder/c.html"
  if check "$folder" 2> /dev/null; then echo "self-test: a missing page was not found" >&2; exit 1; fi
  printf '<a href="a.html#nowhere">x</a>' > "$folder/c.html"
  if check "$folder" 2> /dev/null; then echo "self-test: a missing place was not found" >&2; exit 1; fi
  echo "self-test passed"
  exit 0
fi

site="${1:?usage: links.sh <folder> | --self-test}"
check "${site%/}" && echo "every link inside the site works"
