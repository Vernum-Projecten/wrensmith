<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# AI policy

Wrensmith is made with a lot of help from AI, and says so. Claude Code with
Claude Opus 5.6 wrote the blueprint and the repository setup, directed by the
owner. AI tools are welcome here under the rules below.

## Say what you used

Every issue and every pull request has an AI statement:

```markdown
## AI statement

- Tool and model: Claude Code, Claude Opus 5.6 (`claude-opus-5-6`)
- Used for: the code, the tests and this description
- Human review: @your-name read every change and ran the app
```

- **Tool and model** names the exact model. List each one if you used several.
- **Used for** says which parts the AI made.
- **Human review** says who checked what. Write "none yet" when that is true.

Without AI, the statement is one line: `No AI was used.` Spelling correction,
translation and ordinary code completion need no mention.

Commits made with AI end with a trailer in the form
`Assisted-by: <tool>:<model id>`:

```text
Assisted-by: Claude Code:claude-opus-5-6
```

A person is the author of every commit, so AI is never listed under
`Co-authored-by` or `Signed-off-by`.

## Rules

- You are responsible for everything you submit, and can explain it.
- Contributors review AI output themselves before they ask someone else to.
- Say what you did not test.
- Issues labelled `good first issue` are for people who want to learn. Do not
  solve them with an AI agent.
- Art, sound and models made with AI are named in the pull request with the tool
  and its terms of use.
- Never give an AI tool secrets or someone else's private data.

Maintainers may let an AI agent open issues and pull requests in this
repository. The same statement applies, including an honest "none yet" under
human review.

## Work for other projects

The other project's policy applies there. Two that matter for Wrensmith, read on
2026-12-29:

- [Bevy](https://bevy.org/learn/contribute/policies/ai/) requires disclosure and
  does not accept documentation, issues or pull request descriptions written by
  AI.
- [Zed](https://github.com/zed-industries/zed/blob/main/CONTRIBUTING.md), the
  home of GPUI, does not accept contributions from autonomous agents.

A person writes and sends every message to another project.

## Checks

A check on each pull request fails when the statement is missing or incomplete.
Issue forms have a required field for it. Claude Code runs a hook that stops an
issue, pull request or commit without one.

## Sources

This policy borrows from
[LLVM](https://llvm.org/docs/AIToolPolicy.html) (disclosure and human
accountability),
[Ghostty](https://github.com/ghostty-org/ghostty/blob/main/AI_POLICY.md) (tool
and extent) and the
[Linux kernel 7.0](https://docs.kernel.org/7.0/process/coding-assistants.html)
(the `Assisted-by` trailer with a model version). Later kernel versions no longer
ask for the version. Wrensmith keeps it, because it tells readers more.
