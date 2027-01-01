// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A crash is noticed at the next start, and an app that runs is no crash.

use std::fs;

use wrensmith_desktop::run::{BadEnd, LostWork, Run, RunId};
use wrensmith_project::{Build, Folders};

use crate::other_process::{Other, tell, wait};
use crate::{Outcome, clock};

pub(crate) fn runs_and_waits(folders: &Folders) -> Outcome {
    let run = Run::begin(folders, RunId::new(clock(), std::process::id()))?;
    tell(&run.id().to_string())?;
    wait()?;
    Ok(())
}

pub(crate) fn runs_and_ends_well(folders: &Folders) -> Outcome {
    let run = Run::begin(folders, RunId::new(clock(), std::process::id()))?;
    tell("running")?;
    wait()?;
    run.end()?;
    Ok(())
}

/// Returns the ids of the runs that ended badly, as the next start sees them.
fn bad_ends(folders: &Folders, number: u32) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let run = Run::begin(folders, RunId::new(clock(), number))?;
    let ends = run.earlier_bad_ends()?;
    run.end()?;
    Ok(ends.iter().map(|end| end.id().to_string()).collect())
}

#[test]
fn a_killed_process_is_noticed_until_it_is_dismissed() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let mut other = Other::start("runs_and_waits", around.path())?;
    let id = other.hear()?;
    fs::create_dir_all(folders.logs())?;
    let log = folders.logs().join(format!("{id}.0001.log"));
    fs::write(&log, "last words")?;
    fs::write(folders.logs().join("19700101-000000-000-1.0001.log"), "")?;
    other.kill()?;

    assert_eq!(bad_ends(&folders, 1)?, [id.as_str()]);
    let run = Run::begin(&folders, RunId::new(clock(), 2))?;
    let end = run.earlier_bad_ends()?.pop().ok_or("no bad end")?;
    assert_eq!(end.logs(), [log]);
    assert_eq!(end.reports(), Vec::<std::path::PathBuf>::new());
    end.dismiss()?;
    run.end()?;
    assert_eq!(bad_ends(&folders, 3)?, Vec::<String>::new());
    Ok(())
}

#[test]
fn an_app_that_runs_or_ended_well_is_no_crash() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let mut other = Other::start("runs_and_ends_well", around.path())?;
    other.hear()?;
    assert_eq!(bad_ends(&folders, 1)?, Vec::<String>::new());
    let (status, errors) = other.finish()?;
    assert!(status.success(), "{errors}");
    assert_eq!(bad_ends(&folders, 2)?, Vec::<String>::new());
    Ok(())
}

#[test]
fn a_run_that_forgets_to_end_counts_as_a_crash() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let run = Run::begin(&folders, RunId::new(clock(), 7))?;
    let id = run.id().to_string();
    // The value alone goes in a panic too, so that is not an orderly end.
    drop(run);
    assert_eq!(bad_ends(&folders, 8)?, [id]);
    Ok(())
}

#[test]
fn a_folder_that_cannot_be_used_is_an_error_and_no_panic() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    fs::write(folders.data(), "in the way")?;
    assert!(Run::begin(&folders, RunId::new(clock(), 1)).is_err());
    Ok(())
}

#[test]
fn a_run_that_failed_is_told_however_it_ends() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let run = Run::begin(&folders, RunId::new(clock(), 7))?;
    run.fail();
    // The system can still ask for the end while a message box is open.
    run.end()?;
    let id = run.id().to_string();
    drop(run);
    assert_eq!(bad_ends(&folders, 8)?, [id]);
    Ok(())
}

#[test]
fn a_run_that_ended_after_a_problem_is_told_until_it_is_dismissed() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let run = Run::begin(&folders, RunId::new(clock(), 7))?;
    run.end_with_problem()?;
    drop(run);
    let next = Run::begin(&folders, RunId::new(clock(), 8))?;
    let end = next.earlier_bad_ends()?.pop().ok_or("no bad end")?;
    assert!(end.came_to_its_end());
    end.dismiss()?;
    assert_eq!(next.earlier_bad_ends()?.len(), 0);
    Ok(())
}

#[test]
fn work_that_was_lost_at_the_end_is_named_until_it_is_dismissed() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let run = Run::begin(&folders, RunId::new(clock(), 7))?;
    let lost = |file: &str, is_sure| LostWork {
        file: file.to_owned(),
        is_sure,
    };
    run.note_lost_work(&[lost("herd/a.bsn", true), lost("herd/b\n.bsn", false)])?;
    run.end_with_lost_work()?;
    drop(run);
    // The disk can be too full for the names.
    let run = Run::begin(&folders, RunId::new(clock(), 8))?;
    run.end_with_lost_work()?;
    drop(run);
    let next = Run::begin(&folders, RunId::new(clock(), 9))?;
    let ends = next.earlier_bad_ends()?;
    let found: Vec<_> = ends.iter().map(BadEnd::lost_work).collect();
    let files = [lost("herd/a.bsn", true), lost("herd/b .bsn", false)];
    assert_eq!(found, [Some(&[][..]), Some(&files[..])]);
    for end in ends {
        assert!(end.came_to_its_end());
        end.dismiss()?;
    }
    assert_eq!(next.earlier_bad_ends()?.len(), 0);
    Ok(())
}
