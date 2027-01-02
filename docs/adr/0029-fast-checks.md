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
   On Windows two computers share the tests of `engine`, `system`, `test` and `disks`, with the
   [slices of nextest](https://nexte.st/docs/ci-features/partitioning/).
   macOS has no slices, because one run already takes all its computers.
   The tests of the engine on Windows use our own build of DXC, which `main` saves ([ADR 0040](0040-directx-compiler.md)), and no shaders for a debugger.
5. **Slow checks run at night** on `main`: release builds, the whole app from start to end,
   performance, and long tests with random input. A failure there opens an issue, and is
   fixed before new work.
6. **Compiled libraries are saved** by `main` and reused by pull requests, also when a step fails. Before that,
   `scripts/checks/keep-used.sh` asks Cargo which builds the job used, and takes the others away.
   A set is saved only when the job needed a library that the set it found did not have. Without an answer it is saved.
7. **Packages of Ubuntu come from a mirror of our own**, so a job needs their servers only when it wants something new. The night makes
   one mirror for all jobs, always from Ubuntu, with the signed lists as they came. apt checks the signature and each hash every time, and each job says how
   old the lists are. When a job has to ask Ubuntu, it leaves a server that is too slow after two minutes, and stops after six. A release
   takes nothing from the mirror.

8. **Nothing is tested twice after a merge.** `main` leaves out the jobs with Rust when the pull request was checked with the same files, and
   says in which run. `scripts/checks/same.sh` asks GitHub: the last commit of the pull request has the same tree, it had all of `main` in it, and
   its checks passed. When that pull request left something out, the checks of the commit before have to have passed too. Any other answer, or none, runs
   everything. When the saved libraries can have a new name, one job builds them without tests, and saves them when one is new. The night runs all checks on `main` once, so what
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
- On 1 January 2027 the slices took the longest job on Windows from 950 to 635 seconds, `system` from 929 to 502, `disks` from 730 to 467 and `test`
  from 705 to 560. With the DXC that Microsoft built, a second run took 407 seconds for `engine`, and 551 for everything without macOS. These are single
  runs, and GitHub's computers differ by up to two times. macOS is the slowest since then, with up to 866 seconds.
- We tried more on one computer with Windows. The engine's tests took 655 seconds with FXC, 451 with DXC of Microsoft and `WGPU_DEBUG=0`, and 282 with all
  libraries at `opt-level = 1` too. We leave out the last one, because those libraries took 1144 seconds to build, and a run without saved ones has to stay
  below 20 minutes. The tests with disks fail when two run at once. Eight tests at a time in `system` in place of four saved 10 to 18 %, and twice as
  many of them became slow.
- On 1 January 2027 the tests on macOS were cut off at 20 minutes once. An hour before, the whole job took 12. We looked at eight of these jobs, and GitHub's Macs differ by up to
  1.4 times with the same tests. The saved libraries were found. A new dependency had changed the features of Bevy's libraries that GPUI shares, so 108 were built
  again, once. Most of the rest was waiting and drawing: one test waited for an address that macOS does not have, one ran alone at the end, and the editor settings drew
  themselves every two seconds. `opt-level = 1` for 13 libraries that draw and unpack took a quarter of the processor time away from the tests of `wrensmith` and
  `wrensmith_update`, from 761 to 568 seconds on one Mac.
- macOS has no slices. A pull request has five jobs there, which is as many as GitHub gives at a time. A sixth would wait for one of them, and then build everything once more.
- `WGPU_DEBUG=0` takes no check away. wgpu 30.0.2 only asks it whether to make shaders for a debugger on DirectX 12. Our release has it off too.
- While our DXC is saved, no pull request runs all tests with FXC. People only get that one when our file is missing or damaged, and `windows-download.yml` tests that it is taken then.
  A change of its version is tested with FXC in the normal checks, so `windows-compiler.yml` builds the new one for that pull request and runs all
  tests of the engine with it. `main` does the same before it saves the file, so no other pull request uses a compiler that fails.
- A pull request that was not joined with `main` before the merge gets the whole run on `main`.
- GitHub's runners are free for public projects, with 5 macOS jobs at a time. If waiting for
  a runner becomes the problem, faster runners of our own are the next step. They need care,
  because a public pull request runs unknown code.
- A repository has 10 GB for caches, and GitHub removes the one that was used longest ago when it
  needs room. <https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching>
  So one set for all jobs has to stay below that.
- On 31 December 2026 the caches were over the 10 GB, so each new one pushed out another. The set of `test` on Linux had 6.4 GB of builds, and 2.2 GB
  with each library once. Each set also has the same 240 MB of crates that Cargo downloaded. The mirror of Ubuntu has 99 MB, and the night removes the one before.
- `rust-cache` does not save the unpacked libraries, so Cargo unpacks them in each job. On Windows that took 60 to 70 seconds on `C:`, where the home folder
  is, and 27 on `D:`, measured on one computer on 31 December 2026. So Cargo has its folder on `D:` there (`.github/actions/toolchain`).
  [Microsoft](https://learn.microsoft.com/en-us/windows/dev-drive/#storing-package-cache-on-dev-drive) says the same for its Dev Drive, and GitHub
  [wants to give `D:` that kind of disk](https://github.com/actions/runner-images/issues/15315). It is a disk of the computer, and is gone after the job.
- `rust-cache` 2.9.3 keeps every build of a library that is still in use, and one set went from 5.5 to 7.1 GB in a day, by new
  libraries and by old builds together. So we take the old ones away ourselves. The number in `CACHE` in `ci.yml` starts all sets again, at the price of one slow run on `main`.
- On 2 January 2027 the tests on macOS were cut off at 20 minutes twice, because their saved libraries were gone and 673 crates were built.
  #480 had added a line for a library that the app used already. That gave every set a new name, and `main` saved 5.2 GB of new sets for Linux and Windows
  between 01:26 and 01:33. The Macs still waited for their turn. The set of `test` on macOS was last used at 01:22 and that of `bevy-parts` at 01:24, and
  both were gone at 01:37. The sets that we saw used later were still there. So GitHub removed the sets that were used longest ago, as its page says.
- One set for all jobs was 9.4 GB that day, so a second one never fits. `bevy-parts` takes the set of `bevy` now, because both build `tools/bevy-values`
  with the same lock file. That leaves 8.4 GB. More room costs $0.07 for each GB in a month, says
  [GitHub's page](https://docs.github.com/en/billing/concepts/product-billing/github-actions) (read on 2 January 2027).
- `rust-cache` 2.9.3 has no input for a name made of the libraries alone. Its name holds every `Cargo.toml` of ours. With `add-rust-environment-hash-key: false`
  it leaves out the version of Rust too, and no longer looks for an older set, so each new library would mean a build from nothing.
  A name without the features of the libraries has a fault of its own: Cargo builds a library with other features again, and `rust-cache` does not save it, because a set
  with that name is there. Every run would build it again.
- From 1 January to that run, 20 commits on `main` changed a `Cargo.toml` or the lock file of the app, and 14 of them changed no version of a library there. At least four of the 14
  changed features or how a library is built. So `keep-used.sh` compares what Cargo used with what the set had, and a new name alone saves nothing. The older set is found
  by the start of its name, and being used keeps it. The answer does not come from the files of a commit, because then nobody saves what an earlier run lost when somebody
  stopped it, or what GitHub removed. At night the Macs began 40 minutes after Linux (1 January 2027), so a night that saves every new name would push their sets out too.
- A new library still makes new sets for the jobs that use it, and these can push out a set of macOS that waits. Then that job builds from nothing once.
