// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A button that is off says why, to the eye and to a screen reader.
//!
//! The lint for `Disableable::disabled` in `clippy.toml` finds a new button without a reason.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, OwnedMenuItem, Role, TestAppContext, VisualTestContext,
};

use wrensmith::menus::{Item, Menus};

#[cfg(unix)]
use crate::desk::write;
use crate::drawn::Drawn;
use crate::person::{MAIN, act, click, look, new_desk, open_folder, press, read, start, wait_id};

/// Returns what a screen reader says about a button besides its name.
fn description(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<String> {
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.run_until_parked();
    let tree = look(window, cx, |window| window.debug_a11y_tree_json().unwrap()).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    let mut buttons = nodes.filter(|node| node["aria"]["label"] == name);
    let button = buttons.next().unwrap_or_else(|| panic!("no button {name}"));
    button["aria"]["description"]
        .as_str()
        .map(ToOwned::to_owned)
}

/// Asserts that the button is off, and that its tip and a screen reader say why.
fn assert_says(
    (id, name): (&'static str, &str),
    why: &str,
    window: AnyWindowHandle,
    drawn: &Arc<Drawn>,
    cx: &mut TestAppContext,
) {
    let is_off = look(window, cx, |window| window.find(id).disabled());
    assert_eq!(is_off, Some(Some(true)), "{id} is off");
    assert_eq!(description(name, window, cx).as_deref(), Some(why));
    drawn.take();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find(id).bounds().center();
        window.pointer_move(place, None, cx);
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    read(cx);
    look(window, cx, |_| ()).unwrap();
    let texts: String = drawn.take().into_iter().collect();
    assert!(texts.contains(why), "the tip of {id}: {texts}");
}

#[test]
fn the_button_that_runs_the_game_says_why_it_cannot() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    let why = "You can run the game after you trust this project.";
    assert_says(("bar-run", "Run the game"), why, window, &drawn, cx);
    cx.quit();
}

#[test]
fn a_layout_without_a_name_says_that_it_needs_one() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    act(window, "layout::Save", cx);
    wait_id("save", cx);
    let why = "Type a name first.";
    assert_says(("save", "Save"), why, window, &drawn, cx);
    cx.quit();
}

/// A Cargo that builds without an end, and does not stop at the first word. It says with a file `ready` beside it
/// that the word does nothing any more.
#[cfg(unix)]
const NEVER_READY: &str = "#!/bin/sh
case \"$*\" in
  *build*) trap '' TERM; : > \"$(dirname \"$0\")/ready\"; while :; do /bin/sleep 1; done ;;
  *) echo 'cargo 1.101.0' ;;
esac
";

/// The button, the page and the list with every command read the same words.
#[cfg(unix)]
#[test]
fn while_a_build_runs_or_stops_the_reason_is_the_true_one() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let (desk, window) = building(NEVER_READY, cx);
    let run = ("bar-run", "Run the game");
    let why = "You can run the game when the build is done.";
    assert_says(run, why, window, &drawn, cx);
    assert_eq!(
        in_the_list("run the game", window, cx),
        [not_now(run.1, why)]
    );
    crate::person::wait_so("the script", cx, |_| desk.home().join("ready").exists());
    click("stop", cx);
    let why = "You can run the game when the build has stopped.";
    assert_says(run, why, window, &drawn, cx);
    let waits = "Wrensmith waits for Cargo to end.";
    assert!(
        crate::person::words(window, cx)
            .iter()
            .any(|it| it == waits),
        "the page says it too"
    );
    let listed = in_the_list("stop the build", window, cx);
    assert_eq!(listed, [not_now("Stop the build", waits)]);
    cx.quit();
}

/// A Cargo that is ready as soon as there is a file `go` beside it.
#[cfg(unix)]
const READY_ON_A_WORD: &str = "#!/bin/sh
case \"$*\" in
  *build*)
    while [ ! -e \"$(dirname \"$0\")/go\" ]; do /bin/sleep 0.1; done
    echo '{\"reason\":\"build-finished\",\"success\":true}' ;;
  *) echo 'cargo 1.101.0' ;;
esac
";

/// A Cargo that says something as soon as there is a file `go` beside it, and gets no further.
#[cfg(unix)]
const SPEAKS_ON_A_WORD: &str = "#!/bin/sh
case \"$*\" in
  *build*)
    while [ ! -e \"$(dirname \"$0\")/go\" ]; do /bin/sleep 0.1; done
    echo 'The server does not answer yet' >&2
    while :; do /bin/sleep 1; done ;;
  *) echo 'cargo 1.101.0' ;;
esac
";

/// Words that are no step of the build tell the page nothing by themselves, and the next step can take long.
#[cfg(unix)]
#[gpui_kit::test]
fn the_words_of_cargo_show_without_another_step(cx: &mut TestAppContext) {
    use crate::person::{assert_is_drawn, drawn_words, wait_so, words};

    let (desk, window) = building(SPEAKS_ON_A_WORD, cx);
    words(window, cx);
    write(&desk.home().join("go"), "").unwrap();
    wait_so("the words of Cargo", cx, |cx| {
        assert_is_drawn(window, cx);
        drawn_words(window, cx)
            .iter()
            .any(|it| it == "Show details")
    });
    cx.quit();
}

/// Opens a game that begins to build with a Cargo of ours.
#[cfg(unix)]
fn building(cargo: &str, cx: &mut TestAppContext) -> (crate::desk::Desk, AnyWindowHandle) {
    use std::os::unix::fs::PermissionsExt as _;

    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let file = desk.home().join("cargo");
    write(&file, cargo).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(
        &settings,
        &format!("programs.cargo = '{}'\n", file.display()),
    )
    .unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_id("stop", cx);
    (desk, window)
}

/// Opens the list with every command, and leaves it open.
fn open_the_list(typed: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    act(window, "palette::OpenPalette", cx);
    read(cx);
    VisualTestContext::from_window(window, cx).simulate_input(typed);
    read(cx);
}

/// The list stays open while the build ends. What it says then has to be true.
#[cfg(unix)]
#[test]
fn a_list_that_is_open_hears_that_the_build_ended() {
    let (mut cx, _) = Drawn::context();
    let cx = &mut cx;
    let (desk, window) = building(READY_ON_A_WORD, cx);
    open_the_list("run the game", window, cx);
    let why = "You can run the game when the build is done.";
    assert_eq!(rows(window, cx), [not_now("Run the game", why)]);
    let says_enter = |cx: &mut TestAppContext| {
        look(window, cx, |window| !window.find_all("enter").is_empty()).unwrap()
    };
    assert!(!says_enter(cx), "Enter does nothing yet");
    write(&desk.home().join("go"), "").unwrap();
    crate::person::wait_work("The game is built", cx);
    assert_eq!(rows(window, cx), ["Run the game"]);
    assert!(says_enter(cx));
    press(window, "enter", cx);
    read(cx);
    assert_eq!(rows(window, cx), [""; 0], "it closed, and the command went");
    cx.quit();
}

/// Nobody touches the app while a build runs, so the page has to come by itself.
#[cfg(unix)]
#[test]
fn the_window_draws_the_end_of_a_build_by_itself() {
    let (mut cx, _) = Drawn::context();
    let cx = &mut cx;
    let (desk, window) = building(READY_ON_A_WORD, cx);
    write(&desk.home().join("go"), "").unwrap();
    // What is drawn already, without a drawing that the test asks for.
    let is_built = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, _| {
            !window.find_all("run-game").is_empty()
        })
        .unwrap()
    };
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while !is_built(cx) {
        assert!(std::time::Instant::now() < end, "the page never came");
        std::thread::sleep(Duration::from_millis(20));
        crate::person::step(cx);
    }
    cx.quit();
}

/// The button that stops the build has the focus, and goes away with the build.
#[cfg(unix)]
#[test]
fn a_list_goes_on_when_what_had_the_focus_is_gone() {
    let (mut cx, _) = Drawn::context();
    let cx = &mut cx;
    let (desk, window) = building(READY_ON_A_WORD, cx);
    let has_focus = |cx: &mut TestAppContext| {
        look(window, cx, |window| window.find("stop").focused()) == Some(Some(true))
    };
    for _ in 0..60 {
        if has_focus(cx) {
            break;
        }
        press(window, "tab", cx);
    }
    assert!(has_focus(cx), "the keyboard reaches the button");
    open_the_list("about", window, cx);
    assert_eq!(rows(window, cx), ["About Wrensmith"]);
    write(&desk.home().join("go"), "").unwrap();
    crate::person::wait_work("The game is built", cx);
    read(cx);
    assert_eq!(rows(window, cx), ["About Wrensmith"]);
    let windows = cx.windows().len();
    press(window, "enter", cx);
    read(cx);
    assert_eq!(cx.windows().len(), windows + 1, "the window About came");
    cx.quit();
}

/// Returns what the list with every command shows now.
fn rows(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    let rows = look(window, cx, |window| {
        let rows = window.find_all_by_role(Role::ListBoxOption).into_iter();
        rows.map(|row| row.label().unwrap_or_default().to_owned())
            .collect()
    });
    rows.unwrap()
}

/// Asserts that the list has words for each command that can do nothing now.
///
/// It goes through the list once. To type each name took minutes on a busy computer.
fn assert_each_says_why(state: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let names: Vec<_> = cx.update(|cx| {
        let items = cx.global::<Menus>().items().iter();
        // The list does not name the command that opens it.
        let is_listed = |item: &&Item| {
            let action = item.action();
            action.is_some_and(|action| action.name() != "palette::OpenPalette")
        };
        items
            .filter(is_listed)
            .map(|item| item.name().to_string())
            .collect()
    });
    assert!(names.len() > 30, "{names:?}");
    act(window, "palette::OpenPalette", cx);
    read(cx);
    // Only the rows that fit in the list are drawn.
    let mut listed = BTreeSet::new();
    for _ in &names {
        listed.extend(rows(window, cx));
        press(window, "down", cx);
    }
    listed.extend(rows(window, cx));
    press(window, "escape", cx);
    read(cx);
    for name in names {
        let begin = format!("{name},");
        let row = listed
            .iter()
            .find(|row| **row == name || row.starts_with(&begin));
        assert!(
            row.is_some(),
            "{state}: {name} is not in the list: {listed:?}"
        );
    }
    for row in listed {
        assert!(!row.ends_with("not possible now"), "{state}: {row}");
    }
}

#[test]
fn every_grey_command_in_the_list_says_why() {
    let (mut cx, _) = Drawn::context();
    let cx = &mut cx;
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    let home = wait_id("home", cx);
    assert_each_says_why("no project", home, cx);
    let listed = in_the_list("fill the window", home, cx);
    let why = "Open a project first.";
    assert_eq!(listed, [not_now("Fill the window with this panel", why)]);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    assert_each_says_why("not trusted", window, cx);
    for (name, why) in [
        ("Stop the game", "No game runs now."),
        ("Stop the build", "No build runs now."),
        (
            "Use the newer library…",
            "You do not trust this project now.",
        ),
        (
            "Go back to the older library",
            "No newer library came into this game since you opened it.",
        ),
        ("Undo", "There is nothing to undo."),
        ("Save", "Open a scene first."),
        (
            "Cut",
            "This works while you type in a text, or with something chosen in a scene.",
        ),
    ] {
        let listed = in_the_list(name, window, cx);
        assert!(listed.contains(&not_now(name, why)), "{listed:?}");
    }
    // A panel at each place can do something else.
    for tab in ["scenes", "game", "problems"] {
        cx.update_window(window, |_, window, cx| {
            let data = serde_json::json!({ "tab": tab });
            let action = cx.build_action("panel::Open", Some(data)).unwrap();
            window.dispatch_action(action, cx);
        })
        .unwrap();
        read(cx);
        assert_each_says_why(tab, window, cx);
    }
    let name = "Move this panel to the bottom";
    let why = "This panel is there already.";
    assert_eq!(in_the_list(name, window, cx), [not_now(name, why)]);
    cx.quit();
}

fn not_now(name: &str, why: &str) -> String {
    format!("{name}, not possible now. {why}")
}

/// Returns what the list with every command shows for these words.
fn in_the_list(typed: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    open_the_list(typed, window, cx);
    let rows = rows(window, cx);
    press(window, "escape", cx);
    press(window, "escape", cx);
    read(cx);
    rows
}

/// The menus leave out what nobody can guess, and the list with every command explains it.
#[test]
fn what_the_menus_leave_out_has_its_reason_in_the_list() {
    let (mut cx, _) = Drawn::context();
    let cx = &mut cx;
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    // Then nothing is at the right. A panel that was hidden has the focus when it comes back.
    for name in ["panel::Toggle", "panel::Toggle", "panel::MoveLeft"] {
        cx.update_window(window, |_, window, cx| {
            let data = serde_json::json!({ "panel": "inspector" });
            let data = (name == "panel::Toggle").then_some(data);
            let action = cx.build_action(name, data).unwrap();
            window.dispatch_action(action, cx);
        })
        .unwrap();
        read(cx);
    }
    for (typed, name, why) in [
        (
            "delete the layout",
            "Delete the layout…",
            "First choose a layout that you saved.",
        ),
        (
            "right side",
            "Right side",
            "There is no panel on this side.",
        ),
        (
            "run the game",
            "Run the game",
            "You can run the game after you trust this project.",
        ),
    ] {
        let listed = in_the_list(typed, window, cx);
        assert!(listed.contains(&not_now(name, why)), "{listed:?}");
    }
    // The menus show what the window in front can do.
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    read(cx);
    let items = cx.update(|cx| cx.get_menus()).unwrap();
    let view = items.iter().find(|menu| menu.name == "View").unwrap();
    let names: Vec<_> = view.items.iter().filter_map(name_of).collect();
    assert!(names.contains(&"Left side"), "{names:?}");
    for name in ["Right side", "Delete the layout…"] {
        assert!(!names.contains(&name), "{name}: {names:?}");
    }
    cx.quit();
}

fn name_of(item: &OwnedMenuItem) -> Option<&str> {
    match item {
        OwnedMenuItem::Action { name, .. } => Some(name),
        _ => None,
    }
}
