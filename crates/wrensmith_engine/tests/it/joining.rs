// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the engine and the app find each other.

use std::env;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use wrensmith_link::app::{Door, MeetError, News};
use wrensmith_link::engine::Abilities;
use wrensmith_link::message::Leaving;
use wrensmith_project::{Build, Folders};

use crate::ENGINE;
use crate::app_side::{LONG, Outcome, Process, expected, let_in, start};

#[test]
fn the_engine_says_what_it_is() -> Outcome {
    let running = start(ENGINE)?;
    let introduction = running.engine.introduction();
    assert_eq!(introduction.bevy.to_string(), wrensmith_engine::BEVY);
    assert_eq!(introduction.engine.to_string(), env!("CARGO_PKG_VERSION"));
    assert_eq!(introduction.abilities, Abilities::all());
    Ok(())
}

/// The compiler for DirectX 12 beside the engine has to be the one that it uses. When that one cannot be
/// loaded, the engine takes the slow one of Windows, and every other test still passes.
///
/// `WRENSMITH_COMPILER` is what a check wants, so that a file in the wrong folder is noticed too.
#[test]
fn the_engine_uses_the_compiler_beside_it_and_says_so() -> Outcome {
    let process = Process::start(ENGINE, |engine| {
        if cfg!(windows) {
            engine.env("WGPU_BACKEND", "dx12");
        }
    })?;
    let running = let_in(process)?;
    let line = running
        .process
        .wait_for_line("the engine draws with this")?;
    let is_there = Path::new(ENGINE).with_file_name("dxcompiler.dll").is_file();
    let beside = match (cfg!(windows), is_there) {
        (true, true) => "dxcompiler.dll",
        (true, false) => "FXC",
        (false, _) => "the driver",
    };
    let wanted = env::var("WRENSMITH_COMPILER").unwrap_or_else(|_| beside.into());
    assert!(line.contains(&format!("compiler=\"{wanted}\"")), "{line}");
    Ok(())
}

#[test]
fn without_an_app_it_ends_with_a_reason() -> Outcome {
    let nobody = Process::start(ENGINE, |engine| {
        engine.stdin(Stdio::null());
    })?;
    let mut silent = Process::start(ENGINE, |_| {})?;
    silent.close_input();
    for process in [nobody, silent] {
        let (status, log) = process.finish()?;
        assert!(!status.success());
        let said = log
            .iter()
            .any(|line| line.contains("Only Wrensmith can start"));
        assert!(said, "{log:?}");
    }
    Ok(())
}

#[test]
fn it_ends_when_the_app_is_gone_before_it_came() -> Outcome {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    let mut process = Process::start(ENGINE, |_| {})?;
    process.invite(&door)?;
    drop(door);
    let (status, log) = process.finish()?;
    assert!(!status.success());
    assert!(
        log.iter()
            .any(|line| line.contains("cannot join Wrensmith")),
        "{log:?}"
    );
    Ok(())
}

#[test]
fn a_project_with_another_bevy_gets_no_engine() -> Outcome {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    let mut process = Process::start(ENGINE, |_| {})?;
    process.invite(&door)?;
    let mut wants = expected();
    wants.bevy = "0.21.0".parse()?;
    let met = door.wait(&wants, LONG);
    assert!(matches!(met, Err(MeetError::OtherBevy { .. })), "{met:?}");
    let (status, log) = process.finish()?;
    assert!(!status.success());
    assert!(
        log.iter().any(|line| line.contains("another Bevy")),
        "{log:?}"
    );
    Ok(())
}

#[test]
fn without_a_graphics_card_it_says_so_and_ends() -> Outcome {
    // The engine is built without OpenGL, so nothing can draw. A computer without a driver looks
    // the same to Bevy.
    let process = Process::start(ENGINE, |engine| {
        engine.env("WGPU_BACKEND", "gl");
    })?;
    let running = let_in(process)?;
    let News::Gone { how, .. } = running.hear_end()? else {
        return Err("no end".into());
    };
    assert_eq!(how, wrensmith_link::app::Gone::Left(Leaving::NoGraphics));
    let (status, log) = running.process.finish()?;
    assert!(!status.success());
    assert!(
        log.iter().any(|line| line.contains("no graphics card")),
        "{log:?}"
    );
    Ok(())
}

#[test]
fn an_engine_that_rests_still_answers() -> Outcome {
    let running = start(ENGINE)?;
    // Longer than it stays quick, and longer than the app waits for a sign of life.
    let quiet = std::time::Instant::now();
    while quiet.elapsed() < Duration::from_secs(7) {
        if let Some(news) = running.engine.news() {
            assert!(
                !matches!(news, News::Silent | News::Gone { .. }),
                "{news:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        running.try_load("assets/a.bsn").is_err(),
        "no project is open"
    );
    Ok(())
}
