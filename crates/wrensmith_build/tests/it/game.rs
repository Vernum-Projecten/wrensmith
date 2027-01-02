// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Running a game in its own window, with the real Cargo (FST-2).

use std::time::{Duration, Instant};

use wrensmith_build::{Failure, GameEnd, NotStarted, RunningGame};
use wrensmith_project::trust::TrustEnded;

use crate::support::{Answer, App, LONG, the_game};

/// Waits until something is so, with a limit.
fn until(is_so: impl Fn() -> bool) -> bool {
    let end = Instant::now() + LONG;
    while Instant::now() < end {
        if is_so() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Bevy looks for `assets` in the folder that this variable names, and a game can read files from
/// the folder where it was started.
#[test]
fn a_game_runs_as_cargo_run_starts_it() -> Answer {
    let app = App::new()?;
    let main = "fn main() { \
        let place = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
        let here = std::env::current_dir().unwrap(); \
        assert!(here.join(\"Cargo.toml\").is_file()); \
        assert!(std::path::Path::new(&place).join(\"src/main.rs\").is_file()); \
        println!(\"hello\"); eprintln!(\"a word of a log\"); }";
    let folder = app.game(main)?;
    let game = RunningGame::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let end = game.wait(LONG);
    let words = game.details().raw().clone();
    assert!(matches!(end, Some(GameEnd::Closed)), "{end:?}: {words}");
    assert!(words.contains("hello") && words.contains("a word of a log"));
    Ok(())
}

#[test]
fn a_crash_comes_with_its_last_words() -> Answer {
    let app = App::new()?;
    // Both lines go to one output, because two of them have no order.
    let folder = app.game("fn main() { eprintln!(\"before\"); panic!(\"no map\"); }")?;
    let game = RunningGame::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let end = game.wait(LONG);
    let Some(GameEnd::Crashed { last_words }) = &end else {
        return Err(format!("{end:?}").into());
    };
    let words = last_words.raw();
    assert!(words.contains("panicked at") && words.contains("no map"));
    assert!(!words.contains("before"));
    Ok(())
}

/// The loader in the game waits for this name, and it is a crate that the app does not use.
#[test]
fn a_game_hears_that_somebody_works_on_it() -> Answer {
    let app = App::new()?;
    let folder =
        app.game("fn main() { assert_eq!(std::env::var(\"WRENSMITH_FOLLOW\").unwrap(), \"1\"); }")?;
    let game = RunningGame::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let end = game.wait(LONG);
    assert!(
        matches!(end, Some(GameEnd::Closed)),
        "{end:?}: {}",
        game.details()
    );
    Ok(())
}

/// A game that writes a file again and again shows whether it still runs.
const BEATS: &str = "fn main() { for beat in 0..6000 { \
    std::fs::write(\"beat\", beat.to_string()).unwrap(); \
    std::thread::sleep(std::time::Duration::from_millis(20)); } }";

#[test]
fn a_game_ends_when_it_is_stopped_or_let_go() -> Answer {
    for lets_go in [false, true] {
        let app = App::new()?;
        let folder = app.game(BEATS)?;
        let programs = app.open()?;
        let game = RunningGame::start(&programs, &app.trust(&folder)?, &the_game(&folder)?)?;
        let beat = || std::fs::read_to_string(folder.join("beat")).unwrap_or_default();
        assert!(until(|| !beat().is_empty()), "{}", game.details());
        if lets_go {
            drop(game);
        } else {
            game.stop();
            assert!(matches!(game.wait(LONG), Some(GameEnd::Stopped)));
        }
        // It stands still for many times as long as one beat.
        let stands_still = until(|| {
            let before = beat();
            std::thread::sleep(Duration::from_millis(600));
            beat() == before
        });
        assert!(stands_still && beat() != "5999");
    }
    Ok(())
}

#[test]
fn a_game_does_not_run_after_the_trust_ended() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() { std::fs::write(\"ran\", \"\").unwrap(); }")?;
    let (project, the_game) = (app.trust(&folder)?, the_game(&folder)?);
    app.write("game/.cargo/config.toml", "[env]\nA = \"1\"\n")?;
    let game = RunningGame::start(&app.open()?, &project, &the_game)?;
    let end = game.wait(LONG);
    let changed = NotStarted::TrustEnded(TrustEnded::ProgramsChanged);
    let Some(GameEnd::NotStarted(why)) = end else {
        return Err(format!("{end:?}").into());
    };
    assert_eq!(why.to_string(), changed.to_string());
    std::fs::remove_dir_all(&folder)?;
    let game = RunningGame::start(&app.open()?, &project, &the_game)?;
    let end = game.wait(LONG);
    assert!(
        matches!(end, Some(GameEnd::NotStarted(NotStarted::FolderGone))),
        "{end:?}"
    );
    Ok(())
}

/// Cargo builds once more before the game, and a mistake then is none of the game.
#[test]
fn a_mistake_of_the_build_is_no_crash() -> Answer {
    for (name, text, failure) in [
        ("src/main.rs", "fn main() { nothing() }", Failure::Code),
        ("src/bin/tool.rs", "fn main() {}", Failure::SeveralPrograms),
    ] {
        let app = App::new()?;
        let folder = app.game("fn main() { println!(\"played\") }")?;
        let project = app.trust(&folder)?;
        app.write(&format!("game/{name}"), text)?;
        let game = RunningGame::start(&app.open()?, &project, &the_game(&folder)?)?;
        let end = game.wait(LONG);
        let words = game.details().raw().clone();
        let Some(GameEnd::NotBuilt(why)) = end else {
            return Err(format!("{end:?}: {words}").into());
        };
        assert_eq!(why, failure);
        assert!(words.contains("error"), "{words}");
    }
    Ok(())
}
