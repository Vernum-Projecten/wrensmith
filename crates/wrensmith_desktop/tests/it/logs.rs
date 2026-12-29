// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Logs hold nothing that a library writes (Q-15). This test program stands for a library.

use std::fs;

use wrensmith_desktop::logs::{LogOptions, Logs};
use wrensmith_desktop::run::RunId;
use wrensmith_project::{Build, Folders};

use crate::{Outcome, about, clock};

#[test]
fn a_library_that_uses_our_name_is_not_written() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let run = RunId::new(clock(), 1);
    let options = LogOptions::new(Build::Release);
    let (logs, events) = Logs::open(&folders, &run, &about(Build::Release), options);
    tracing::subscriber::with_default(events, || {
        tracing::error!("content");
        tracing::error!(target: "wrensmith", "content");
        tracing::error!(target: "wrensmith_desktop::logs", "content");
    });
    drop(logs);
    // Without a line there is no file, and no folder.
    assert!(!folders.logs().exists());
    assert_eq!(fs::read_dir(around.path())?.count(), 0);
    Ok(())
}
