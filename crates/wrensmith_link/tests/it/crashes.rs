// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app goes on when the engine crashes or hangs (Q-12), and knows which scene did it (Q-19).

use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::app::{AskError, Door, Engine, Gone, MeetError, News, Pulse};
use wrensmith_link::message::{Input, PixelSize, ViewSize};
use wrensmith_project::{Build, Folders};

use crate::questions::{Game, scene, show};
use crate::stand_in::{Process, expected, hear, meet, within};
use crate::{LONG, Outcome};

#[test]
fn a_crash_names_the_scene_that_the_engine_was_opening() -> Outcome {
    let game = Game::new()?;
    let pixels = PixelSize::new(64, 32).ok_or("a size")?;
    let size = ViewSize::new(pixels, 2.0).ok_or("a scale")?;
    let (engine, process) = meet(Pulse::default())?;
    engine.input(Input::View { size });
    game.open(&engine).wait()?;
    show(&engine, "one.bsn", LONG).wait()?;
    show(&engine, "two.bsn", LONG).wait()?;
    // A scene is a suspect until a picture shows it.
    let begin = Instant::now();
    while engine.state().suspects().next().is_some() {
        assert!(begin.elapsed() < LONG, "a picture shows the scene");
        thread::sleep(Duration::from_millis(1));
    }
    let crashing = show(&engine, "crash.bsn", LONG);
    assert_eq!(process.hear()?, "crashing");
    assert_eq!(crashing.wait(), Err(AskError::Gone));
    let News::Gone { how, state } = hear(&engine)? else {
        return Err("the engine is gone".into());
    };
    assert_eq!(how, Gone::Lost);
    assert!(!process.finish()?.success());
    // The interface can still use the old engine without harm.
    engine.input(Input::Focus { has: true });
    assert_eq!(game.open(&engine).wait(), Err(AskError::Gone));
    let late = show(&engine, "three.bsn", LONG);
    assert_eq!(late.wait(), Err(AskError::Gone));
    assert_eq!(engine.state(), state, "what came too late is no suspect");

    let suspects: Vec<_> = state.suspects().cloned().collect();
    assert_eq!(suspects, [scene("crash.bsn")]);
    assert_eq!(state.blamed(), None, "the engine had no time to say it");
    Ok(())
}

#[test]
fn an_engine_that_is_killed_ends_every_question() -> Outcome {
    let game = Game::new()?;
    let (engine, mut process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    let hanging = show(&engine, "hang.bsn", LONG);
    let behind = show(&engine, "one.bsn", LONG);
    assert_eq!(process.hear()?, "hanging");
    process.kill()?;
    assert_eq!(hanging.wait(), Err(AskError::Gone));
    assert_eq!(behind.wait(), Err(AskError::Gone));
    assert!(matches!(
        hear(&engine)?,
        News::Gone {
            how: Gone::Lost,
            ..
        }
    ));
    assert_eq!(within(LONG, engine.next_picture()), Some(None));
    Ok(())
}

#[test]
fn an_engine_that_hangs_is_noticed_and_nobody_waits_for_it() -> Outcome {
    let game = Game::new()?;
    let pulse = Pulse {
        every: Duration::from_millis(5),
        patience: Duration::from_millis(200),
    };
    let (engine, mut process) = meet(pulse)?;
    game.open(&engine).wait()?;
    let hanging = show(&engine, "hang.bsn", LONG);
    assert_eq!(process.hear()?, "hanging");
    // An engine on a slow computer can be silent before, and answer again.
    while hear(&engine)? != News::Silent || !is_hanging(&engine) {}
    // Far more than all queues hold, and none of these calls may wait.
    for number in 0..100_000 {
        engine.input(Input::Focus {
            has: number % 2 == 0,
        });
    }
    let short = show(&engine, "one.bsn", Duration::from_millis(10));
    assert_eq!(short.wait(), Err(AskError::TimedOut));
    process.kill()?;
    assert_eq!(hanging.wait(), Err(AskError::Gone));
    Ok(())
}

/// Whether the engine has a scene that it does not finish.
fn is_hanging(engine: &Engine) -> bool {
    engine.state().suspects().next().is_some()
}

#[cfg(unix)]
#[test]
fn an_engine_that_the_system_stopped_is_silent_and_goes_on_later() -> Outcome {
    use wrensmith_link::message::Loaded;
    let pulse = Pulse {
        every: Duration::from_millis(5),
        patience: Duration::from_millis(500),
    };
    let game = Game::new()?;
    let (engine, process) = meet(pulse)?;
    game.open(&engine).wait()?;
    process.signal(rustix::process::Signal::STOP)?;
    let waiting = show(&engine, "one.bsn", LONG);
    while hear(&engine)? != News::Silent {}
    process.signal(rustix::process::Signal::CONT)?;
    while hear(&engine)? != News::Answering {}
    assert_eq!(waiting.wait(), Ok(Loaded::new(false)));
    Ok(())
}

#[test]
fn an_engine_that_dies_before_it_comes_in_does_not_keep_the_app_waiting() -> Outcome {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    let stopper = door.stopper();
    let process = Process::start("dies at once")?;
    let watch = thread::spawn(move || {
        let ended = process.finish();
        stopper.stop();
        ended
    });
    let waited = door.wait(&expected(Pulse::default()), LONG);
    assert!(matches!(waited, Err(MeetError::Stopped)));
    assert!(!watch.join().expect("no panic")?.success());
    Ok(())
}
