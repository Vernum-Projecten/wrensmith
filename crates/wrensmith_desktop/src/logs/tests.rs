// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! These stand in the crate, because only events of our own modules are written.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use proptest::prelude::{ProptestConfig, any, prop, prop_assert, proptest};
use tracing::Level;
use wrensmith_project::{Build, Folders, Surroundings, System};

use tracing_log::LogTracer;
use tracing_log::log::{self, Log as _};

use super::events::is_our_crate;
use super::worker::tidy;
use super::{LogOptions, LogProblem, Logs};
use crate::About;
use crate::home::HomeHider;
use crate::run::{RunId, files_of_runs, log_name, report_name};

type Outcome = Result<(), Box<dyn Error>>;

const PATIENCE: Duration = Duration::from_secs(10);

fn clock() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(1_798_539_302_123)
}

fn about() -> About {
    About {
        version: "1.2.3".to_owned(),
        build: Build::Release,
        system: "TestOS 5".to_owned(),
    }
}

fn options() -> LogOptions {
    LogOptions {
        clock,
        ..LogOptions::new(Build::Release)
    }
}

fn run(process: u32) -> RunId {
    RunId::new(clock(), process)
}

/// Returns all text in the log files, the oldest first.
fn written(folders: &Folders) -> io::Result<String> {
    let files = files_of_runs(folders.logs())?;
    files.iter().map(|f| fs::read_to_string(&f.path)).collect()
}

fn total(folder: &Path) -> io::Result<u64> {
    Ok(files_of_runs(folder)?.iter().map(|file| file.size).sum())
}

#[test]
fn only_our_own_events_are_written() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    tracing::subscriber::with_default(events, || {
        tracing::info!(files = 3, "saved");
        tracing::debug!("too much detail");
        tracing::warn!(target: "gpui", "content of a library");
        tracing::info!(target: "wrensmiths", "content of a stranger");
    });
    logs.flusher().flush(PATIENCE);
    assert_eq!(logs.problem(), None);
    assert_eq!(
        written(&folders)?,
        "Wrensmith 1.2.3 (release) on TestOS 5\n2026-12-29T10:15:02.123Z  INFO wrensmith_desktop::logs::tests: saved files=3\n"
    );
    Ok(())
}

/// The words of a library can be anything, such as a path or a key.
#[test]
fn an_error_of_a_library_says_where_and_never_what() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    let record = |file, line| {
        LogTracer::new().log(
            &log::Record::builder()
                .level(log::Level::Error)
                .target("secret-of-a-target")
                .file(file)
                .line(line)
                .args(format_args!("my-secret-game"))
                .build(),
        );
    };
    tracing::subscriber::with_default(events, || {
        for _ in 0..3 {
            record(
                Some("C:\\Users\\ann\\.cargo\\registry\\src\\index\\gpui-0.3.0\\src\\app\\list.rs"),
                Some(382),
            );
        }
        record(Some("/home/ann/build.rs"), Some(7));
        tracing::error!(target: "gpui", key = "my-secret-game", "my-secret-game");
    });
    logs.flusher().flush(PATIENCE);
    let text = written(&folders)?;
    let lines: Vec<_> = text.lines().skip(1).collect();
    let start = "2026-12-29T10:15:02.123Z ERROR a library reported an error at";
    assert_eq!(lines.len(), 3, "{text}");
    assert_eq!(lines[0], format!("{start} gpui-0.3.0/src/app/list.rs:382"));
    assert_eq!(lines[1], format!("{start} build.rs:7"));
    assert!(lines[2].starts_with(&format!("{start} wrensmith_desktop/src/logs/tests.rs:")));
    assert!(!text.contains("secret") && !text.contains("ann"), "{text}");
    Ok(())
}

#[test]
fn our_crates_are_known_by_name() {
    for (path, ours) in [
        ("wrensmith", true),
        ("wrensmith::menus", true),
        ("wrensmith_desktop::logs", true),
        ("wrensmiths", false),
        ("gpui::wrensmith", false),
        ("", false),
    ] {
        assert_eq!(is_our_crate(path), ours, "{path}");
    }
}

#[test]
fn dropping_the_logs_writes_the_last_lines() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    tracing::subscriber::with_default(events, || {
        for number in 0..500 {
            tracing::info!(number, "line");
        }
    });
    drop(logs);
    let text = written(&folders)?;
    assert!(text.contains("number=499"));
    assert_eq!(text.lines().count(), 501);
    Ok(())
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_a_log() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    tracing::subscriber::with_default(events, || tracing::info!("line"));
    drop(logs);
    let file = folders.logs().join(log_name(&run(1), 1));
    assert_eq!(fs::metadata(file)?.permissions().mode() & 0o777, 0o600);
    assert_eq!(
        fs::metadata(folders.logs())?.permissions().mode() & 0o777,
        0o700
    );
    Ok(())
}

#[test]
fn files_stay_inside_both_limits_and_the_oldest_go() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    fs::create_dir_all(folders.logs())?;
    let old = RunId::new(SystemTime::UNIX_EPOCH, 9);
    let old_log = folders.logs().join(log_name(&old, 1));
    let old_report = folders.logs().join(report_name(&old, 1));
    let stranger = folders.logs().join("notes.txt");
    for path in [&old_log, &old_report, &stranger] {
        fs::write(path, vec![b'x'; 3000])?;
    }
    let options = LogOptions {
        largest_file: 1000,
        largest_total: 5000,
        ..options()
    };
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options);
    tracing::subscriber::with_default(events, || {
        for number in 0..200 {
            tracing::info!(number, "a line of the log");
            logs.flusher().flush(PATIENCE);
            assert!(total(folders.logs()).unwrap() <= 6000);
        }
    });
    let files = files_of_runs(folders.logs())?;
    assert!(files.iter().all(|file| file.size <= 1000));
    assert!(total(folders.logs())? <= 5000);
    assert!(!old_log.exists() && !old_report.exists());
    assert!(stranger.exists());
    let text = written(&folders)?;
    assert!(text.contains("number=199") && !text.contains("number=0\n"));
    Ok(())
}

/// The clock can jump back, and then files of earlier runs look newer than this one.
#[test]
fn files_of_this_run_go_last_after_a_wrong_clock() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    fs::create_dir_all(folders.logs())?;
    let later = RunId::new(clock() + Duration::from_hours(100_000), 9);
    for number in 1..=3 {
        fs::write(
            folders.logs().join(log_name(&later, number)),
            vec![b'x'; 1000],
        )?;
        fs::write(
            folders.logs().join(report_name(&later, number)),
            vec![b'x'; 1000],
        )?;
    }
    let options = LogOptions {
        largest_file: 1000,
        largest_total: 7000,
        ..options()
    };
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options);
    let count = |of: &RunId| -> io::Result<usize> {
        let files = files_of_runs(folders.logs())?;
        Ok(files.iter().filter(|file| file.run == *of).count())
    };
    let mut most = 0;
    tracing::subscriber::with_default(events, || {
        for number in 0..200 {
            tracing::info!(number, "a line of the log");
            logs.flusher().flush(PATIENCE);
            let own = count(&run(1)).unwrap();
            assert!(own >= most || count(&later).unwrap() == 0);
            most = own;
        }
    });
    assert_eq!(count(&later)?, 0);
    assert!(written(&folders)?.contains("number=199"));
    Ok(())
}

#[test]
fn a_folder_that_cannot_be_written_does_not_stop_the_app() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    // A file stands where the folder should be.
    fs::write(folders.logs(), "in the way")?;
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    tracing::subscriber::with_default(events, || {
        for number in 0..3 {
            tracing::info!(number, "lost");
        }
        logs.flusher().flush(PATIENCE);
        assert!(matches!(logs.problem(), Some(LogProblem(_))));

        fs::remove_file(folders.logs()).unwrap();
        tracing::info!("found");
        logs.flusher().flush(PATIENCE);
    });
    assert_eq!(logs.problem(), None);
    let text = written(&folders)?;
    assert!(text.contains("3 lines are missing here\n"), "{text}");
    assert!(text.contains("found") && !text.contains("number="));
    Ok(())
}

/// A disk without room. Linux has a device that behaves like one.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_does_not_stop_the_app_and_makes_one_file() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    fs::create_dir_all(folders.logs())?;
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    std::os::unix::fs::symlink("/dev/full", folders.logs().join(log_name(&run(1), 1)))?;
    tracing::subscriber::with_default(events, || {
        for number in 0..200 {
            tracing::info!(number, "line");
        }
    });
    logs.flusher().flush(PATIENCE);
    assert!(fs::read_dir(folders.logs())?.count() <= 2);
    Ok(())
}

#[test]
fn the_name_of_the_user_is_left_out() -> Outcome {
    let around = tempfile::tempdir()?;
    let home = around.path().join("ann");
    let folders = Folders::find(
        Build::Release,
        &Surroundings {
            system: System::Linux,
            home: Some(home.clone()),
            temporary: around.path().to_owned(),
            variables: std::collections::BTreeMap::new(),
        },
    );
    // Windows has no Linux paths, so there is no such home to find.
    let Ok(folders) = folders else {
        return Ok(());
    };
    let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
    tracing::subscriber::with_default(events, || {
        tracing::info!(path = %home.join("game").display(), "open");
    });
    drop(logs);
    let text = written(&folders)?;
    assert!(text.contains("path=~/game"), "{text}");
    Ok(())
}

#[test]
fn a_flush_without_a_reader_ends() {
    let (sender, _receiver) = std::sync::mpsc::sync_channel(0);
    super::LogFlusher(sender).flush(Duration::from_millis(20));
}

#[test]
fn the_usual_limits_hold() {
    let options = LogOptions::new(Build::Release);
    assert_eq!(options.level, Level::INFO);
    assert!(options.largest_file < options.largest_total);
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// Any event becomes one line of limited length.
    #[test]
    fn an_event_is_one_line(text in any::<String>(), bytes in prop::collection::vec(any::<u8>(), 0..64), repeat in 1..400_usize) {
        let event = [text.repeat(repeat).into_bytes(), bytes].concat();
        let line = tidy(&event, &HomeHider::default());
        prop_assert!(line.ends_with('\n'));
        prop_assert!(line.matches('\n').count() == 1);
        prop_assert!(line.len() < 9000);
    }
}

#[test]
fn a_log_is_only_there_when_a_line_reached_it() -> Outcome {
    let around = tempfile::tempdir()?;
    for (name, can_be_written) in [("yes", true), ("no", false)] {
        let folders = Folders::inside(&around.path().join(name), Build::Release);
        if !can_be_written {
            let around = folders.logs().parent().ok_or("no parent")?;
            fs::create_dir_all(around)?;
            fs::write(folders.logs(), "in the way")?;
        }
        let (logs, events) = Logs::open(&folders, &run(1), &about(), options());
        assert!(!logs.is_saved(PATIENCE), "{name}");
        tracing::subscriber::with_default(events, || tracing::info!("line"));
        assert_eq!(logs.is_saved(PATIENCE), can_be_written, "{name}");
    }
    Ok(())
}
