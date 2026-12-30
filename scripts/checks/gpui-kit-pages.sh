#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Names each page of GPUI Kit without a line in data/gpui-kit/pages.txt, and each line whose
# page is gone, so nothing that GPUI Kit offers is missed.
#   gpui-kit-pages.sh              compare with https://gpui-kit.com/llms.txt
#   gpui-kit-pages.sh --form       check only how our list is written, without the internet
#   gpui-kit-pages.sh --self-test  prove the answers
# No specification governs this: our own design.
set -euo pipefail

# The fewest pages that a real answer has. An empty or broken one must not pass.
least=100

die() { echo "gpui-kit-pages: $*" >&2; exit 1; }

# Prints the pages in an llms.txt, without the Chinese ones.
pages() {
  sed -nE 's#^- \[[^]]*\]\((/[^)]*)\.md\).*#\1#p' "$1" | grep -v '^/zh-CN' | sort -u || true
}

form() {
  local wrong twice
  wrong="$(awk '!/^#/ && NF && !(/^\// && $2 ~ /^(use|look|no)$/ && NF > 2)' "$1")"
  [[ -z "$wrong" ]] || die "lines without a page, one of use, look or no, and a note:"$'\n'"$wrong"
  twice="$(grep '^/' "$1" | awk '{print $1}' | sort | uniq -d)"
  [[ -z "$twice" ]] || die "pages that stand there twice:"$'\n'"$twice"
}

compare() {
  local list="$1" theirs ours new gone
  form "$list"
  theirs="$(pages "$2")"
  [[ "$(grep -c . <<< "$theirs")" -ge "$least" ]] || die "the list of GPUI Kit is not what we expect"
  ours="$(grep '^/' "$list" | awk '{print $1}' | sort -u)"
  new="$(comm -13 <(printf '%s\n' "$ours") <(printf '%s\n' "$theirs"))"
  gone="$(comm -23 <(printf '%s\n' "$ours") <(printf '%s\n' "$theirs"))"
  [[ -z "$new" ]] || printf 'Read these pages and decide:\n%s\n' "$new"
  [[ -z "$gone" ]] || printf 'These pages are gone:\n%s\n' "$gone"
  [[ -z "$new$gone" ]]
}

self_test() {
  local work
  work="$(mktemp -d)"
  least=2
  printf '%s\n' '- [One](/docs/one.md): Text' '- [Two](/component/two.md): Text' \
    '- [Two](/zh-CN/component/two.md): Text' '[Other](/other.md)' > "$work/theirs"
  printf '%s\n' '# text' '' '/docs/one  use  Here' '/component/two  no  Because' > "$work/good"
  compare "$work/good" "$work/theirs" > /dev/null || die "self-test: the same lists differ"
  sed '$d' "$work/good" > "$work/new"
  if compare "$work/new" "$work/theirs" > "$work/out"; then die "self-test: a new page passed"; fi
  grep -qx /component/two "$work/out" || die "self-test: the new page has no name"
  { cat "$work/good"; echo '/docs/old  use  Here'; } > "$work/gone"
  if compare "$work/gone" "$work/theirs" > "$work/out"; then die "self-test: a lost page passed"; fi
  grep -qx /docs/old "$work/out" || die "self-test: the lost page has no name"
  echo '<html>' > "$work/broken"
  if (compare "$work/good" "$work/broken") > /dev/null 2>&1; then die "self-test: a broken answer passed"; fi
  for line in '/docs/x  maybe  Here' '/docs/x  use' '/docs/one  no  Twice'; do
    { cat "$work/good"; echo "$line"; } > "$work/wrong"
    if (form "$work/wrong") > /dev/null 2>&1; then die "self-test: passed: $line"; fi
  done
  echo "gpui-kit-pages: self-test passed"
}

list="$(cd "$(dirname "$0")/../.." && pwd)/data/gpui-kit/pages.txt"
case "${1:-}" in
  --self-test) self_test ;;
  --form) form "$list" ;;
  '')
    answer="$(mktemp)"
    curl --proto '=https' --fail --silent --show-error --location --retry 3 --max-time 60 \
      https://gpui-kit.com/llms.txt > "$answer" || die "could not read the list of GPUI Kit"
    compare "$list" "$answer"
    echo "gpui-kit-pages: every page has a decision"
    ;;
  *) die "usage: gpui-kit-pages.sh [--form | --self-test]" ;;
esac
