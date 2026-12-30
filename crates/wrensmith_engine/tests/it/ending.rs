// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the engine ends, and what the app hears of it.

#![expect(
    clippy::needless_pass_by_value,
    reason = "Bevy hands a system its parameters by value"
)]

use std::env;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use bevy::app::{App, Update};
use bevy::ecs::change_detection::Res;
use bevy::ecs::error::BevyError;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::render::renderer::RenderDevice;
use bevy::tasks::block_on;
use wrensmith_link::app::{Gone, News};
use wrensmith_link::message::{End, Event, Input, Key, Leaving};

use crate::ENGINE;
use crate::app_side::{LONG, Outcome, Process, Running, let_in, press, start, view};
use crate::project::{Project, flat_scene};

const PART: &str = "WRENSMITH_ENGINE_PART";

/// The process that other tests start: the engine with something in it that goes wrong when a
/// key is pressed. On its own it does nothing.
#[test]
#[ignore = "other tests start it"]
fn plays_an_engine_with_a_mistake() -> Outcome {
    let Ok(part) = env::var(PART) else {
        return Ok(());
    };
    let ended = wrensmith_engine::run(move |app: &mut App| {
        match part.as_str() {
            "panics" => app.add_systems(Update, panic_on_a_key),
            "hangs" => app.add_systems(Update, hang_on_a_key),
            "loses the card" => app.add_systems(Update, lose_the_card_on_a_key),
            _ => app.add_systems(Update, fail_on_a_key),
        };
    });
    if ended == ExitCode::SUCCESS {
        Ok(())
    } else {
        Err("it ended badly".into())
    }
}

fn panic_on_a_key(keys: Res<ButtonInput<KeyCode>>) {
    assert!(!keys.just_pressed(KeyCode::KeyX), "a secret of the project");
}

/// A round that never ends, as a file that makes ever more things would cause.
fn hang_on_a_key(keys: Res<ButtonInput<KeyCode>>) {
    if keys.just_pressed(KeyCode::KeyX) {
        writeln!(std::io::stderr(), "it hangs").expect("the test reads this");
    }
    while keys.just_pressed(KeyCode::KeyX) {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn lose_the_card_on_a_key(keys: Res<ButtonInput<KeyCode>>, device: Res<RenderDevice>) {
    if keys.just_pressed(KeyCode::KeyX) {
        device.wgpu_device().destroy();
    }
}

fn fail_on_a_key(keys: Res<ButtonInput<KeyCode>>) -> Result<(), BevyError> {
    if keys.pressed(KeyCode::KeyX) {
        return Err("a secret of the project".into());
    }
    Ok(())
}

/// Gives this process the compiler for DirectX 12 that lies beside the engine, if there is one. It
/// lies in another folder and would need a minute more without it.
#[expect(clippy::disallowed_types, reason = "a test starts a process")]
fn use_compiler_beside_the_engine(process: &mut std::process::Command) {
    let folder = Path::new(ENGINE).parent().unwrap_or(Path::new(""));
    if !folder.join("dxcompiler.dll").is_file() {
        return;
    }
    let mut folders = vec![folder.to_owned()];
    folders.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    if let Ok(path) = env::join_paths(folders) {
        process.env("PATH", path).env("WGPU_DX12_COMPILER", "Dxc");
    }
}

fn start_with(part: &str) -> Outcome<Running> {
    let program = env::current_exe()?;
    let program = program.to_str().ok_or("the path of the test")?;
    let process = Process::start(program, |engine| {
        engine
            .args([
                "ending::plays_an_engine_with_a_mistake",
                "--exact",
                "--ignored",
            ])
            .arg("--nocapture")
            .env(PART, part);
        use_compiler_beside_the_engine(engine);
    })?;
    let running = let_in(process)?;
    let first = running.engine.input(view(64, 64, 1.0));
    running.wait_for_picture(first, |_| true)?;
    Ok(running)
}

fn press_x(running: &Running) {
    let key = Key::of("x").expect("a key");
    let (down, again) = (true, false);
    running.engine.input(Input::Key { key, down, again });
}

/// Our own lines in the log. A test program and a development build print more.
fn ours(log: &[String]) -> Vec<&String> {
    let is_ours = |line: &&String| line.contains(" wrensmith_engine::");
    log.iter().filter(is_ours).collect()
}

#[test]
fn after_a_panic_the_app_can_start_the_engine_again() -> Outcome {
    let running = start_with("panics")?;
    let project = Project::new()?;
    project.write("assets/a.bsn", flat_scene([1.0, 0.0, 0.0]))?;
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    press_x(&running);
    let Event::Problem { text, .. } = running.hear_problem("mistake")? else {
        return Err("no problem".into());
    };
    assert!(!text.as_str().contains("secret"));
    let News::Gone { how, state } = running.hear_end()? else {
        return Err("no end".into());
    };
    assert_eq!(how, Gone::Lost, "a goodbye would mean that all is well");
    let (status, log) = running.process.finish()?;
    assert_eq!(status.code(), Some(101));
    let log = ours(&log);
    assert!(
        log.iter().any(|line| line.contains("ending.rs")),
        "the place: {log:?}"
    );
    assert!(!log.iter().any(|line| line.contains("secret")), "{log:?}");
    let next = start(ENGINE)?;
    let size = next.engine.input(view(64, 64, 1.0));
    let began = Instant::now();
    let opened = block_on(next.engine.open_again(&state, &[], LONG));
    opened.project.ok_or("no project")??;
    let [(_, scene)] = opened.scenes.as_slice() else {
        return Err("not the scene that was open".into());
    };
    scene.clone()?;
    assert_eq!(
        next.engine.state().suspects().count(),
        0,
        "a picture proved it"
    );
    println!("opened again in {:?}", began.elapsed());
    next.wait_for_picture(size, |picture| {
        crate::app_side::is_red(crate::app_side::middle(picture))
    })?;
    Ok(())
}

#[test]
fn a_graphics_card_that_goes_away_ends_the_engine() -> Outcome {
    let running = start_with("loses the card")?;
    press_x(&running);
    running.hear_problem("graphics card")?;
    let News::Gone { how, .. } = running.hear_end()? else {
        return Err("no end".into());
    };
    assert_eq!(how, Gone::Lost);
    let (status, log) = running.process.finish()?;
    assert!(!status.success(), "{log:?}");
    Ok(())
}

#[test]
fn a_system_that_fails_does_not_end_the_engine() -> Outcome {
    let running = start_with("fails")?;
    press_x(&running);
    for down in [true, false] {
        let input = running.engine.input(press(down));
        running.wait_for_picture(input, |_| true)?;
    }
    running.engine.ask(End {}, LONG).wait()?;
    let (_, log) = running.process.finish()?;
    let log = ours(&log);
    let told = log
        .iter()
        .filter(|line| line.contains("fail_on_a_key"))
        .count();
    assert_eq!(told, 1, "once, and not for each picture: {log:?}");
    assert!(!log.iter().any(|line| line.contains("secret")), "{log:?}");
    Ok(())
}

#[test]
fn it_answers_and_says_goodbye_when_asked_to_end() -> Outcome {
    let running = start(ENGINE)?;
    let first = running.engine.input(view(320, 200, 1.0));
    running.wait_for_picture(first, |_| true)?;
    running.engine.ask(End {}, LONG).wait()?;
    let News::Gone { how, .. } = running.hear_end()? else {
        return Err("no end".into());
    };
    assert_eq!(how, Gone::Left(Leaving::Asked));
    let (status, log) = running.process.finish()?;
    assert!(status.success(), "{log:?}");
    Ok(())
}

#[test]
fn it_ends_when_the_app_leaves() -> Outcome {
    let running = start(ENGINE)?;
    let first = running.engine.input(view(320, 200, 1.0));
    running.wait_for_picture(first, |_| true)?;
    drop(running.engine);
    running.process.finish()?;
    Ok(())
}

#[test]
fn a_busy_engine_ends_soon_after_its_app() -> Outcome {
    let running = start_with("hangs")?;
    press_x(&running);
    running.process.wait_for_line("it hangs")?;
    // The user moves the pointer on, and the engine takes none of it.
    for step in 0..2000_u16 {
        running
            .engine
            .input(crate::app_side::pointer(f32::from(step), 1.0));
    }
    let left = Instant::now();
    drop(running.engine);
    let (status, _) = running.process.finish()?;
    assert!(!status.success(), "it did not end by itself");
    let took = left.elapsed();
    assert!(
        took < std::time::Duration::from_secs(10),
        "it took {took:?}"
    );
    Ok(())
}

/// Counts the tests that need a process which only another process can end.
static ORPHANS: AtomicU32 = AtomicU32::new(0);

/// The app is killed and says nothing. This process plays the app, and starts itself for that.
#[test]
fn it_ends_when_the_app_is_killed() -> Outcome {
    let number = ORPHANS.fetch_add(1, Ordering::Relaxed);
    let told = tempfile::tempdir()?;
    let file = told.path().join(format!("engine-{number}"));
    let program = env::current_exe()?;
    let program = program.to_str().ok_or("the path of the test")?;
    let mut app = Process::start(program, |app| {
        app.args(["ending::plays_an_app", "--exact", "--ignored"])
            .env(PART, &file);
    })?;
    let start = Instant::now();
    let log = loop {
        if let Ok(log) = std::fs::read_to_string(&file)
            && log.contains("joined Wrensmith")
        {
            break log;
        }
        assert!(
            start.elapsed() < LONG,
            "the app that is played starts no engine"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(!log.contains("the engine ends"));
    app.kill()?;
    while !std::fs::read_to_string(&file)?.contains("the engine ends: Gone") {
        assert!(start.elapsed() < LONG, "the engine stays without its app");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Ok(())
}

/// Starts an engine that writes its log to a file, and waits to be killed.
#[test]
#[ignore = "another test starts it"]
fn plays_an_app() -> Outcome {
    let Some(file) = env::var_os(PART) else {
        return Ok(());
    };
    let log = std::fs::File::create(file)?;
    let running = let_in(Process::start(ENGINE, |engine| {
        engine.stderr(log);
    })?)?;
    loop {
        drop(running.engine.news());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
