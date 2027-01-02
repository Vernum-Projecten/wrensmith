<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# How we work

What the owner asked for and what went wrong before, as rules for everybody and every AI tool.

**A new lesson goes into this folder in the same hour, through a pull request.** A note on one computer helps nobody
else, so Claude's own memory is off for this project (`autoMemoryEnabled` in `.claude/settings.json`). A decision about
the product goes to `decisions.md` beside this file, and to `docs/adr/` when it has reasons worth keeping.

## Keep going

- Finish the milestone, release it and begin the next one without being asked. When something makes sense, file it and
  start it in the same turn.
- Decide what fits the decisions that stand, and say afterwards what you decided. Ask the owner only for:
  - keys, passwords, sign-ins and payments
  - a message to another project, or a first publication on crates.io
  - merging past a failing check
- Claude decides about an exception for a check, and about closing a warning that is a false alarm (the owner,
  2 January 2027). It is as small as it can be, its reason stands beside it, and the owner hears of it afterwards. A real
  fault is repaired, and a red test never gets an exception.
- A page that shows old and new is made for the owner to look at. The work does not wait for the answer.
- Explain things to the owner in plain words, with what it means for a person who uses the app.

## Complete, and no larger than needed

- **Now or not at all.** A feature is built whole, with its errors, tests, keyboard and three systems. Never plan a part
  of it for "later". When something has to wait, an issue names what it waits for.
- **No first draft of the product.** App code is never called an MVP or a proof of concept.
- **No workarounds,** and no helper code of ours in a game. When the clean way costs more, say so and still advise it.
- **Simple first.** Use what GitHub and finished tools give before a script of our own. Ask what breaks for a person
  without it. When repairs of one idea multiply, take a smaller idea.
- **No migrations and no legacy code before 1.0.0,** the first stable release. Nothing reads what an older version of
  ours wrote. An old file that does not fit is left alone, the app starts with its defaults, and the scenes and code of a
  person stay untouched. Updates of the app itself keep working. After 1.0.0 people get a way to move their projects.
- Look at the complete official list of a source and not only at one page of it ("Official first" in
  `docs/engineering.md`). We missed the accessibility, testing and update pages of GPUI Kit that way.

## Fast

- Each finished piece goes up at once as its own pull request, several beside each other. Join small ones that touch the
  same lines. `main` also moves on during a release.
- A builder runs formatting, Clippy and the tests of what changed. GitHub runs everything, and the review happens beside
  it.
- The Macs at GitHub are what everything waits for. Cancel a run that a newer commit replaces.
- A branch on top of an open pull request clashes once that one is squashed, and needs a whole new run. Join the two, or
  wait with the second.
- When two open pull requests both need a new round, join them, also without a clash. The Macs then run once.
- When finished pieces clash with each other, one builder joins them in one branch, and they go up as one pull request with a part
  for each. Repairs come on top, so nobody moves twice.
- GitHub tests a pull request joined with `main`. When a test is red there and green here, put `main` into the branch first.
- Two pull requests that are green apart can be red together. Run Clippy over both joined before the second one goes in, when
  they touch the same file.
- After several merges only the newest run on `main` counts. Cancel the older ones, so the Macs are free.
- A red test gets one builder, and everybody hears who it is.
- Run Clippy and `scripts/checks/file-length.sh` before every push, also for one line in a test.
- A review stops a merge for lost work, a security fault, a crash or a wrong result in normal use. A rare case becomes an
  issue, or is left out.
- A test that ends a program on purpose uses an exit code, and an abort only when it is about one. macOS writes a report for
  each abort and keeps only some for a name, so the report of a real crash of the app was lost.
- Read every red test and say whether the app or the test is at fault. Never raise a limit or repeat a run to get it green.
- Look at the milestone often: move what does not need to hold it, with the reason, and take in what fits better now.
- Merge the green pull requests of Dependabot, and repair the failing ones in a pull request of your own. Bevy and GPUI
  Kit go up one at a time.

## Releases

- A release needs no open issue in its milestone, and none is moved or closed only to get there. Close the milestone
  within the hour after it is public.
- Run the whole trial only right before a version. Test a changed part of the release by itself.
- Claude may approve a waiting deployment to the environment `release`. First look that it is our own run, that the
  commit is on `main` and its checks are green, and that you know what it does. Say afterwards what you approved.
- The owner makes and places each key. Never ask for one, read one or keep one.
- "Allow administrators to bypass" stays on, for `release` and for merges. Do not advise to turn it off.
- A tag is a version of the app. The only others are `dxc-*` for the compiler, and the owner says yes to the first one.

## Design

- Claude Design is the original, and `docs/design/` has the same pictures. Both change on the day a screen changes.
- The sources of its boards are in `scripts/design/`, and the README there has the commands. Without access to Claude
  Design you change the sources, and somebody with access brings them over.
- The words on a board come letter for letter from `en.yml` of the branch that builds the screen. When the words
  change there, the board follows.
- To update Claude Design:
  1. Write all boards with `board.py --online`, once from the commit that was brought over last and once from yours.
  2. List the files that are live, and compare their SHA-256 with the first set. A file that differs was changed there
     by somebody: bring that into the sources first.
  3. Send only the boards that differ between the two sets, always together with `canvas.json`. Name the live version
     that you compared with, and give no label.
- The design is an idea and may change. The measure is whether a screen limits a person.
- Never draw a screen smaller because its first code is simpler. The missing part gets an issue.
- Before a screen that exists changes there, show the owner the old and the new picture.
- Compare two states of each new screen. Nothing may move between them (`docs/interface.md`).

## Agents and this computer

- Each agent that changes files has its own Claude worktree. Experiments stand in `spikes/<name>` in the project, where
  the owner sees them, and their branch goes when they are done.
- A builder has one build folder of at most 25 GB, with `CARGO_INCREMENTAL=0` and
  `CARGO_PROFILE_DEV_DEBUG=line-tables-only`. Clean up as you go. Look with `df`, because `du` over build folders takes
  many minutes.
- Several builders wait for one lock of Cargo. Each takes a home of its own that shares the downloads, with a folder `$D` of
  its own, and `RUSTC_WRAPPER=` because sccache is slower here. Only a new dependency needs the normal home:
  `mkdir -p "$D/cargo-home"; for x in registry git bin; do ln -s ~/.cargo/$x "$D/cargo-home/$x"; done; export CARGO_HOME="$D/cargo-home" CARGO_NET_OFFLINE=true RUSTC_WRAPPER=`
- Ask for no builder more when the load of the Mac is above 30. The others only become slower.
- A long test on a branch takes all Macs at GitHub, so start one only when nothing else waits.
- A loop that waits has a time limit. Stop what you started before you report.
- Never touch the folders of other projects.

## Writing

`writing-style.md` has the rules. Also no middle dot between words, in the app and in texts. Text in the voice of the
owner says things one after the other, without "it is not this, it is that".
