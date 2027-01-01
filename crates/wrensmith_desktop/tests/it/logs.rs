// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Logs hold no words that a library writes (Q-15). This test program stands for a library.

use std::fs;

use wrensmith_desktop::logs::{LogOptions, Logs};
use wrensmith_desktop::run::RunId;
use wrensmith_project::{Build, Folders};

use crate::{Outcome, about, clock};

#[test]
fn a_library_that_uses_our_name_gets_no_word_in() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let run = RunId::new(clock(), 1);
    let options = LogOptions::new(Build::Release);
    let (logs, events) = Logs::open(&folders, &run, &about(Build::Release), options);
    let elsewhere = tempfile::tempdir()?;
    let (no_lines, quiet) = Logs::open(
        &Folders::inside(elsewhere.path(), Build::Release),
        &run,
        &about(Build::Release),
        options,
    );
    tracing::subscriber::with_default(events, || {
        tracing::error!("content");
        tracing::error!(target: "wrensmith", "content");
        tracing::error!(target: "wrensmith_desktop::logs", "content");
    });
    tracing::subscriber::with_default(quiet, || {
        tracing::warn!("content");
        tracing::warn!(target: "wrensmith", "content");
    });
    drop((logs, no_lines));
    let files = fs::read_dir(folders.logs())?.collect::<Result<Vec<_>, _>>()?;
    let text = fs::read_to_string(files[0].path())?;
    // Only the place, once for each.
    assert_eq!(
        text.matches("a library reported an error at wrensmith_desktop/tests/it/logs.rs:")
            .count(),
        3,
        "{text}"
    );
    assert!(!text.contains("content"), "{text}");
    // Without a line there is no file, and no folder.
    assert_eq!(fs::read_dir(elsewhere.path())?.count(), 0);
    Ok(())
}
