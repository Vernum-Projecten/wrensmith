<!-- SPDX-FileCopyrightText: 2026 Vernum Projecten B.V. -->
<!-- SPDX-License-Identifier: MIT -->

# CLAUDE.md

Wrensmith is a planned desktop app for making Bevy games with AI and Blender.
The repository holds the design. There is no code yet.

- Read `docs/architecture.md` and `docs/adr/` before proposing structure.
- Follow the build order in `docs/roadmap.md`. The spikes come first.
- A decision that changes gets a decision record in the same pull request.
- Never add code that reads an AI vendor's credentials (ADR 0004).
- All use of Jackdaw stays in `wrensmith_engine` (ADR 0002).
- Check outside facts against official documentation and record the date in
  `docs/research.md`.
- Write plain English. No em dashes, no middle dots, no contrast framing for
  effect.
- Be open about AI. Every issue and pull request you write has an AI statement
  with your exact model. Every commit ends with
  `Assisted-by: Claude Code:<model id>`, in place of any other AI trailer.
  Commits are signed. See `AI_POLICY.md`.
- Never post to another project. The owner writes and sends those messages.

## Working method

- The tracker is GitHub Issues. Read `.claude/rules/issue-workflow.md` before
  starting work, and file issues with `scripts/gh/fields.sh new`.
- Relationships go through `scripts/gh/rel.sh`, and the board through
  `scripts/gh/project.sh`.
- Prose follows `.claude/rules/writing-style.md`.
- Changes reach `main` through a pull request. Only the owner merges past a
  failing check.
