<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# 0029: Checks on a pull request stay under ten minutes

Status: accepted, 2026-12-29

## Context

In other products of the owner, checks grew until a pull request took two hours to merge.
Nobody decided that. Each step was reasonable alone. Bevy, more crates and more tests will
push Wrensmith the same way, on three systems.

On 2026-12-29 the first app code took about 4 minutes on Linux and 5 on Windows, without
any saved work from earlier runs.

With the libraries saved by `main`, the same day, every job took under two minutes: 42 to 78
seconds for the tests on macOS, 50 to 70 on Linux and 71 to 103 on Windows. macOS is not the
slow one. The saved libraries took 5.5 GB of the 10 GB that are free.

## Decision

1. **The goal is 10 minutes** from push to result. The last check measures it. Above 10
   minutes it shows a warning on the pull request, and above 20 it fails.
2. **Raising the limit takes a change of this record.** Making the checks faster is the
   normal answer.
3. **Only what a change can break runs.** A change to texts alone skips the Rust checks.
   When the engine has its own code, the shell and the engine are checked apart, because
   nothing may depend on the other side.
4. **Work runs side by side.** Lints and tests are separate jobs on each system.
   What needs no window runs in the job `system`, such as the tests of checkpoints, Git and other programs.
   The tests with real disks run one after the other, in the job `disks`. With it one run uses the 5 macOS jobs of GitHub.
5. **Slow checks run at night** on `main`: release builds, the whole app from start to end,
   performance, and long tests with random input. A failure there opens an issue, and is
   fixed before new work.
6. **Compiled libraries are saved** by `main` and reused by pull requests, also when a step fails. Before that,
   `scripts/checks/keep-used.sh` asks Cargo which builds the job used, and takes the others away.
7. **Packages of Ubuntu come from a mirror of our own**, so a job needs their servers only when it wants something new. The night makes
   one mirror for all jobs, always from Ubuntu, with the signed lists as they came. apt checks the signature and each hash every time, and each job says how
   old the lists are. When a job has to ask Ubuntu, it leaves a server that is too slow after two minutes, and stops after six. A release
   takes nothing from the mirror.

8. **Nothing is tested twice after a merge.** `main` leaves out the jobs with Rust when the pull request was checked with the same files, and
   says in which run. `scripts/checks/same.sh` asks GitHub: the last commit of the pull request has the same tree, it had all of `main` in it, and
   its checks passed. When that pull request left something out, the checks of the commit before have to have passed too. Any other answer, or none, runs
   everything. When the saved libraries can have a new name, one job builds and saves them without tests. The night runs all checks on `main` once, so what
   passes only sometimes, or fails with a new computer of GitHub, is found within a day.

Three systems and strict lints stay. Speed never comes from checking less of what the change
touches.

## Consequences

- A problem that only a night check finds reaches `main` first. It is found within a day.
- The rules that skip checks can be wrong. When they are unsure, everything runs, and the night always runs everything.
- On 31 December 2026, `main` checked 29 merges again, about 9 hours in all, and the next pull request waited for the 5 macOS jobs.
- The [merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue)
  of GitHub is no way around that (read on 31 December 2026). Each pull request passes its checks first, and then gets another run in the queue, joined with those before it: "Merge limits
  do not combine `merge_group` builds". So it is one more run for each, and `main` would still need this rule. It saves joining by hand, which is worth another look when many people send pull requests.
  `ci.yml` is ready for it.
- A pull request that was not joined with `main` before the merge gets the whole run on `main`.
- GitHub's runners are free for public projects, with 5 macOS jobs at a time. If waiting for
  a runner becomes the problem, faster runners of our own are the next step. They need care,
  because a public pull request runs unknown code.
- A repository has 10 GB for caches, and GitHub removes the one that was used longest ago when it
  needs room. <https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching>
  So one set for all jobs has to stay below that.
- On 31 December 2026 the caches were over the 10 GB, so each new one pushed out another. The set of `test` on Linux had 6.4 GB of builds, and 2.2 GB
  with each library once. Each set also has the same 240 MB of crates that Cargo downloaded. The mirror of Ubuntu has 99 MB, and the night removes the one before.
- `rust-cache` 2.9.3 keeps every build of a library that is still in use, and one set went from 5.5 to 7.1 GB in a day, by new
  libraries and by old builds together. So we take the old ones away ourselves. The number in `CACHE` in `ci.yml` starts all sets again, at the price of one slow run on `main`.
