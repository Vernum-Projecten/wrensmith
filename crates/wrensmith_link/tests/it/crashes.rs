// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app goes on when the engine crashes or hangs (Q-12), and can leave the scene that
//! does it closed (Q-19).

use std::slice;
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::app::{AskError, Door, Engine, Gone, LastState, MeetError, News, Pulse};
use wrensmith_link::message::{
    CloseScene, Done, Input, KeepWork, Loaded, PixelSize, Refusal, UnsavedEdits, ViewSize,
    WorkFolder,
};
use wrensmith_project::{Build, Folders};

use crate::questions::Game;
use crate::stand_in::{Process, all_at_once, expected, hear, meet, within};
use crate::{LONG, Outcome};

#[test]
fn after_a_crash_the_next_engine_opens_the_same_and_can_leave_one_scene_closed() -> Outcome {
    let game = Game::new()?;
    let pixels = PixelSize::new(64, 32).ok_or("a size")?;
    let size = ViewSize::new(pixels, 2.0).ok_or("a scale")?;
    let (engine, process) = meet(Pulse::default())?;
    engine.input(Input::View { size });
    let folder = WorkFolder::new(std::env::temp_dir().canonicalize()?.join("recovery"))?;
    engine.ask(KeepWork { folder }, LONG).wait()?;
    assert_eq!(process.hear()?, "keeps work");
    game.open(&engine).wait()?;
    game.load(&engine, "one.bsn", LONG).wait()?;
    game.load(&engine, "two.bsn", LONG).wait()?;
    // A scene is a suspect until a picture shows it.
    let begin = Instant::now();
    while engine.state().suspects().next().is_some() {
        assert!(begin.elapsed() < LONG, "a picture shows the scene");
        thread::sleep(Duration::from_millis(1));
    }
    let crashing = game.load(&engine, "crash.bsn", LONG);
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
    let late = game.load(&engine, "three.bsn", LONG);
    assert_eq!(late.wait(), Err(AskError::Gone));
    assert_eq!(engine.state(), state, "what came too late is no suspect");

    let suspects: Vec<_> = state.suspects().cloned().collect();
    assert_eq!(suspects, [game.path("crash.bsn")]);
    assert_eq!(state.blamed(), None, "the engine had no time to say it");
    let (again, process) = meet(Pulse::default())?;
    let opened = within(LONG, again.open_again(&state, &suspects, LONG)).ok_or("in time")?;
    assert_eq!(process.hear()?, "keeps work");
    assert_eq!(opened.project, Some(Ok(Done::new())));
    let worked = Ok(Loaded::new(false));
    assert_eq!(opened.not_tried, []);
    let expected = [
        (game.path("one.bsn"), worked.clone()),
        (game.path("two.bsn"), worked),
    ];
    assert_eq!(opened.scenes, expected);
    let picture = within(LONG, again.next_picture())
        .flatten()
        .ok_or("a picture")?;
    assert_eq!(picture.size(), pixels, "the view has its size again");
    drop(again);
    assert!(process.finish()?.success());
    Ok(())
}

/// After a crash in the middle of several scenes nobody knows which one it was. Opening them
/// again finds it, also when it crashes the engine just after it worked.
#[test]
fn opening_again_finds_the_one_scene_that_crashes_the_engine() -> Outcome {
    for (bad, with_view) in [
        ("crash.bsn", true),
        ("crash.bsn", false),
        ("later.bsn", true),
    ] {
        let game = Game::new()?;
        let (engine, _process) = meet(Pulse::default())?;
        if with_view {
            let pixels = PixelSize::new(64, 32).ok_or("a size")?;
            let size = ViewSize::new(pixels, 1.0).ok_or("a scale")?;
            engine.input(Input::View { size });
        }
        let all = ["one.bsn", "two.bsn", bad, "three.bsn"].map(|name| game.path(name));
        // The app does not wait for the project either. Its answer still comes before the crash.
        let _opening = game.open(&engine);
        let _loading: Vec<_> = all_at_once(&engine, || {
            all.iter()
                .map(|scene| game.load(&engine, scene.as_str(), LONG))
                .collect()
        });
        let first = state_at_the_end(&engine)?;
        assert!(first.suspects().any(|scene| *scene == all[2]));
        assert!(first.scenes().eq(&all));

        let (engine, _process) = meet(Pulse::default())?;
        let opened = within(LONG, engine.open_again(&first, &[], LONG)).ok_or("in time")?;
        assert_eq!(opened.not_tried, [all[3].clone()]);
        let second = state_at_the_end(&engine)?;
        assert!(second.suspects().eq([&all[2]]), "{second:?}");
        assert!(second.scenes().eq(&all), "none is forgotten: {second:?}");

        let suspects: Vec<_> = second.suspects().cloned().collect();
        let (engine, process) = meet(Pulse::default())?;
        let again = engine.open_again(&second, &suspects, LONG);
        let opened = within(LONG, again).ok_or("in time")?;
        assert_eq!(opened.scenes.len(), 3);
        assert!(opened.scenes.iter().all(|(_, answer)| answer.is_ok()));
        assert!(engine.state().suspects().next().is_none());
        drop(engine);
        assert!(process.finish()?.success());
    }
    Ok(())
}

#[test]
fn opening_again_forgets_nothing_when_nobody_waits_for_it() -> Outcome {
    let (game, other) = (Game::new()?, Game::new()?);
    let last = game.last_state(&["one.bsn", "two.bsn"])?;
    let (engine, process) = meet(Pulse::default())?;
    // The engine is busy with a scene of another project, so it does not begin with this.
    other.open(&engine).wait()?;
    let busy = other.load(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    drop(engine.open_again(&last, &[], LONG));
    drop(busy);
    // An answer to something later, so the engine has said all about it.
    let scene = other.path("three.bsn");
    let later = engine
        .ask(
            CloseScene {
                scene,
                unsaved: UnsavedEdits::Keep,
            },
            LONG,
        )
        .wait();
    assert_eq!(later, Err(Refusal::SceneNotOpen.into()));
    let state = engine.state();
    assert_eq!(state.project(), last.project());
    assert!(state.scenes().eq(last.scenes()), "{state:?}");
    Ok(())
}

#[test]
fn opening_again_leaves_out_what_the_user_closed_meanwhile() -> Outcome {
    let game = Game::new()?;
    let last = game.last_state(&["one.bsn", "two.bsn"])?;
    let (engine, _process) = meet(Pulse::default())?;
    let again = engine.open_again(&last, &[], LONG);
    // Nobody waits for it yet, so it has only asked for the project.
    let scene = game.path("one.bsn");
    drop(
        engine
            .ask(
                CloseScene {
                    scene,
                    unsaved: UnsavedEdits::Keep,
                },
                LONG,
            )
            .wait(),
    );
    let opened = within(LONG, again).ok_or("in time")?;
    let two = game.path("two.bsn");
    assert_eq!(opened.scenes, [(two.clone(), Ok(Loaded::new(false)))]);
    assert!(engine.state().scenes().eq([&two]));
    Ok(())
}

#[test]
fn opening_again_stops_at_a_scene_that_takes_too_long() -> Outcome {
    let game = Game::new()?;
    let last = game.last_state(&["long.bsn", "two.bsn"])?;
    let (engine, process) = meet(Pulse::default())?;
    let again = engine.open_again(&last, &[], Duration::from_secs(2));
    let opened = within(LONG, again).ok_or("in time")?;
    let (long, two) = (game.path("long.bsn"), game.path("two.bsn"));
    assert_eq!(opened.scenes, [(long.clone(), Err(AskError::TimedOut))]);
    assert_eq!(opened.not_tried, slice::from_ref(&two));
    assert_eq!(process.hear()?, "loading");
    assert_eq!(process.hear()?, "cancelled");
    assert!(engine.state().scenes().eq([&long, &two]));
    Ok(())
}

/// Waits until the engine is gone, and returns what was open.
fn state_at_the_end(engine: &Engine) -> Result<LastState, Box<dyn std::error::Error>> {
    loop {
        if let News::Gone { how, state } = hear(engine)? {
            assert_eq!(how, Gone::Lost);
            return Ok(state);
        }
    }
}

#[test]
fn an_engine_that_is_killed_ends_every_question() -> Outcome {
    let game = Game::new()?;
    let (engine, mut process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    let hanging = game.load(&engine, "hang.bsn", LONG);
    let behind = game.load(&engine, "one.bsn", LONG);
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
    let hanging = game.load(&engine, "hang.bsn", LONG);
    assert_eq!(process.hear()?, "hanging");
    // An engine on a slow computer can be silent before, and answer again.
    while hear(&engine)? != News::Silent || !is_hanging(&engine) {}
    // Far more than all queues hold, and none of these calls may wait.
    for number in 0..100_000 {
        engine.input(Input::Focus {
            has: number % 2 == 0,
        });
    }
    let short = game.load(&engine, "one.bsn", Duration::from_millis(10));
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
    let pulse = Pulse {
        every: Duration::from_millis(5),
        patience: Duration::from_millis(500),
    };
    let game = Game::new()?;
    let (engine, process) = meet(pulse)?;
    game.open(&engine).wait()?;
    process.signal(rustix::process::Signal::STOP)?;
    let waiting = game.load(&engine, "one.bsn", LONG);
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
