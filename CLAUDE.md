<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# CLAUDE.md

Wrensmith is a desktop app for making Bevy games: a full editor with the person's own AI tool inside and Blender
beside it. It is our own product with its own engine, for macOS, Windows and Linux, which are equal.

## Before you start

- `docs/architecture.md` says how the parts fit together, and `docs/adr/` why. Read what belongs to your change.
- `docs/engineering.md` comes before writing code, and `docs/interface.md` before a screen.
- A crate with rules of its own has a `CLAUDE.md` in its folder. `.claude/rules/` has the rules for Rust, tests, CI and
  the tracker, `working.md` how we work, and `decisions.md` what the owner settled.
- `docs/roadmap.md` has the build order.

## What always holds

- **Official and simple first.** Look up what Bevy, GPUI Kit, Rust, GitHub or the system has for it, in the
  documentation of the version we use, and take that before code of our own. `docs/reuse.md` has what we may copy.
- **Ask what a person loses without it.** Their work, their safety or something they use: build it well. Nothing that
  they notice: leave it out. No code, test or script for a rare case.
- **No workarounds.** Solve a problem where it belongs.
- **A person's work is never lost.** Every edit goes through a command that can be undone. Nothing of a project runs
  before the person trusts it.
- **A person and an agent use the same commands,** and the interface treats all AI vendors the same.
- **Never add code that reads, keeps or logs an AI vendor's credentials** (ADR 0004).
- **A game project holds only its own code.** What it needs from us is a library.
- **No migrations and no legacy code before 1.0.0,** the first stable release.
- **The design is the reference.** A new or changed screen goes to Claude Design and `docs/design/` on the same day.
- **What we learn goes into this repository,** in `.claude/rules/`, and never only into the memory of a tool on one
  computer.
- A changed decision gets its record in `docs/adr/` in the same pull request. Facts about other products name their
  official page and the date, in `docs/research.md`.

## Working

- Cargo always runs with `--locked`, and tests with `cargo nextest run`. `.claude/rules/ci-cd.md` has the whole list.
- Work on an issue, on a branch such as `feat/agent-terminal`. `main` changes only through a pull request.
  `.claude/rules/issue-workflow.md` has the commands.
- A change that people notice adds a small file to `changelog.d/`.
- Commits are signed and end with `Assisted-by: Claude Code:<model id>`, in place of any other AI trailer. Each issue
  and pull request has an AI statement with your exact model (`AI_POLICY.md`).
- Plain English for everything a person reads: `.claude/rules/writing-style.md`.
- Only the owner merges past a failing check. Never post to another project: the owner sends those messages.

## Agents

- `.claude/agents/` has the builders, a reviewer and a tester. Never two builders for the same crate at once.
- A builder has its own Claude worktree, made from the last commit. Commit first.
- Code goes past `change-reviewer`, and what people see past `proof-tester`, before a pull request.
- After a merge remove the branch and the worktree, once every commit is on `main`.
