// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An open project whose folder goes, or gives its place to another one (T-26).

use std::path::{Path, PathBuf};
use std::{fs, thread, time};

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, TestAppContext};

#[cfg(unix)]
use crate::desk::wait_until;
use crate::desk::{Desk, write};
use crate::focus::lost;
use crate::person::*;
use crate::scenes::tools::{begin_a_drag, can_undo, is_chosen};
use crate::scenes::{HUT, act_with, activate, choose, draws, open_and_trust, prepare, starts};

const AWAY: &str = "The folder of this project is not there now";

/// Waits until the tree and the inspector say that they wait for the folder, or do not say it any more.
fn wait_panels(count: usize, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_so("the words of both panels", cx, |cx| {
        let words = words(window, cx);
        let says = |it: &&String| it.contains("Wrensmith can look into the folder again");
        words.iter().filter(says).count() == count
            && !words.iter().any(|it| it.contains("No scene is open"))
    });
}

/// Returns the scenes that an engine was asked for, one after the other.
fn asked(desk: &Desk) -> Vec<String> {
    let text = fs::read_to_string(desk.path("programs/scenes")).unwrap_or_default();
    text.lines().map(ToOwned::to_owned).collect()
}

/// Moves a folder. Windows refuses that while a build or a look has something open in it.
pub(crate) fn rename(from: &Path, to: &Path) {
    let start = time::Instant::now();
    while let Err(error) = fs::rename(from, to) {
        assert!(start.elapsed().as_secs() < 30, "{error}");
        thread::sleep(time::Duration::from_millis(50));
    }
}

/// Opens a project with two scenes and shows the first one.
fn open(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["island.bsn", "second.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    (desk, folder, window)
}

/// Puts another project where this one was, with scenes of the same names.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
pub(crate) fn replace(desk: &Desk, folder: &Path) {
    rename(folder, &folder.with_file_name("moved"));
    assert_eq!(desk.game("herd", MAIN).unwrap(), folder);
    for scene in ["island.bsn", "second.bsn"] {
        write(&folder.join("assets").join(scene), HUT).unwrap();
    }
}

pub(crate) fn has(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    look(window, cx, |window| !window.find_all(id).is_empty()) == Some(true)
}

fn show(tab: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    act_with(window, "panel::Open", serde_json::json!({ "tab": tab }), cx);
}

/// Waits for the question itself, because the page of the game says nearly the same words.
pub(crate) fn wait_question(cx: &mut TestAppContext) -> AnyWindowHandle {
    wait_id("look-at-folder", cx)
}

fn asks(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    has("look-at-folder", window, cx)
}

#[gpui_kit::test]
fn another_folder_in_the_place_stops_everything_and_asks(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    let first = starts(&desk).remove(0);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    begin_a_drag(window, cx);
    wait_for("the drag", cx, can_undo);
    replace(&desk, &folder);
    activate(window, cx);
    wait_question(cx);
    assert!(words(window, cx).contains(&shown(&desk, &folder)));
    // The build was over, and a look came after it.
    wait_words("nothing in the new folder was started", cx);
    wait_so("the end of the engine", cx, |_| !first.is_running());
    assert_eq!(lost("another folder", window, cx), [""; 0]);
    // Escape closes nothing before the disk said that the work is kept.
    wait_words("Wrensmith keeps this work too", cx);
    // Whoever closes the question keeps a window in which nothing runs, and it says why.
    press(window, "escape", cx);
    wait_so("the window", cx, |cx| !asks(window, cx));
    show("scene", window, cx);
    wait_panels(2, window, cx);
    show("game", window, cx);
    wait_words("Another folder is in the place of this project now", cx);
    wait_panels(2, window, cx);
    show("scenes", window, cx);
    activate(window, cx);
    for _ in 0..20 {
        step(cx);
    }
    assert!(!asks(window, cx), "it asks once");
    assert_eq!(starts(&desk).len(), 1);
    assert_eq!(asked(&desk), ["assets/island.bsn"]);
    // The normal question comes from the page.
    click("ask-about-trust", cx);
    wait_words("Another project is in this folder now", cx);
    click("trust", cx);
    // The page of the game comes to the front with the build.
    wait_work("The game is built", cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    assert_eq!(starts(&desk).len(), 2);
    // The drag of before belongs to no scene of this one.
    wait_for("no step", cx, |window| !can_undo(window));
}

/// The question comes by itself, and the hand of the person is already on its way to something else.
#[gpui_kit::test]
fn a_click_beside_the_question_does_not_close_it(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    replace(&desk, &folder);
    activate(window, cx);
    wait_question(cx);
    choose("second.bsn", window, cx);
    for _ in 0..20 {
        step(cx);
    }
    assert!(asks(window, cx));
    assert_eq!(asked(&desk), ["assets/island.bsn"]);
}

#[gpui_kit::test]
fn the_engine_gets_no_scene_of_another_folder(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    // The window stays in front the whole time, so only the scene brings a look.
    replace(&desk, &folder);
    choose("second.bsn", window, cx);
    wait_question(cx);
    assert_eq!(asked(&desk), ["assets/island.bsn"]);
    // The question has the focus on the button that looks, and that leads to the normal one.
    press(window, "enter", cx);
    wait_words("Another project is in this folder now", cx);
    click("cancel", cx);
    assert_eq!(asked(&desk), ["assets/island.bsn"], "nobody agreed");
    assert_eq!(starts(&desk).len(), 1);
}

#[gpui_kit::test]
fn a_folder_that_is_away_asks_nothing_and_goes_on_when_it_is_back(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    let away = folder.with_file_name("away");
    rename(&folder, &away);
    activate(window, cx);
    wait_words(AWAY, cx);
    // The app has this scene, so what is in it stays there to read.
    show("scene", window, cx);
    wait_words("Hut", cx);
    wait_panels(0, window, cx);
    // The list still has the scene for a moment, or not any more. A tab opens it in both cases.
    show("scene:assets/second.bsn", window, cx);
    wait_words("Is its disk connected? The scene opens", cx);
    wait_panels(2, window, cx);
    assert!(!asks(window, cx));
    assert!(starts(&desk)[0].is_running());
    assert_eq!(asked(&desk), ["assets/island.bsn"]);
    rename(&away, &folder);
    wait_for("the picture", cx, draws("second.bsn"));
    wait_so("the end of the words", cx, |cx| {
        !words(window, cx).iter().any(|it| it.contains(AWAY))
    });
    wait_panels(0, window, cx);
    assert!(!asks(window, cx));
    assert_eq!(starts(&desk).len(), 1);
}

/// Nobody looked before, so the build is the first that misses the folder.
#[gpui_kit::test]
fn a_build_that_finds_no_folder_goes_on_when_it_is_back(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    let away = folder.with_file_name("away");
    rename(&folder, &away);
    click("build-again", cx);
    wait_words("Bring it back, or connect its disk again", cx);
    rename(&away, &folder);
    wait_work("The game is built", cx);
    assert!(!asks(window, cx));
}

#[gpui_kit::test]
fn an_answer_that_was_taken_back_stops_everything_and_asks(cx: &mut TestAppContext) {
    let (desk, _, window) = open(cx);
    let first = starts(&desk).remove(0);
    fs::remove_file(desk.folders().unwrap().data().join("trust.toml")).unwrap();
    activate(window, cx);
    wait_words("Wrensmith has to ask about this project again", cx);
    wait_so("the end of the engine", cx, |_| !first.is_running());
    click("close-project", cx);
    wait_id("projects", cx);
}

#[gpui_kit::test]
fn a_program_that_changed_stops_everything_and_asks(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    let first = starts(&desk).remove(0);
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    activate(window, cx);
    wait_words("have changed since you trusted it. Look at them", cx);
    wait_so("the end of the engine", cx, |_| !first.is_running());
    click("look-at-folder", cx);
    wait_words("The programs that this project can start have changed", cx);
    click("trust", cx);
    wait_for("the picture", cx, draws("island.bsn"));
}

/// Nobody came to the window since the programs changed.
#[gpui_kit::test]
fn the_engine_gets_no_scene_when_the_programs_changed(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    choose("second.bsn", window, cx);
    wait_words("have changed since you trusted it. Look at them", cx);
    assert_eq!(asked(&desk), ["assets/island.bsn"]);
}

/// The same for a build and for the game.
#[gpui_kit::test]
fn nothing_starts_when_the_programs_changed(cx: &mut TestAppContext) {
    for button in ["build-again", "run-game"] {
        let mut app = cx.new_app();
        let cx = &mut app;
        let desk = new_desk();
        let folder = desk.game("herd", MAIN).unwrap();
        start(&desk, cx);
        open_folder(&folder, cx);
        click("trust", cx);
        wait_work("The game is built", cx);
        write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
        click(button, cx);
        wait_words("have changed since you trusted it. Look at them", cx);
        cx.quit();
    }
}

/// A person comes back from another program with a click on a button, and the disk takes long to answer.
#[gpui_kit::test]
fn a_look_at_the_folder_changes_nothing_before_its_answer(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("island.bsn", cx);
    wait_work("The game is built", cx);
    let before = words(window, cx);
    write(&desk.path("silent"), "").unwrap();
    activate(window, cx);
    wait_so("the look", cx, |_| desk.path("held").exists());
    assert_eq!(drawn_words(window, cx), before, "while the disk is silent");
    let builds = |cx: &mut TestAppContext| has("stop", window, cx);
    assert!(!builds(cx));
    click("build-again", cx);
    assert!(builds(cx), "the click counts");
    fs::remove_file(desk.path("silent")).unwrap();
    wait_work("The game is built", cx);
    assert!(!asks(window, cx));
    // The same answer again, with nothing else going on.
    let before = words(window, cx);
    fs::remove_file(desk.path("held")).unwrap();
    write(&desk.path("silent"), "").unwrap();
    activate(window, cx);
    wait_so("the look", cx, |_| desk.path("held").exists());
    fs::remove_file(desk.path("silent")).unwrap();
    for _ in 0..20 {
        assert_eq!(words(window, cx), before, "while the answer comes");
        thread::sleep(time::Duration::from_millis(10));
        cx.run_until_parked();
    }
}

/// Ends the engine while a look at the folder waits for the disk, and returns when the app knows it.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn end_during_a_look(desk: &Desk, window: AnyWindowHandle, cx: &mut TestAppContext) {
    write(&desk.path("silent"), "").unwrap();
    choose("second.bsn", window, cx);
    wait_so("the look", cx, |_| desk.path("held").exists());
    let clock = cx.executor().now();
    starts(desk).pop().unwrap().end();
    wait_words("The 3D view starts again", cx);
    let took = cx.executor().now().duration_since(clock);
    // A look has a minute.
    assert!(took < time::Duration::from_secs(30), "{took:?}");
    assert_eq!(starts(desk).len(), 1, "nobody looked at the folder yet");
}

#[gpui_kit::test]
fn the_end_of_an_engine_is_heard_while_a_disk_says_nothing(cx: &mut TestAppContext) {
    let (desk, _, window) = open(cx);
    end_during_a_look(&desk, window, cx);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_for("the picture", cx, draws("second.bsn"));
    assert_eq!(asked(&desk), ["assets/island.bsn", "assets/second.bsn"]);
    assert_eq!(starts(&desk).len(), 2);
}

#[gpui_kit::test]
fn no_engine_starts_for_another_folder_that_came_during_a_look(cx: &mut TestAppContext) {
    let (desk, folder, window) = open(cx);
    end_during_a_look(&desk, window, cx);
    replace(&desk, &folder);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_question(cx);
    assert_eq!(asked(&desk), ["assets/island.bsn"]);
    assert_eq!(starts(&desk).len(), 1);
}

/// An engine that never finds the folder, although the app does, gets a few chances.
#[gpui_kit::test]
fn an_engine_that_never_finds_the_folder_gives_its_place_to_another(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["lacks.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("lacks.bsn", window, cx);
    wait_for("the picture", cx, draws("lacks.bsn"));
    assert_eq!(starts(&desk).len(), 2);
    assert_eq!(asked(&desk).len(), 5, "four times the first one");
    assert!(!asks(window, cx));
}

/// The first scene is the first time that the engine needs the folder.
#[gpui_kit::test]
fn the_engine_does_not_start_for_a_folder_that_took_the_place(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("island.bsn", cx);
    wait_work("The game is built", cx);
    let ours = folder.with_file_name("ours");
    rename(&folder, &ours);
    write(&folder.join("assets/island.bsn"), HUT).unwrap();
    choose("island.bsn", window, cx);
    wait_question(cx);
    assert!(starts(&desk).is_empty(), "no engine");
    // It is the old one again, so the answer of before still counts.
    rename(&folder, &folder.with_file_name("theirs"));
    rename(&ours, &folder);
    click("look-at-folder", cx);
    wait_so("the window", cx, |cx| !asks(window, cx));
    // The look after the build can find it before the first click, and then the question covered the list.
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
}

/// The engine sees it while it opens a file, and nobody came to the window or asked for a scene.
#[gpui_kit::test]
fn an_engine_that_misses_the_folder_brings_the_question(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["misses.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    choose("misses.bsn", window, cx);
    wait_so("the engine", cx, |_| desk.path("programs/asked").exists());
    rename(&folder, &folder.with_file_name("moved"));
    // An empty one could be the place of a disk that is away.
    write(&folder.join("README.md"), "").unwrap();
    assert!(!asks(window, cx));
    write(&desk.path("programs/goes-on"), "").unwrap();
    wait_question(cx);
    wait_so("the end of the engine", cx, |_| {
        !starts(&desk)[0].is_running()
    });
}

/// The folder can be back before the app hears that it was missing.
#[gpui_kit::test]
fn an_engine_that_missed_the_folder_for_a_moment_goes_on(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["misses.bsn"]);
    write(&desk.path("programs/goes-on"), "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("misses.bsn", window, cx);
    wait_so("one more question", cx, |_| asked(&desk).len() == 2);
    wait_for("the picture", cx, draws("misses.bsn"));
    assert!(!asks(window, cx));
    assert_eq!(starts(&desk).len(), 1);
}

/// Git can make the folder of a game anew. The project is the same, and the engine has an old mark.
#[gpui_kit::test]
fn a_folder_of_the_game_that_was_made_anew_gets_a_new_engine(cx: &mut TestAppContext) {
    let (desk, _) = prepare(&[]);
    let project = desk.games().join("herds");
    let game = project.join("herd");
    let workspace = "[workspace]\nmembers = [\"herd\"]\nresolver = \"3\"\n";
    let package = "[package]\nname = \"herd\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
        [dependencies]\nbevy = { path = \"bevy\" }\n";
    let bevy = "[package]\nname = \"bevy\"\nversion = \"0.20.1\"\nedition = \"2024\"\n";
    for (name, text) in [
        ("Cargo.toml", workspace),
        ("herd/Cargo.toml", package),
        ("herd/src/main.rs", MAIN),
        ("herd/bevy/Cargo.toml", bevy),
        ("herd/bevy/src/lib.rs", "pub fn run() {}\n"),
    ] {
        write(&project.join(name), text).unwrap();
    }
    for scene in ["island.bsn", "second.bsn"] {
        write(&game.join("assets").join(scene), HUT).unwrap();
    }
    start(&desk, cx);
    let window = open_and_trust(&project, cx);
    wait_work("The game is built", cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    let old = project.join("old");
    rename(&game, &old);
    copy(&old, &game);
    choose("second.bsn", window, cx);
    wait_for("the picture", cx, draws("second.bsn"));
    assert!(!asks(window, cx), "it is the same project");
    assert_eq!(starts(&desk).len(), 2);
}

#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
pub(crate) fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let place = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &place);
        } else {
            fs::copy(entry.path(), place).unwrap();
        }
    }
}

/// Writes one more line in the folder of the project and beside it each moment, until somebody ends it.
#[cfg(unix)]
const WRITES: &str = "#!/bin/sh
case \"$*\" in
  *build*) echo begins >> \"$STEPS\"; while :; do echo step >> \"$STEPS\"; echo step >> \"$GAME/wrote\"; /bin/sleep 0.1; done ;;
  *) echo 'cargo 1.101.0' ;;
esac
";

/// Opens a project whose build goes on until somebody ends it. The file grows with every step of it.
#[cfg(unix)]
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn build_without_an_end(cx: &mut TestAppContext) -> (Desk, PathBuf, PathBuf) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let (cargo, steps) = (desk.home().join("cargo"), desk.home().join("steps"));
    let text = WRITES.replace("$STEPS", &steps.display().to_string());
    let text = text.replace("$GAME", &folder.display().to_string());
    write(&cargo, &text).unwrap();
    allow(&cargo, 0o755);
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    let text = format!("programs.cargo = '{}'\n", cargo.display());
    write(&settings, &text).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_so("the build", cx, |_| steps.exists());
    (desk, folder, steps)
}

#[cfg(unix)]
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn allow(place: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(place, fs::Permissions::from_mode(mode)).unwrap();
}

/// A virus scanner or too many open files can close a folder for a moment.
#[cfg(unix)]
#[gpui_kit::test]
fn a_build_goes_on_when_its_folder_is_closed_for_a_moment(cx: &mut TestAppContext) {
    let (_desk, folder, steps) = build_without_an_end(cx);
    let window = cx.windows()[0];
    for _ in 0..5 {
        allow(&folder, 0o000);
        let begun = time::Instant::now();
        while begun.elapsed() < time::Duration::from_millis(150) {
            step(cx);
        }
        allow(&folder, 0o755);
        // Longer than one look with all its tries, so that no look sees two closed moments.
        while begun.elapsed() < time::Duration::from_secs(1) {
            step(cx);
        }
    }
    assert!(has("stop", window, cx), "{:?}", words(window, cx));
    let begins = fs::read_to_string(&steps).unwrap();
    assert_eq!(
        begins.matches("begins").count(),
        1,
        "it is still the first one"
    );
    let count = || fs::read_to_string(&steps).unwrap().lines().count();
    let before = count();
    wait_so("the next step", cx, |_| count() > before);
    // One that stays closed ends it, and the person can also decide anew.
    allow(&folder, 0o000);
    wait_words(
        "Wrensmith cannot look into the folder of this project now",
        cx,
    );
    wait_id("build-again", cx);
    wait_id("ask-about-trust", cx);
    allow(&folder, 0o755);
    let before = count();
    wait_so("the build again", cx, |_| count() > before);
}

/// Goes on without letting time pass for the app, so that nothing looks at the folder because of the time.
#[cfg(unix)]
fn wait_in_no_time(what: &str, cx: &mut TestAppContext, is_so: impl Fn() -> bool) {
    let came = wait_until(
        SOON,
        || {
            cx.run_until_parked();
            std::thread::sleep(time::Duration::from_millis(10));
        },
        is_so,
    );
    assert!(came, "{what} never came");
}

/// The next look comes only because the build ended, and it still knows that it ran.
#[cfg(unix)]
#[gpui_kit::test]
fn a_build_that_ended_just_before_can_have_used_the_folder(cx: &mut TestAppContext) {
    const ENDS: &str = "#!/bin/sh
case \"$*\" in
  *build*) echo x >> \"$HERE/begins\"; while [ ! -e \"$HERE/go\" ]; do /bin/sleep 0.05; done; echo x >> \"$HERE/ends\" ;;
  *) echo 'cargo 1.101.0' ;;
esac
";
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let here = desk.home().join("here");
    let count =
        |name: &str| fs::read_to_string(here.join(name)).map_or(0, |text| text.lines().count());
    write(&here.join("go"), "").unwrap();
    let cargo = desk.home().join("cargo");
    write(&cargo, &ENDS.replace("$HERE", &here.display().to_string())).unwrap();
    allow(&cargo, 0o755);
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(
        &settings,
        &format!("programs.cargo = '{}'\n", cargo.display()),
    )
    .unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    // Nothing runs after the first one, so the look after it forgets that one.
    let window = wait_words("It is not clear whether the game is built", cx);
    for _ in 0..30 {
        step(cx);
    }
    fs::remove_file(here.join("go")).unwrap();
    act(window, "wrensmith::BuildGame", cx);
    wait_in_no_time("the second build", cx, || count("begins") == 2);
    rename(&folder, &folder.with_file_name("moved"));
    write(&folder.join("README.md"), "").unwrap();
    write(&here.join("go"), "").unwrap();
    wait_in_no_time("its end", cx, || count("ends") == 2);
    wait_question(cx);
    wait_words(
        "A build or a game that ran can have used the new folder",
        cx,
    );
}

/// The same for the game, which nobody looks after once it ended.
#[cfg(unix)]
#[gpui_kit::test]
fn a_game_that_ended_just_before_can_have_used_the_folder(cx: &mut TestAppContext) {
    const WAITS: &str = "fn main() {
    let here = std::path::Path::new(\"$HERE\");
    std::fs::write(here.join(\"begins\"), \"\").unwrap();
    while !here.join(\"go\").exists() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::fs::write(here.join(\"ends\"), \"\").unwrap();
}
";
    let desk = new_desk();
    let here = desk.home().join("here");
    fs::create_dir_all(&here).unwrap();
    let text = WAITS.replace("$HERE", &here.display().to_string());
    let folder = desk.game("herd", &text).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("run-game", cx);
    wait_so("the game", cx, |_| here.join("begins").exists());
    // A look can be on its way, and it has to find the right folder.
    let begun = time::Instant::now();
    wait_in_no_time("half a second", cx, || {
        begun.elapsed() > time::Duration::from_millis(500)
    });
    rename(&folder, &folder.with_file_name("moved"));
    write(&folder.join("README.md"), "").unwrap();
    write(&here.join("go"), "").unwrap();
    wait_in_no_time("its end", cx, || here.join("ends").exists());
    wait_question(cx);
    wait_words(
        "A build or a game that ran can have used the new folder",
        cx,
    );
}

/// A game is no build, and it does not start again by itself.
#[cfg(unix)]
#[gpui_kit::test]
fn a_game_whose_folder_goes_away_has_stopped(cx: &mut TestAppContext) {
    let desk = new_desk();
    let begins = desk.home().join("begins");
    let sleeps = format!(
        "fn main() {{ std::fs::write(\"{}\", \"\").unwrap(); \
         std::thread::sleep(std::time::Duration::from_secs(600)) }}\n",
        begins.display()
    );
    let folder = desk.game("herd", &sleeps).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("run-game", cx);
    wait_so("the game", cx, |_| begins.exists());
    let away = folder.with_file_name("away");
    rename(&folder, &away);
    wait_words("The game has stopped", cx);
    rename(&away, &folder);
    wait_work("The game is built", cx);
}

/// Windows moves no folder in which a program works.
#[cfg(unix)]
#[gpui_kit::test]
fn a_build_ends_when_its_folder_is_another_one_or_away(cx: &mut TestAppContext) {
    for has_another in [true, false] {
        let mut app = cx.new_app();
        let cx = &mut app;
        let (_desk, folder, steps) = build_without_an_end(cx);
        // Nobody comes to the window or does something in it.
        rename(&folder, &folder.with_file_name("moved"));
        if has_another {
            write(&folder.join("README.md"), "").unwrap();
            wait_question(cx);
            wait_words(
                "A build or a game that ran can have used the new folder",
                cx,
            );
        } else {
            wait_words("Bring it back, or connect its disk again", cx);
            wait_id("build-again", cx);
        }
        let count = || fs::read_to_string(&steps).unwrap().lines().count();
        wait_so("the end of the build", cx, |_| {
            let before = count();
            thread::sleep(time::Duration::from_millis(500));
            count() == before
        });
        if !has_another {
            let before = count();
            rename(&folder.with_file_name("moved"), &folder);
            wait_so("the build again", cx, |_| count() > before);
        }
        cx.quit();
    }
}
