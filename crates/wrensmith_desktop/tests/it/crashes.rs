// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A crash report tells where it happened, and nothing of the user.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use wrensmith_desktop::crash::CrashReports;
use wrensmith_desktop::logs::{LogOptions, Logs};
use wrensmith_desktop::run::{Run, RunId};
use wrensmith_project::{Build, Folders, Surroundings, System};

use crate::other_process::{Other, log_files, tell};
use crate::{Outcome, about, clock};

const SECRET: &str = "hunter2";

/// Whether the app heard about a panic with a report.
static HEARD: AtomicBool = AtomicBool::new(false);

/// Uses the test folder as the home folder.
fn folders(home: &Path) -> Result<Folders, wrensmith_project::FolderError> {
    let surroundings = Surroundings {
        system: System::current(),
        home: Some(home.to_owned()),
        temporary: home.to_owned(),
        variables: BTreeMap::new(),
    };
    Folders::find(Build::Release, &surroundings)
}

pub(crate) fn panics_with_a_secret(home: &Path) -> Outcome {
    let folders = folders(home)?;
    let run = Run::begin(&folders, RunId::new(clock(), std::process::id()))?;
    let (logs, _events) = Logs::open(
        &folders,
        run.id(),
        &about(Build::Release),
        LogOptions::new(Build::Release),
    );
    CrashReports::new(&folders, run.id(), about(Build::Release), clock)
        .with_logs(logs.flusher())
        .with_listener(|report| {
            HEARD.fetch_or(report.is_some(), Ordering::Relaxed);
        })
        .install();
    tell(&run.id().to_string())?;
    // A thread that panics does not end the app, and has a report too.
    let name = home.join("thread").display().to_string();
    let thread = std::thread::Builder::new().name(name);
    assert!(thread.spawn(repeat_the_secret)?.join().is_err());
    // The app goes on here, so it can tell about the thread.
    assert!(HEARD.load(Ordering::Relaxed));
    repeat_the_secret();
    Ok(())
}

/// Panics with a message that repeats what the user wrote.
#[expect(clippy::panic, reason = "this is the mistake to report")]
fn repeat_the_secret() {
    panic!("no such file: {}", std::hint::black_box(SECRET));
}

#[test]
fn a_report_has_the_place_and_not_the_message() -> Outcome {
    let around = tempfile::tempdir()?;
    let home = around.path().canonicalize()?;
    let mut other = Other::start("panics_with_a_secret", &home)?;
    let id = other.hear()?;
    let (status, errors) = other.finish()?;
    assert!(!status.success());
    assert!(!errors.contains(SECRET), "{errors}");
    assert!(errors.contains(&format!("{id}.crash-1.txt")), "{errors}");

    let folders = folders(&home)?;
    let run = Run::begin(&folders, RunId::new(clock(), 1))?;
    let ends = run.earlier_bad_ends()?;
    let reports = ends.first().ok_or("no bad end")?.reports();
    assert_eq!(reports.len(), 2);
    assert_eq!(reports, log_files(&folders)?);
    for report in reports {
        let text = fs::read_to_string(report)?;
        assert!(!text.contains(SECRET), "{text}");
        assert!(!text.contains(&home.display().to_string()), "{text}");
        for part in [
            "Crash report of Wrensmith 1.2.3 (release)\n",
            "System: TestOS 5\n",
            "Time: 2026-12-29T10:15:02Z\n",
            &format!("Run: {id}\n"),
            "crashes.rs:",
            "Address of FIXED_PLACE: 0x",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        // The release profile leaves the names of functions out. Windows keeps them apart from
        // the program, and without debug information it shows the nearest one that it knows.
        if cfg!(debug_assertions) && !cfg!(windows) {
            assert!(text.contains("repeat_the_secret"), "{text}");
        }
        // The frames have addresses, for a program without names.
        assert!(text.contains(" 0x") || text.contains(": 0x"), "{text}");
    }
    let first = reports.first().ok_or("no report")?;
    let text = fs::read_to_string(first)?;
    assert!(text.contains("Thread: ~"), "{text}");
    Ok(())
}
