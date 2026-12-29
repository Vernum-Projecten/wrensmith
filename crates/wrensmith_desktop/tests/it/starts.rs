// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A second process hands over to the first, whatever state that one is in (DSK-14).

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use wrensmith_desktop::start::{Incoming, Request, Start, StartError};
use wrensmith_project::{Build, Folders};

use crate::other_process::{Other, tell, wait};
use crate::{LONG, Outcome};

/// Starts as an app does that needs no permission to come to the front.
fn start(
    folders: &Folders,
    request: &Request,
    limit: Duration,
    on_request: impl Fn(Incoming) + Send + Sync + 'static,
) -> Result<Start, StartError> {
    wrensmith_desktop::start::start(folders, request, limit, |_| {}, on_request)
}

pub(crate) fn is_the_first(folders: &Folders) -> Outcome {
    let started = start(folders, &Request::default(), LONG, |incoming| {
        if let Some(request) = incoming.take() {
            let paths: Vec<_> = request.paths().collect();
            // The test fails by itself when it hears nothing.
            drop(tell(&format!("{paths:?}")));
        }
    })?;
    assert!(matches!(started, Start::First(_)));
    tell("ready")?;
    wait()?;
    Ok(())
}

pub(crate) fn hangs_as_the_first(folders: &Folders) -> Outcome {
    let started = start(folders, &Request::default(), LONG, |incoming| {
        // Like an interface thread that never gets to it.
        std::thread::park_timeout(LONG);
        drop(incoming);
    })?;
    assert!(matches!(started, Start::First(_)));
    tell("ready")?;
    wait()?;
    Ok(())
}

#[test]
fn a_second_process_hands_over_its_project() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let mut other = Other::start("is_the_first", around.path())?;
    assert_eq!(other.hear()?, "ready");
    let project = around.path().join("my game");
    let request = Request::open([project.clone()])?;
    let started = start(&folders, &request, LONG, |_| {})?;
    let Start::HandedOver { process } = started else {
        return Err(format!("{started:?}").into());
    };
    assert_ne!(process, std::process::id());
    assert_eq!(other.hear()?, format!("{:?}", [project]));
    let (status, errors) = other.finish()?;
    assert!(status.success(), "{errors}");
    Ok(())
}

#[test]
fn a_crash_of_the_first_does_not_block_the_next() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    for address_is_left in [true, false, true] {
        let mut other = Other::start("is_the_first", around.path())?;
        assert_eq!(other.hear()?, "ready");
        other.kill()?;
        let left = around.path().join("data/start/address.json");
        assert!(left.exists(), "the crash left the address behind");
        if !address_is_left {
            fs::remove_file(&left)?;
        }
        let started = start(&folders, &Request::default(), LONG, |_| {})?;
        assert!(matches!(started, Start::First(_)), "{started:?}");
        // The old socket did not push the new one to another place.
        if cfg!(unix) {
            assert!(fs::read_to_string(&left)?.contains("start/socket"));
        }
    }
    Ok(())
}

fn no_answer_in_time(folders: &Folders) -> Outcome {
    let limit = Duration::from_millis(500);
    let before = Instant::now();
    let request = Request::open([PathBuf::from("game")])?;
    let started = start(folders, &request, limit, |_| {})?;
    assert!(matches!(started, Start::NoAnswer { process: Some(_) }));
    assert!(before.elapsed() < limit * 6);
    Ok(())
}

#[test]
fn a_first_process_that_hangs_is_told_in_time() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let mut other = Other::start("hangs_as_the_first", around.path())?;
    assert_eq!(other.hear()?, "ready");
    no_answer_in_time(&folders)?;
    other.kill()?;
    Ok(())
}

/// The whole process stands still, as after a stop signal or while the computer swaps.
#[cfg(unix)]
#[test]
fn a_first_process_that_is_frozen_is_told_in_time() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let mut other = Other::start("is_the_first", around.path())?;
    assert_eq!(other.hear()?, "ready");
    other.freeze()?;
    no_answer_in_time(&folders)?;
    other.kill()?;
    Ok(())
}

#[test]
fn many_starts_at_once_make_one_app() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut others = Vec::new();
    for _ in 0..5 {
        others.push(Other::start("is_the_first", around.path())?);
    }
    // The first one says that it is ready, and stays. The step of the others fails.
    let mut ready = Vec::new();
    for mut other in others {
        if other.hear().is_ok() {
            ready.push(other);
        } else {
            other.finish()?;
        }
    }
    let firsts = ready.len();
    for other in ready {
        other.kill()?;
    }
    assert_eq!(firsts, 1);
    Ok(())
}
