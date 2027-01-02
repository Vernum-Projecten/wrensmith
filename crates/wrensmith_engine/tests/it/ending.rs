// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the engine ends, and what the app hears of it.

#![expect(
    clippy::needless_pass_by_value,
    reason = "Bevy hands a system its parameters by value"
)]

use std::env;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bevy::app::{App, Startup, Update};
use bevy::asset::AssetApp as _;
use bevy::ecs::change_detection::Res;
use bevy::ecs::component::Component;
use bevy::ecs::error::BevyError;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::message::MessageReader;
use bevy::ecs::name::Name;
use bevy::ecs::query::With;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::Query;
use bevy::ecs::world::{DeferredWorld, World};
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{Reflect, TypePath as _};
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};
use bevy::render::renderer::RenderDevice;
use bevy::transform::components::Transform;
use bevy::window::CursorMoved;
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};
use wrensmith_link::app::{AskError, Gone, News};
use wrensmith_link::message::{End, Event, FollowDrag, Input, Key, Leaving};

use crate::ENGINE;
use crate::app_side::{
    LONG, Outcome, Process, Running, is_red, let_in, middle, pointer, press, start, view,
};
use crate::net;
use crate::project::{Project, flat_scene, scene};

const PART: &str = "WRENSMITH_ENGINE_PART";

/// The process that other tests start: the engine with a system of a game in it, or with something that goes wrong
/// when a key is pressed. On its own it does nothing.
#[test]
#[ignore = "other tests start it"]
fn plays_an_engine_with_a_mistake() -> Outcome {
    let Ok(part) = env::var(PART) else {
        return Ok(());
    };
    let ended = wrensmith_engine::run(move |app: &mut App| {
        match part.as_str() {
            "panics" => app.add_systems(Update, panic_on_a_key),
            "panics over a thing" => app.register_type::<Trap>(),
            "moves things" => app.add_systems(Update, lift_the_left_things),
            "tells its folder" => app.add_systems(Startup, tell_folder),
            "never reads to the end" => app
                .register_asset_loader(net::Endless)
                .register_asset_loader(net::Slow),
            "is hungry" => app.register_asset_loader(net::Hungry),
            "hangs" => app.add_systems(Update, hang_on_a_key),
            "asks too much of the card" => app.add_systems(Update, ask_too_much),
            "asks too much of the card and panics" => {
                app.add_systems(Update, (ask_too_much, panic_after_asking).chain())
            }
            "loses the card" => app.add_systems(Update, lose_the_card_on_a_key),
            "loses the card and aborts" => app.add_systems(Update, lose_the_card_and_abort),
            _ => app.add_systems(Update, fail_on_a_key),
        };
    });
    if ended == ExitCode::SUCCESS {
        Ok(())
    } else {
        Err("it ended badly".into())
    }
}

/// How high a game lifts things. No scene of the tests has this number.
pub(crate) const LIFTED: f32 = 1.125;

/// A system of a game that holds on to what it does, also after an edit puts a thing elsewhere.
fn lift_the_left_things(mut things: Query<&mut Transform, With<Name>>) {
    for mut thing in &mut things {
        // Each change draws a picture, so this leaves a thing alone that is up already.
        if thing.translation.x < 0.0 && thing.translation.y < LIFTED {
            thing.translation.y = LIFTED;
        }
    }
}

fn panic_on_a_key(keys: Res<ButtonInput<KeyCode>>) {
    assert!(!keys.just_pressed(KeyCode::KeyX), "a secret of the project");
}

/// Something in a scene that Bevy cannot put into the world.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default)]
#[component(on_insert = spring)]
struct Trap;

fn spring(_: DeferredWorld<'_>, _: HookContext) {
    panic!("a secret of the project");
}

fn tell_folder() {
    let folder = env::current_dir().expect("a folder");
    writeln!(std::io::stderr(), "it works in {}", folder.display()).expect("the test reads this");
}

/// A round that never ends, as a file that makes ever more things would cause.
fn hang_on_a_key(keys: Res<ButtonInput<KeyCode>>) {
    if keys.just_pressed(KeyCode::KeyX) {
        writeln!(std::io::stderr(), "it hangs").expect("the test reads this");
    }
    while keys.just_pressed(KeyCode::KeyX) {
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn lose_the_card_on_a_key(keys: Res<ButtonInput<KeyCode>>, device: Res<RenderDevice>) {
    if keys.just_pressed(KeyCode::KeyX) {
        device.wgpu_device().destroy();
    }
}

/// Ends the process while a panic clears up, as Rust does when something panics again. Bevy does
/// that when the card goes away at a bad moment. No other system runs beside this one, so only the
/// thread that hands over the pictures could still tell the reason by luck.
fn lose_the_card_and_abort(world: &mut World) {
    struct Clumsy;
    impl Drop for Clumsy {
        fn drop(&mut self) {
            if std::thread::panicking() {
                std::process::abort();
            }
        }
    }
    let keys = world.resource::<ButtonInput<KeyCode>>();
    if keys.just_pressed(KeyCode::KeyX) {
        let _clumsy = Clumsy;
        world.resource::<RenderDevice>().wgpu_device().destroy();
        assert!(keys.just_released(KeyCode::KeyX), "the card is gone");
    }
}

/// When the pointer moves, because nothing is drawn for that.
///
/// Bevy listens for mistakes in a shader on the thread that makes it, and that thread can run this
/// system meanwhile. So this one comes from a thread of its own. Without the feature `std` of wgpu,
/// Bevy would take it for a mistake in the shader, and nobody would hear of it.
fn ask_too_much(mut moves: MessageReader<CursorMoved>, device: Res<RenderDevice>) {
    if moves.read().next().is_none() {
        return;
    }
    let too_much = TextureDescriptor {
        label: None,
        size: Extent3d {
            width: 1_000_000,
            height: 1_000_000,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    std::thread::scope(|scope| {
        scope.spawn(|| device.create_texture(&too_much));
    });
}

/// Something can break because of what the card refused, before the main loop hears of that.
fn panic_after_asking(mut moves: MessageReader<CursorMoved>) {
    assert!(moves.read().next().is_none(), "there is no texture");
}

fn fail_on_a_key(keys: Res<ButtonInput<KeyCode>>) -> Result<(), BevyError> {
    if keys.pressed(KeyCode::KeyX) {
        return Err("a secret of the project".into());
    }
    Ok(())
}

#[expect(clippy::disallowed_types, reason = "a test starts a process")]
pub(crate) fn start_part(
    part: &str,
    prepare: impl FnOnce(&mut std::process::Command),
) -> Outcome<Process> {
    let program = env::current_exe()?;
    let program = program.to_str().ok_or("the path of the test")?;
    Ok(Process::start(program, |engine| {
        engine
            .args([
                "ending::plays_an_engine_with_a_mistake",
                "--exact",
                "--ignored",
            ])
            .arg("--nocapture")
            .env(PART, part);
        prepare(engine);
    })?)
}

fn start_with(part: &str) -> Outcome<Running> {
    let running = let_in(start_part(part, |_| {})?)?;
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
    assert_eq!(state.reached(), Some(&scene("assets/a.bsn")));
    next.open(&project)?;
    next.load("assets/a.bsn")?;
    println!("opened again in {:?}", began.elapsed());
    next.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    Ok(())
}

#[test]
fn a_graphics_card_that_goes_away_ends_the_engine() -> Outcome {
    says_that_the_card_is_gone("loses the card")
}

#[test]
fn the_reason_comes_before_a_panic_that_nothing_can_catch() -> Outcome {
    says_that_the_card_is_gone("loses the card and aborts")
}

fn says_that_the_card_is_gone(part: &str) -> Outcome {
    let running = start_with(part)?;
    press_x(&running);
    running.hear_problem("graphics card")?;
    let News::Gone { how, .. } = running.hear_end()? else {
        return Err("no end".into());
    };
    assert_eq!(how, Gone::Lost);
    let (status, log) = running.process.finish()?;
    assert_eq!(status.code(), Some(101), "{log:?}");
    Ok(())
}

/// The app has to hear that the engine is gone. "Not answered" would be a word of one that goes on.
#[test]
fn a_question_that_is_open_gets_no_answer_from_an_engine_that_breaks() -> Outcome {
    for part in ["panics", "asks too much of the card"] {
        let running = start_with(part)?;
        // This is no press on a handle, so the engine waits for what comes of it.
        let waits_for = running.engine.input(press(false));
        let question = FollowDrag {
            scene: scene("assets/a.bsn"),
            press: waits_for,
            with_copies: false,
            copies: None,
        };
        let open = running.engine.ask(question, LONG);
        press_x(&running);
        running.engine.input(pointer(9.0, 9.0));
        assert!(matches!(open.wait(), Err(AskError::Gone)), "{part}");
        let (status, _) = running.process.finish()?;
        assert_eq!(status.code(), Some(101), "{part}");
    }
    Ok(())
}

/// The app leaves a scene closed that ends the engine, so it has to be the right one.
#[test]
fn a_panic_while_a_scene_is_shown_blames_that_scene() -> Outcome {
    let running = start_with("panics over a thing")?;
    let project = Project::new()?;
    project.write("assets/good.bsn", flat_scene([1.0, 0.0, 0.0]))?;
    let trap = Trap::type_path();
    project.write("assets/trap.bsn", format!("#Thing {trap}\n"))?;
    running.open(&project)?;
    running.load("assets/good.bsn")?;
    let red = running.engine.input(view(64, 64, 1.0));
    running.wait_for_picture(red, |picture| is_red(middle(picture)))?;
    for piece in running.pieces("assets/trap.bsn")? {
        let answer = running.ask(piece);
        assert!(matches!(answer, Err(AskError::Gone)), "{answer:?}");
    }
    let News::Gone { state, .. } = running.hear_end()? else {
        return Err("no end".into());
    };
    let suspects: Vec<_> = state.suspects().collect();
    assert_eq!(suspects, [&scene("assets/trap.bsn")]);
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
    let answer = running.engine.ask(End {}, LONG).wait();
    running.explain("end", answer)?;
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
    let answer = running.engine.ask(End {}, LONG).wait();
    running.explain("end", answer)?;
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
    let begins = Instant::now();
    let running = start_with("hangs")?;
    press_x(&running);
    running.process.wait_for_line("it hangs")?;
    // This tells how fast the computer is now.
    let usual = begins.elapsed();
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
    let limit = Duration::from_secs(10) + usual;
    assert!(took < limit, "it took {took:?} of {limit:?}");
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
    let wait = || std::thread::sleep(Duration::from_millis(5));
    // The file gets its name when the number in it is whole.
    while !file.is_file() {
        assert!(
            start.elapsed() < LONG,
            "the app that is played has no engine"
        );
        wait();
    }
    let engine = Pid::from_u32(std::fs::read_to_string(&file)?.parse()?);
    assert!(is_running(engine));
    app.kill()?;
    // Its log can lack the last line, because an engine that still starts ends in the middle.
    let killed = Instant::now();
    while is_running(engine) {
        assert!(killed.elapsed() < LONG, "the engine stays without its app");
        wait();
    }
    Ok(())
}

/// Whether a process works. One that ended and that nobody asked about yet does not.
fn is_running(number: Pid) -> bool {
    let mut system = System::new().expect("the system tells about processes");
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[number]),
        true,
        ProcessRefreshKind::nothing(),
    );
    let ended = [ProcessStatus::Zombie, ProcessStatus::Dead];
    let process = system.process(number);
    process.is_some_and(|process| !ended.contains(&process.status()))
}

/// Starts an engine, writes its number to a file, and waits to be killed.
#[test]
#[ignore = "another test starts it"]
fn plays_an_app() -> Outcome {
    let Some(file) = env::var_os(PART).map(PathBuf::from) else {
        return Ok(());
    };
    let running = let_in(Process::start(ENGINE, |_| {})?)?;
    let half = file.with_extension("half");
    std::fs::write(&half, running.process.child.borrow().id().to_string())?;
    std::fs::rename(half, file)?;
    loop {
        drop(running.engine.news());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Windows looks for the libraries of the graphics card in the current folder too, and that can be
/// a project from somebody else.
#[test]
fn it_works_in_its_own_folder() -> Outcome {
    let project = tempfile::tempdir()?;
    let process = start_part("tells its folder", |engine| {
        engine.current_dir(project.path());
    })?;
    // It starts to work when the app lets it in.
    let running = let_in(process)?;
    let line = running.process.wait_for_line("it works in ")?;
    let (_, folder) = line.split_once("it works in ").ok_or("a folder")?;
    let own = env::current_exe()?;
    let own = own.parent().ok_or("a folder")?;
    assert_eq!(Path::new(folder).canonicalize()?, own.canonicalize()?);
    Ok(())
}
