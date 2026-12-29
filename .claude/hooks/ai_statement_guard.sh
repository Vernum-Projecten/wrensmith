#!/usr/bin/env bash

# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# .claude/hooks/ai_statement_guard.sh
#
# Claude Code PreToolUse hook (matcher: Bash). Blocks a commit without an
# `Assisted-by` trailer, and a new issue or pull request without an AI
# statement, so work made with AI always says so (AI_POLICY.md).
#
# Reads the tool-call JSON on stdin. Exit 2 blocks; exit 0 allows.

set -euo pipefail

command -v jq >/dev/null 2>&1 || exit 0
cmd="$(jq -r '.tool_input.command // empty' 2>/dev/null || true)"
[[ -n "$cmd" ]] || exit 0

# The text that will be sent: the command, plus a body or message file it names.
text="$cmd"
file="$(sed -nE 's/.*(--body-file|--file|-F)[= ]"?([^" ]+)"?.*/\2/p' <<<"$cmd" | head -n1)"
if [[ -n "$file" && -f "$file" ]]; then
  text+=$'\n'"$(cat "$file")"
fi

if grep -qE '(^|[;&|(])[[:space:]]*git( -C [^ ]+)? commit([[:space:]]|$)' <<<"$cmd" &&
  ! grep -qE -- '--no-edit|--help' <<<"$cmd" &&
  ! grep -qE 'Assisted-by: [^:]+:[^[:space:]]+' <<<"$text"; then
  echo "BLOCKED: end the commit message with 'Assisted-by: Claude Code:<model id>' (AI_POLICY.md)." >&2
  exit 2
fi

if grep -qE '(gh (pr|issue) create|fields\.sh new)([[:space:]]|$)' <<<"$cmd" &&
  ! grep -qE -- '--help' <<<"$cmd"; then
  for field in "## AI statement" "- Tool and model:" "- Used for:" "- Human review:"; do
    if ! grep -qF -- "$field" <<<"$text"; then
      echo "BLOCKED: the body lacks '$field'. Every issue and pull request carries an AI statement with the exact model (AI_POLICY.md). Put it in the command or in a --body-file." >&2
      exit 2
    fi
  done
fi

exit 0
