// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_project`.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod create;
#[cfg(target_os = "macos")]
mod disks;
mod layouts;
mod look;
mod paths;
mod recent;
mod saving;
mod scenes;
mod settings;
mod swapped;
mod trust;
mod windows;

use std::env;
use std::fs::{self, File};
use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// So long a test with files or programs tries random input, whatever number of cases is asked for.
///
/// At night that is 10,240 cases, and a slow computer needs ten times as long as a fast one. A test may
/// take five minutes, so this leaves room for the last case and for making a finding smaller.
const LOOKS_FOR: Duration = Duration::from_mins(2);

/// Whether a random test tried for long enough. `cargo nextest` gives each test its own process.
fn time_is_over() -> bool {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed() > LOOKS_FOR
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    if to.is_dir() {
        std::os::windows::fs::symlink_dir(to, at)
    } else {
        std::os::windows::fs::symlink_file(to, at)
    }
}

/// Writes a file with the folders above it.
fn write(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, text)
}

const STEP: &str = "WRENSMITH_TEST_STEP";
const FOLDER: &str = "WRENSMITH_TEST_FOLDER";

/// The process that other tests start. On its own it does nothing.
#[test]
#[ignore = "other tests start it"]
fn runs_one_step() -> Outcome {
    let (Ok(step), Some(folder)) = (env::var(STEP), env::var_os(FOLDER)) else {
        return Ok(());
    };
    match step.as_str() {
        "saves_for_ever" => saving::saves_for_ever(Path::new(&folder)),
        "holds_the_locks" => holds_the_locks(Path::new(&folder)),
        other => Err(format!("no such step: {other}").into()),
    }
}

/// Starts one step in another process.
#[expect(
    clippy::disallowed_types,
    reason = "a test starts itself a second time"
)]
fn other_process(step: &str, folder: &Path) -> std::io::Result<Child> {
    std::process::Command::new(env::current_exe()?)
        .args(["runs_one_step", "--exact", "--ignored", "--nocapture"])
        .env(STEP, step)
        .env(FOLDER, folder)
        .stdout(Stdio::piped())
        .spawn()
}

/// Stands for another app that is in the middle of a change.
#[expect(clippy::print_stdout, reason = "the other process listens to it")]
fn holds_the_locks(folder: &Path) -> Outcome {
    let locks = folder.join("data/locks");
    fs::create_dir_all(&locks)?;
    let mut held = Vec::new();
    for name in ["settings", "windows", "layouts", "trust", "recent"] {
        let lock = File::create(locks.join(format!("{name}.lock")))?;
        lock.try_lock()?;
        held.push(lock);
    }
    println!("\nheld");
    loop {
        thread::park();
    }
}

/// Checks that a change only finishes when another process is done with its own.
fn waits_for_another_process(folder: &Path, change: impl FnOnce() + Send) -> Outcome {
    let mut other = other_process("holds_the_locks", folder)?;
    let output = other.stdout.take().ok_or("no output")?;
    let mut lines = BufReader::new(output).lines();
    let held = lines.find(|line| line.as_ref().is_ok_and(|line| line == "held"));
    held.ok_or("the locks are not held")??;
    // Nothing is sent. The end that the thread drops says that the change is done.
    let (send, changed) = channel::<()>();
    thread::scope(|scope| {
        scope.spawn(move || {
            change();
            drop(send);
        });
        let early = changed.recv_timeout(Duration::from_millis(200));
        // The other app crashes, and its locks go with it.
        other.kill()?;
        other.wait()?;
        assert_eq!(early, Err(RecvTimeoutError::Timeout), "it did not wait");
        let late = changed.recv_timeout(Duration::from_secs(20));
        assert_eq!(late, Err(RecvTimeoutError::Disconnected));
        Ok(())
    })
}
