<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# CLAUDE.md

Wrensmith is a planned desktop app for making Bevy games with AI and Blender.
The repository holds the design and the first code in `crates/`.

- Read `docs/architecture.md` and `docs/adr/` before proposing structure, and
  `docs/engineering.md` before writing code. `docs/interface.md` covers screens.
- Follow the build order in `docs/roadmap.md`. The spikes come first.
- A decision that changes gets a decision record in the same pull request.
- Never add code that reads an AI vendor's credentials (ADR 0004).
- Wrensmith is its own product with its own engine. Bevy stays in
  `wrensmith_engine` (ADR 0013).
- Wrensmith is a full game editor with the agent inside (ADR 0017). A person can do
  everything by hand, and an agent uses the same commands.
- Wrensmith is a complete product for people who make their own games. We make no
  game of our own, only a small example (ADR 0019). `docs/comparison.md` says what is
  planned and what is left out.
- Windows, macOS and Linux are equal. Name and test all three (ADR 0027).
- Every edit goes through a command that can be undone (ADR 0020). The interface
  treats all AI vendors the same.
- **Official first, every time.** Before you build, test, measure or package anything, look up
  what Bevy, GPUI, GPUI Kit, Rust, GitHub or the system already has for it, in the official
  documentation of the version we use. `docs/engineering.md` (Official first) has the steps. Name
  the pages you read in the pull request. Something official that we do not use has a reason.
- **The design is the reference.** A new or changed screen goes to Claude Design (the original) and to
  `docs/design/` before or with its code, never after it.
- **No workarounds.** Lean and clean code, and a problem is solved where it belongs. If the clean way
  costs more, say so and take it.
- A game project holds only its own code. What a game needs from us is a library of Wrensmith, and
  never code that is copied into the project.
- Use what Bevy already has before a library or our own code (ADR 0024).
- Check `docs/reuse.md` before building something from scratch. Copy only under
  the rules of ADR 0014.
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
- Agents are in `.claude/agents/`. `engine-builder`, `interface-builder` and `core-builder`
  each write their own crates, `fact-finder` looks up outside facts. Use a builder when work
  can be split, and never two for the same crate at once.
- An agent that writes, tests or reviews has its own Claude worktree under
  `.claude/worktrees/`, made from the last commit of the current branch. Commit first.
- The main session reads the commits of a builder and brings them to the branch of the
  issue with `git cherry-pick -S`.
- Give `change-reviewer` and `proof-tester` the commit to look at. Code goes past the first,
  and visible behaviour past the second, before a pull request.
- The main session works in the project folder itself, also for a spike, so the owner can
  see it.
- Prose follows `.claude/rules/writing-style.md`.
- After a merge the main session removes the branch, and the worktree when no agent needs it any
  more. First it checks that every commit is on `main`. A spike goes too: what it showed stands in
  `docs/research.md` or a decision record. Tags are only for versions of the app.
- Changes reach `main` through a pull request. Only the owner merges past a
  failing check.
