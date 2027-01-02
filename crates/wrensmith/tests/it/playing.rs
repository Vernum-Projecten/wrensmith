// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The game in its own window, and what goes when a window closes (FST-2, FST-3).

use std::fs;
use std::path::Path;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, TestAppContext, VisualTestContext, px, size};

use crate::desk::{LONG, wait_until, write};
use crate::person::*;

/// A game that shows with a file that it runs, and goes on until the test ends it.
const BEATS: &str = "fn main() {\n    println!(\"hello from the game\");\n    \
    for beat in 0..30_000 {\n        std::fs::write(\"beat\", beat.to_string()).unwrap();\n        \
    std::thread::sleep(std::time::Duration::from_millis(20));\n    }\n}\n";

/// A build script that waits for a file. It runs again after each change of the project.
const WAITS: &str = "fn main() {\n    while !std::path::Path::new(\"go\").exists() {\n        \
    std::thread::sleep(std::time::Duration::from_millis(20));\n    }\n}\n";

/// Returns what the bar at the bottom says about the project.
fn in_the_bar(window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<String> {
    let said = look(window, cx, |window| {
        let all = window.find_all("project-state");
        all.first().and_then(|it| it.label().map(str::to_owned))
    });
    said.flatten()
}

fn beat(folder: &Path) -> String {
    fs::read_to_string(folder.join("beat")).unwrap_or_default()
}

/// Waits until the game stands still for many times as long as one beat.
pub(crate) fn wait_for_the_end(folder: &Path, cx: &TestAppContext) {
    let ended = wait_until(
        LONG,
        || step(cx),
        || {
            let before = beat(folder);
            std::thread::sleep(std::time::Duration::from_millis(600));
            beat(folder) == before
        },
    );
    assert!(ended, "the game still runs");
}

#[gpui_kit::test]
fn a_built_game_runs_and_stops_from_its_card(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", BEATS).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The game is built", cx);
    assert!(words(window, cx).iter().any(|text| text == "cargo run"));
    assert!(beat(&folder).is_empty(), "a build starts no game");
    click("run-game", cx);
    wait_work("The game runs", cx);
    click("details", cx);
    wait_work("hello from the game", cx);
    // Another build would change the program that runs.
    act(window, "wrensmith::BuildGame", cx);
    step(cx);
    assert!(words(window, cx).iter().any(|text| text == "The game runs"));
    click("stop-game", cx);
    wait_work("The game is built", cx);
    wait_for_the_end(&folder, cx);
}

/// The first build takes minutes, and then the keys play the game.
#[gpui_kit::test]
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
fn the_bar_says_when_a_new_game_can_run_and_keys_run_it(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", BEATS).unwrap();
    write(&folder.join("build.rs"), WAITS).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let waits = "You can run the game after it.";
    let window = wait_work(waits, cx);
    let said = in_the_bar(window, cx).unwrap();
    assert!(
        said.starts_with("Building") && said.ends_with(waits),
        "{said}"
    );
    let shows = |cx: &mut TestAppContext| {
        look(window, cx, |window| {
            let line = window.find("project-state").bounds();
            ["build-progress", "then-run"].map(|id| line.intersects(&window.find(id).bounds()))
        })
        .unwrap()
    };
    assert_eq!(shows(cx), [true, true]);
    // Without room for both, the sentence goes and the progress stays.
    cx.simulate_window_resize(window, size(px(420.), px(600.)));
    cx.run_until_parked();
    assert_eq!(shows(cx), [true, false]);
    cx.simulate_window_resize(window, size(px(1280.), px(800.)));
    fs::write(folder.join("go"), "").unwrap();
    wait_work("The game is built", cx);
    assert_eq!(in_the_bar(window, cx), None);
    press(window, keys("cmd-r", "f5"), cx);
    wait_work("The game runs", cx);
    press(window, keys("cmd-.", "f8"), cx);
    wait_work("The game is built", cx);
    wait_for_the_end(&folder, cx);
}

/// The button for playing is grey until the game was finished once, so the line comes back until then.
#[gpui_kit::test]
fn the_bar_says_it_again_after_a_build_that_was_stopped_or_failed(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", BEATS).unwrap();
    let (code, go) = (folder.join("src/main.rs"), folder.join("go"));
    write(&folder.join("build.rs"), WAITS).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let waits = "You can run the game after it.";
    let window = wait_work(waits, cx);
    act(window, "wrensmith::StopBuild", cx);
    assert_eq!(in_the_bar(window, cx).as_deref(), Some("Stopping…"));
    wait_id("build-again", cx);
    assert_eq!(in_the_bar(window, cx), None);

    write(&code, "fn main() { nothing() }\n").unwrap();
    click("build-again", cx);
    wait_work(waits, cx);
    wait_work("Building the game for the first time", cx);
    fs::write(&go, "").unwrap();
    wait_work("The build failed", cx);
    assert_eq!(in_the_bar(window, cx), None);

    fs::remove_file(&go).unwrap();
    write(&code, BEATS).unwrap();
    act(window, "wrensmith::RunGame", cx);
    wait_work("The game starts after it.", cx);
    let said = in_the_bar(window, cx).unwrap();
    assert!(!said.contains(waits), "{said}");
    fs::write(&go, "").unwrap();
    wait_work("The game runs", cx);
    act(window, "wrensmith::StopGame", cx);
    wait_work("The game is built", cx);
    wait_for_the_end(&folder, cx);

    fs::remove_file(&go).unwrap();
    write(&code, &format!("{BEATS}// Changed.\n")).unwrap();
    act(window, "wrensmith::BuildGame", cx);
    wait_work("Building the game", cx);
    let said = words(window, cx);
    assert!(
        !said.iter().any(|text| text.contains("first time")),
        "{said:?}"
    );
    assert_eq!(in_the_bar(window, cx), None);
    fs::write(&go, "").unwrap();
    wait_work("The game is built", cx);
}

/// A mistake in the code comes from the build, and a crash comes with its last words.
#[gpui_kit::test]
fn a_crash_is_told_with_its_last_words(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk
        .game("herd", "fn main() { panic!(\"no map here\") }\n")
        .unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("run-game", cx);
    let window = wait_work("The game stopped with an error", cx);
    let said = words(window, cx);
    assert!(
        said.iter().any(|text| text.contains("no map here")),
        "{said:?}"
    );
    write(&folder.join("src/main.rs"), "fn main() { nothing() }\n").unwrap();
    click("run-game", cx);
    wait_work("The build failed", cx);
    write(&folder.join("src/main.rs"), MAIN).unwrap();
    act(window, "wrensmith::RunGame", cx);
    wait_work("The game is built", cx);
}

/// The button of the system, the command for the window and the one for the project do the same. They ask first.
#[gpui_kit::test]
fn a_game_ends_with_its_window_however_that_closes(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", BEATS).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    for way in [
        "system",
        "wrensmith::CloseWindow",
        "wrensmith::CloseProject",
    ] {
        let window = click("run-game", cx);
        wait_work("The game runs", cx);
        let runs = wait_until(LONG, || step(cx), || !beat(&folder).is_empty());
        assert!(runs);
        if way == "system" {
            let mut visual = VisualTestContext::from_window(window, cx);
            assert!(!visual.simulate_close(), "the app closes it itself");
        } else {
            act(window, way, cx);
        }
        wait_words("Stop the game and close?", cx);
        wait_words("It stops when you close the project.", cx);
        click("stay", cx);
        wait_work("The game runs", cx);
        act(window, "wrensmith::CloseProject", cx);
        wait_id("unsaved-question", cx);
        press(window, "enter", cx);
        wait_id("projects", cx);
        wait_so("only the start screen", cx, |cx| cx.windows().len() == 1);
        wait_for_the_end(&folder, cx);
        fs::remove_file(folder.join("beat")).unwrap();
        open_folder(&folder, cx);
        wait_work("The game is built", cx);
    }
    let window = click("run-game", cx);
    wait_work("The game runs", cx);
    act(window, "wrensmith::Quit", cx);
    wait_words("Stop the game and quit?", cx);
    click("stay", cx);
    wait_work("The game runs", cx);
}

#[gpui_kit::test]
fn a_build_that_stopped_with_its_window_is_told_on_the_start_screen(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("of 4 parts", cx);
    act(window, "wrensmith::CloseWindow", cx);
    let home = wait_words("The build of herd stopped", cx);
    wait_so("only the start screen", cx, |cx| cx.windows().len() == 1);
    click("close-stopped", cx);
    let is_gone = look(home, cx, |window| {
        window.try_find("stopped-build").is_none()
    });
    assert_eq!(is_gone, Some(true));
}

/// "Stop" can come when Cargo is done and the window did not hear it yet.
#[gpui_kit::test]
fn a_build_that_was_told_to_stop_starts_no_game(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", BEATS).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The game is built", cx);
    let script = "fn main() {\n    std::fs::write(\"ran\", \"\").unwrap();\n    \
        while !std::path::Path::new(\"go\").exists() {\n        \
        std::thread::sleep(std::time::Duration::from_millis(20));\n    }\n}\n";
    write(&folder.join("build.rs"), script).unwrap();
    act(window, "wrensmith::RunGame", cx);
    let runs = wait_until(LONG, || step(cx), || folder.join("ran").is_file());
    assert!(runs);
    let program = folder
        .join("target/debug/herd")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let built = || fs::metadata(&program).and_then(|file| file.modified()).ok();
    let before = built();
    fs::write(folder.join("go"), "").unwrap();
    // The app hears nothing, because the clock stands still.
    let is_built = wait_until(
        LONG,
        || {},
        || built().is_some_and(|now| Some(now) != before),
    );
    assert!(is_built);
    std::thread::sleep(std::time::Duration::from_secs(2));
    act(window, "wrensmith::StopBuild", cx);
    wait_id("build-again", cx);
    for _ in 0..50 {
        step(cx);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(beat(&folder).is_empty(), "the game started after Stop");
}

/// Cargo cannot know which of several programs is the game, and that is no crash.
#[gpui_kit::test]
fn a_project_with_two_programs_says_what_to_add(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("src/bin/tool.rs"), "fn main() {}\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("run-game", cx);
    let window = wait_work("The game did not start", cx);
    let said = words(window, cx);
    assert!(
        said.iter().any(|text| text.contains("default-run")),
        "{said:?}"
    );
    // What the page says helps, without opening the project again.
    let manifest = folder.join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let text = text.replace("[dependencies]", "default-run = \"herd\"\n[dependencies]");
    fs::write(&manifest, text).unwrap();
    click("run-game", cx);
    wait_work("The game is built", cx);
    assert!(
        !all_words(cx)
            .iter()
            .any(|text| text.contains("default-run"))
    );
}
