<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# The tracker

GitHub Issues of `Vernum-Projecten/wrensmith` is the worklist. What is only said in a chat is lost.

## Picking and doing

1. Take a pinned issue or the one the owner names, otherwise the highest priority and then the oldest. Skip one that is
   blocked by an open issue. Read it with its comments, because `gh issue view <n> --comments` prints nothing when there are none:
   `gh issue view <n> --json title,body,comments --jq '.title, .body, (.comments[] | "---", .body)'`
2. When you start, set the status on the board, and back to `Todo` when you stop without finishing:
   `gh project item-edit 4 --owner Vernum-Projecten --url <address of the issue> --field Status --value "In Progress"`
3. Tick a criterion only when it is shown. Write decisions as comments.
4. The pull request says `Closes #<n>`, once for each issue. `/phase-done` has the last steps.
5. Before a merge run `scripts/gh/findings.sh <pr>`. Repair each finding, or ask the owner before closing one as a false
   alarm. Then `gh pr merge <n> --auto --squash` as a command of its own.
6. A change that people see shows its pictures: `gh pr-artifact publish`. Nothing private goes in.

## Issues

- `scripts/gh/fields.sh new <bug|feature|task> <urgent|high|medium|low> <high|medium|low> …` makes an issue with its
  type, priority and effort. The rest is as in `gh issue create`.
- The body says in plain words what and why, then `## Acceptance criteria` as outcomes, then the AI statement. An issue
  that builds a requirement names it: `Requirements: SCN-4.`
- A `Task` has one label for its kind: `documentation`, `chore`, `refactor`, `perf`, `test` or `ci`. Others name the area.
  `on-hold` means that the owner wants it to wait.
- The milestone is the release. Something people rarely meet goes to a later one, or is not filed.
- Something you find on the way is repaired in the same branch when it is small and people meet it.

## How issues belong together

GitHub shows parents and blockers itself, so the text never repeats them.

| Meaning | Command |
|---|---|
| #a is a part of #b | `gh issue edit <a> --parent <b>` |
| #a waits for #b | `gh issue edit <a> --add-blocked-by <b>` |
| No more | `gh issue edit <a> --remove-parent`, `gh issue edit <a> --remove-blocked-by <b>` |
| Show it | `gh issue view <n> --json parent,subIssues,blockedBy,blocking` |

The board "Wrensmith Roadmap" only shows the issues. Its one own fact is the status, and `Done` comes by itself when an
issue closes.

## Branches

`<type>/<short-name>`, with the types of Conventional Commits. A `Bug` is a `fix`, a `Feature` a `feat`, and a `Task` is its
label. Never force-push `main`.

## AI statement

```markdown
## AI statement

- Tool and model: Claude Code, <model name> (`<model id>`)
- Used for: <the parts the AI made>
- Human review: <who checked what, or "none yet">
```

Take the model from the session and never guess it. Never claim a review that did not happen.
