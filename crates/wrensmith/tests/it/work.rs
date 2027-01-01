// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of background work: what runs in every window, how to stop it, and what came of it (DSK-10).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, WindowId};
use wrensmith_update::{Problem, Step};

use crate::desk::{Desk, write};
use crate::person::*;
use crate::stand_in::{StandIn, failed, loading, offered, preparing, ready};

/// Opens a project whose build waits for the file `go`, and returns its window.
fn build_that_waits(
    name: &str,
    desk: &Desk,
    cx: &mut TestAppContext,
) -> (PathBuf, AnyWindowHandle) {
    let folder = desk.game(name, MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    open_folder(&folder, cx);
    let before: Vec<WindowId> = cx
        .windows()
        .iter()
        .map(AnyWindowHandle::window_id)
        .collect();
    click("trust", cx);
    let window = wait_for("a new window", cx, |window| {
        !before.contains(&window.window_handle().window_id())
            && !window.find_all("project").is_empty()
    });
    wait_so("the trap", cx, |_| folder.join("ran").exists());
    (folder, window)
}

/// Clicks the button at the start of the bar of a window.
fn turn_list(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let button = center("work", window, cx);
    click_at(window, button, cx);
    step(cx);
}

/// Returns the numbers of the work that has this button, the oldest first.
///
/// On a busy computer the look at the tools comes into the list too, so no test knows a number before.
fn numbers(button: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<u64> {
    let found = look(window, cx, |window| {
        let has = |number: &u64| !window.find_all((button, *number)).is_empty();
        (1..20).filter(has).collect()
    });
    found.unwrap()
}

/// Clicks a button of one row, such as the second one that stops something. The oldest work is the first.
fn click_in_row(
    button: &'static str,
    row: usize,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    let number = *numbers(button, window, cx).get(row).unwrap();
    let place = look(window, cx, |window| {
        window.find((button, number)).bounds().center()
    });
    click_at(window, place.unwrap(), cx);
}

fn says(window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    words(window, cx).join("\n")
}

fn wait_says(window: AnyWindowHandle, text: &str, cx: &mut TestAppContext) {
    wait_so(text, cx, |cx| says(window, cx).contains(text));
}

/// Returns what the list tells a screen reader in this window without being open.
fn news(window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    let place = |said: &str| said.contains("herd: ") || said.contains("flock: ");
    words(window, cx)
        .into_iter()
        .filter(|it| place(it))
        .collect()
}

/// Brings a window to the front. Only the one in front says news, and a test has none there by itself.
fn to_the_front(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

/// The list is the same in every window, so work can be stopped from each of them.
#[gpui_kit::test]
fn the_build_of_another_window_can_be_stopped(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let (herd, first) = build_that_waits("herd", &desk, cx);
    wait_says(first, "Background work, 1 running", cx);
    act(first, "wrensmith::ShowProjects", cx);
    let (flock, second) = build_that_waits("flock", &desk, cx);
    wait_says(second, "Background work, 2 running", cx);

    turn_list(second, cx);
    let said = says(second, cx);
    for text in ["Building the game", "herd, ", "flock, ", "Busy for "] {
        assert!(said.contains(text), "{text} is missing: {said}");
    }
    // The oldest stands first, and that is the one of the other window.
    click_in_row("stop-work", 0, second, cx);
    wait_says(first, "The build is stopped", cx);
    wait_says(second, "You stopped the build", cx);
    wait_says(second, "Background work, 1 running", cx);
    // Only the page of the other window says it, and that one is not in front.
    assert!(news(second, cx).contains("You stopped the build"));
    assert!(!says(second, cx).contains("The build is stopped"));

    fs::write(flock.join("go"), "").unwrap();
    wait_work("The game is built", cx);
    wait_says(second, "flock, in ", cx);
    assert!(!herd.join("go").exists());

    click("clear-work", cx);
    wait_says(second, "Nothing is running", cx);
    press(second, "escape", cx);
    assert!(!says(second, cx).contains("Nothing is running"));

    // The menu opens it in the window in front, and the keyboard is in the list then.
    act(first, "wrensmith::ShowBackgroundWork", cx);
    let front = cx.update(|cx| cx.active_window()).unwrap();
    wait_says(front, "Nothing is running", cx);
    press(front, "escape", cx);
    assert!(!says(front, cx).contains("Nothing is running"));
}

/// Somebody who works elsewhere still has to hear of it, and then finds the place.
#[gpui_kit::test]
fn a_failure_waits_until_somebody_looks_and_leads_to_its_place(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", "fn main() { nothing() }\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_id("project", cx);
    to_the_front(window, cx);
    wait_work("The build failed", cx);
    wait_says(window, "Background work, 1 failed", cx);
    // The page in front says it, and a screen reader hears it only from there.
    assert_eq!(news(window, cx), "");
    turn_list(window, cx);
    let said = says(window, cx);
    assert!(
        said.contains("herd, 1 error. Repair it, and build again. "),
        "{said}"
    );
    assert!(
        !said.contains("1 failed"),
        "somebody looks at it now: {said}"
    );
    click_in_row("work-way", 0, window, cx);
    wait_so("the panel with the error", cx, |cx| {
        look(window, cx, |window| !window.find_all("problems").is_empty()) == Some(true)
    });

    // The window of the project can be gone, and the row still leads there.
    act(window, "wrensmith::CloseProject", cx);
    let home = wait_id("home", cx);
    turn_list(home, cx);
    click_in_row("work-way", 0, home, cx);
    wait_id("project", cx);
}

/// The page of the game can be hidden, and then the list is the only one that says it.
#[gpui_kit::test]
fn the_list_says_what_a_hidden_page_cannot_say(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let (herd, window) = build_that_waits("herd", &desk, cx);
    to_the_front(window, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let hides = serde_json::json!({ "panel": "game" });
        let action = cx.build_action("panel::Toggle", Some(hides)).unwrap();
        window.dispatch_action(action, cx);
    })
    .unwrap();
    wait_so("the page goes away", cx, |cx| {
        look(window, cx, |window| window.find_all("project").is_empty()) == Some(true)
    });
    fs::write(herd.join("go"), "").unwrap();
    wait_so("the news", cx, |cx| {
        news(window, cx).contains("The game is built")
    });
}

/// A build with its window goes away without an order of a person.
#[gpui_kit::test]
fn a_closed_window_leaves_its_build_in_the_list(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let (_herd, window) = build_that_waits("herd", &desk, cx);
    act(window, "wrensmith::CloseProject", cx);
    let home = wait_id("home", cx);
    turn_list(home, cx);
    wait_says(home, "The build has stopped", cx);
    assert!(!says(home, cx).contains("You stopped the build"));
}

/// A new version comes in without a window, and everything about it stands in the list.
#[gpui_kit::test]
fn a_new_version_stands_in_the_list_from_its_download_on(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    let updater = Arc::new(StandIn::new(offered()));
    desk.updater = Some(updater.updater());
    start(&desk, cx);
    let home = wait_id("home", cx);
    turn_list(home, cx);
    assert!(says(home, cx).contains("Nothing is running"));

    updater.becomes(&loading(31_000_000, Some(48_200_000)));
    wait_says(home, "Getting Wrensmith 0.3.0 ready", cx);
    assert!(says(home, cx).contains("31 of 48 MB"));
    click_in_row("stop-work", 0, home, cx);
    assert_eq!(updater.wanted(), ["stop"]);

    updater.becomes(&preparing());
    wait_says(home, "Checking the download", cx);
    assert!(
        numbers("stop-work", home, cx).is_empty(),
        "it ends by itself"
    );
    updater.becomes(&ready());
    wait_says(home, "ready", cx);
    updater.becomes(&failed(Step::Download, Problem::NoAnswer("no".into())));
    // Nothing was on its way any more, so nothing failed.
    assert!(!says(home, cx).contains("was not downloaded"));

    updater.becomes(&loading(1, None));
    wait_says(home, "1 MB so far", cx);
    updater.becomes(&failed(Step::Download, Problem::NoAnswer("no".into())));
    wait_says(home, "Wrensmith 0.3.0 was not downloaded", cx);
    click_in_row("work-way", 0, home, cx);
    assert_eq!(updater.wanted(), ["download"]);

    // A later try went well, so there is nothing to try again.
    updater.becomes(&ready());
    turn_list(home, cx);
    wait_says(home, "was not downloaded", cx);
    assert_eq!(numbers("work-way", home, cx).len(), 0);
}

/// Goes on with the Tab key until the only or the oldest button of this kind has the focus.
fn tab_to(button: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let number = *numbers(button, window, cx).first().unwrap();
    wait_so("the focus on the button", cx, |cx| {
        let has_focus = look(window, cx, |window| {
            window.find((button, number)).focused() == Some(true)
        });
        if has_focus != Some(true) {
            press(window, "tab", cx);
        }
        has_focus == Some(true)
    });
}

/// A row can go away while the keyboard is on its button. The next row must not get what was meant for it.
#[gpui_kit::test]
fn the_keyboard_never_stops_other_work(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let (herd, first) = build_that_waits("herd", &desk, cx);
    act(first, "wrensmith::ShowProjects", cx);
    let (_flock, second) = build_that_waits("flock", &desk, cx);
    wait_says(second, "Background work, 2 running", cx);
    turn_list(second, cx);
    tab_to("stop-work", second, cx);
    fs::write(herd.join("go"), "").unwrap();
    wait_says(second, "herd, in ", cx);
    step(cx);
    press(second, "enter", cx);
    step(cx);
    let said = says(second, cx);
    assert!(
        said.contains("Background work, 1 running") && !said.contains("It is stopping"),
        "{said}"
    );

    // The focus stays in the list, so the keyboard goes on from there, also after a button that goes away.
    tab_to("stop-work", second, cx);
    press(second, "enter", cx);
    wait_says(second, "You stopped the build", cx);
    press(second, "escape", cx);
    assert!(!says(second, cx).contains("You stopped the build"));
}

/// The build stands for the look at the tools that it waits for.
#[gpui_kit::test]
fn a_build_that_waits_for_the_tools_is_one_line(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    desk.system = wrensmith_project::System::Linux;
    desk.write("os-release", "ID=ubuntu\n").unwrap();
    desk.script("tools/pkg-config", "exit 0").unwrap();
    desk.script("tools/ldconfig", "echo libxkbcommon-x11.so.0")
        .unwrap();
    let hang = desk.path("hang");
    fs::write(&hang, "").unwrap();
    let waits = format!(
        "n=0; while [ -f '{}' ] && [ $n -lt 300 ]; do sleep 0.1; n=$((n + 1)); done\nexec /usr/bin/cc \"$@\"",
        hang.display()
    );
    desk.script("tools/cc", &waits).unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_id("project", cx);
    wait_says(window, "Still waiting for: C compiler", cx);
    wait_says(window, "Background work, 1 running", cx);
    turn_list(window, cx);
    assert_eq!(numbers("stop-work", window, cx).len(), 1);
    click_in_row("stop-work", 0, window, cx);
    wait_says(window, "You stopped the build", cx);
    // Nobody waits for the look any more, so it has a line of its own now.
    wait_says(window, "Background work, 1 running", cx);
    fs::remove_file(hang).unwrap();
}
