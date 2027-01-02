---
# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
paths: ["**/*.rs", "**/tests/**"]
---

# Testing

## Hard rules

- Never weaken, skip or delete a test to get a green run.
- A test states the behaviour in the requirement or document. It does not copy
  what the code happens to do.
- A bug fix comes with a test that failed before the fix.

## Where tests live

- Private details: a small `#[cfg(test)] mod tests` in the same file.
- The public side of a crate: one test program, `tests/it/main.rs`, with a module
  per subject.
- Name a test after the behaviour: `restore_records_current_state_first`.
- Mention the requirement id in the module doc when a test proves one.

## How

- `cargo nextest run` for tests and `cargo test --doc` for examples.
- Tests return `Result` and use `?`.
- `proptest` for paths, settings, protocol messages and checkpoints.
- Integration tests use a temporary folder as home, real Git and a stub CLI. No
  network, no real account.
- Time and randomness are passed in. No `sleep` to wait for something: wait for
  the event, with a limit.
- Bevy systems are tested in a small `App` with only the plugins they need.
- A screenshot test proves appearance. A person approves a new picture.

## Interface

<https://gpui-kit.com/docs/test/> is the reference. Use the lowest level that proves it:

| To prove | Use | Runs on |
|---|---|---|
| A change of state or a calculation | an ordinary `#[test]` | all three systems |
| Clicks, keys, focus, layout, menus and dialogs | `#[gpui_kit::test]` with `TestWindowExt`, in a window that nobody sees | all three systems |
| How something looks | the offscreen renderer, with a picture that a person approved | macOS and Linux, because it gives no picture on Windows |
| That the real app works | The examples `open_window` and `whole_app` in `crates/wrensmith/examples/`, and GPUI Kit's `driver` | all three systems |

- Test the real view of the app. A copy made for the test drifts away from it.
- Work through the window: `click`, `input`, `press`. Then check what the control shows and
  what the app stored, both.
- Find a control by its id. A label changes with the language.
- Our own parts call `.test_support()` before `.track_focus(..)`.
- To prove that something is disabled, try to use it and see that nothing changed.
- Wait with `wait_for` and a limit, outside the window update.
- Wait for what the next step needs, such as the row that is clicked, and not for any row. Answers come later on a busy computer.
  To show that a red test was too early, let that answer wait 50 to 400 ms and run it again.
- Windows and Linux have their menus in the window, so a small window has a row less there. On a Mac,
  `cx.set_global(Menus::new(OperatingSystem::Linux))` before the start shows that row too. Use it for the smallest window.
- Set the size of the text with `size_text`, which writes it into the settings file. `set_look` does not stay, because
  the app reads that file again.
- The desk answers first and gives the 3D view its turn after that. Look at the desk once more before you check the view.
- `settle` moves the clock of the test by two seconds. Do not call it while another thread works, because a time
  limit of the app runs out then. The same goes for `advance_clock` while an answer is on its way.
- `wait_so`, `wait_words` and `wait_id` move it too, faster than a busy disk works. When the app has a time limit for the
  disk, hold the disk back with the file `silent`, and wait for its work with `wait_for_the_disk`, where the clock stands still.
- Keep what a key or a click ends, such as an engine, before you press it. The next one can be there already.
- The clock of a computer at GitHub can be five times slower than yours. When a test needs the app to run out of time, measure
  first how long the work takes there, and take a multiple of it.
- Before a test ends one app and starts the next, wait for what the first does in the background, such as removing a file.
- Two tests that build in one folder wait for each other. Run them one after the other.
- A stand-in for the engine hides faults. Run a change that reaches the engine once with the real one.
- A test that fails now and then: `cargo nextest run --locked -p <crate> --stress-count 200 -E 'test(<name>)'`.
- What a screen reader says, typing with an input method, and the clipboard of the system
  need a check by a person on each system.

**The driver** works the real app from a script, in the background and with a locked screen:

```sh
GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1200x800 \
  cargo run --locked -p wrensmith --features driver < script.txt
```

- `script.txt` has one command on each line, such as `click label:Create`, `key secondary-s`,
  `find role:button`, `screenshot <file>` and `quit`. <https://gpui-kit.com/docs/driver/> has them all.
- It looks at a change. What has to stay right gets an ordinary test as well.
- It does not reach the menus of macOS, and it does not prove how a system passes on its keys.
- Never use it to measure speed, and never turn on `driver-in-release`.

**Before a push,** because GitHub found these and the Mac did not:

- A menu on Windows and Linux also shows the lines between groups.
- Tests on Windows and Linux have no fonts. GPUI counts each letter there as 0.6 of the size of the text, which is wider than
  our font. A test that measures words can be red there and green on a Mac, so let a line of words hold in any font.
- A new component in the loader has to be in our list of Bevy's parts: `save` and `check` of `tools/bevy-values`.
- A document that was moved or renumbered leaves broken links, and the job `site` fails on them.
- A `feat`, `fix` or `perf` needs a file in `changelog.d/`, or the job `ai-statement` fails.

## What to cover

The normal case, the empty case, the failure of every outside call, cancelling
halfway, and an old or damaged file.

Fixtures hold invented names. No personal data, tokens or real project files.
