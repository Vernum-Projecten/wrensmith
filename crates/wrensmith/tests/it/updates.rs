// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A new version of the app: the button that tells it, the window with its changes, and the settings (Q-7).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use gpui_kit::http_client::FakeHttpClient;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, Window, px, size};
use wrensmith::theme::{InterfaceSize, Look, set_look};
use wrensmith::{About, CheckForUpdates, EditorSettings};
use wrensmith_update::{Amount, Keeper, Offer, Problem, State, Step};

use crate::another_folder::has;
use crate::desk::{Desk, write};
use crate::person::*;
use crate::stand_in::{StandIn, failed, loading, offer, offered, preparing, ready};

const WINDOW: &str = "update-window";

/// The app wanted nothing of the updater.
const NOTHING: [&str; 0] = [];

/// Starts the app with something that knows this about new versions.
fn begin(updater: StandIn, cx: &mut TestAppContext) -> (Desk, Arc<StandIn>) {
    begin_with(updater, "", cx)
}

fn begin_with(updater: StandIn, settings: &str, cx: &mut TestAppContext) -> (Desk, Arc<StandIn>) {
    let mut desk = new_desk();
    let updater = Arc::new(updater);
    desk.updater = Some(updater.updater());
    // A file that just changed is read again and again for some seconds.
    if !settings.is_empty() {
        let file = desk.folders().unwrap().settings().join("settings.toml");
        write(&file, settings).unwrap();
    }
    start(&desk, cx);
    wait_id("home", cx);
    (desk, updater)
}

fn check(cx: &mut TestAppContext) {
    cx.update(|cx| cx.dispatch_action(&CheckForUpdates));
    cx.run_until_parked();
}

/// Waits until the app asked for this, and for nothing else.
fn wait_wanted(updater: &StandIn, expected: &[&str], cx: &mut TestAppContext) {
    let all = std::cell::RefCell::new(Vec::new());
    wait_so(&format!("{expected:?}"), cx, |_| {
        let mut all = all.borrow_mut();
        all.extend(updater.wanted());
        *all == expected
    });
}

fn is_open(cx: &mut TestAppContext) -> bool {
    cx.run_until_parked();
    let windows = cx.windows();
    windows
        .into_iter()
        .any(|window| look(window, cx, |window| !window.find_all(WINDOW).is_empty()) == Some(true))
}

/// Returns the id of what has the focus.
fn focused(window: AnyWindowHandle, ids: &[&'static str], cx: &mut TestAppContext) -> String {
    let is_focused = |window: &Window, id: &'static str| {
        let found = window.find_all(id);
        found
            .first()
            .is_some_and(|found| found.focused() == Some(true))
    };
    let found = look(window, cx, |window| {
        ids.iter().find(|id| is_focused(window, id)).copied()
    });
    found.flatten().unwrap_or("nothing").to_owned()
}

/// Returns the names of the links that a screen reader finds, in the order of the letters.
fn links(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    let tree = look(window, cx, |window| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree.unwrap()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    let links = nodes.filter(|node| node["aria"]["role"] == "Link");
    let mut names: Vec<_> = links
        .filter_map(|link| Some(link["aria"]["label"].as_str()?.to_owned()))
        .collect();
    names.sort();
    names
}

#[gpui_kit::test]
fn an_answer_always_comes_to_who_asked(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(State::Unknown), cx);
    assert!(!is_open(cx));
    check(cx);
    wait_wanted(&updater, &["check"], cx);
    wait_words("Looking for a new version", cx);
    let checked = SystemTime::now();
    updater.becomes(&State::Newest { checked });
    let window = wait_words("You have the newest version", cx);
    // A second question goes to the same window.
    check(cx);
    wait_wanted(&updater, &["check"], cx);
    let windows = look(window, cx, |window| window.find_all(WINDOW).len());
    assert_eq!(windows, Some(1));
    press(window, "enter", cx);
    assert!(!is_open(cx), "the button with the focus closes it");
}

#[gpui_kit::test]
fn a_new_version_is_told_with_a_button_and_opens_nothing(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(State::Unknown), cx);
    let window = cx.windows()[0];
    assert_eq!(
        look(window, cx, |window| window.find_all("update").len()),
        Some(0)
    );
    updater.becomes(&offered());
    wait_words("Update to 0.3.0", cx);
    assert!(!is_open(cx));
    click("update", cx);
    let window = wait_words("Wrensmith 0.3.0 is here", cx);
    let said = words(window, cx).join("\n");
    for text in [
        "The download is 48 MB.",
        "30 January 2027",
        "0.2.0",
        "The 3D view goes on after the computer slept.",
    ] {
        assert!(said.contains(text), "{text} is missing: {said}");
    }
    assert_eq!(updater.wanted(), NOTHING, "looking asks for nothing");
}

#[gpui_kit::test]
fn each_answer_does_what_it_says(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(offered()), cx);
    for (button, wanted) in [("skip", "skip"), ("leave", "later")] {
        click("update", cx);
        wait_id(WINDOW, cx);
        click(button, cx);
        wait_wanted(&updater, &[wanted], cx);
        assert!(!is_open(cx), "{button} closes the window");
    }
    click("update", cx);
    wait_id(WINDOW, cx);
    click("install", cx);
    wait_wanted(&updater, &["download"], cx);
    updater.becomes(&loading(31_000_000, Some(48_200_000)));
    wait_words("Downloading, 31 of 48 MB.", cx);
    wait_words("Downloading 64%", cx);
    click("stop-download", cx);
    wait_wanted(&updater, &["stop"], cx);
    updater.becomes(&preparing());
    wait_words("It starts once to see whether it works here.", cx);
    updater.becomes(&ready());
    wait_words("It is installed when you quit Wrensmith.", cx);
}

/// The update gets ready by itself, and then "Restart" stands where another button was.
#[gpui_kit::test]
fn a_click_for_another_button_restarts_nothing(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(preparing()), cx);
    click("update", cx);
    let window = wait_id(WINDOW, cx);
    read(cx);
    updater.becomes(&ready());
    cx.run_until_parked();
    let restart = look(window, cx, |window| {
        window.find("restart").bounds().center()
    });
    let restart = restart.unwrap();
    click_at(window, restart, cx);
    assert_eq!(updater.wanted(), NOTHING);
    read(cx);
    click_at(window, restart, cx);
    assert_eq!(updater.wanted(), ["install and start"]);
}

/// A focus that disappears with its button would leave the keyboard without the window.
#[gpui_kit::test]
fn the_keyboard_can_do_all_of_it(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(offered()), cx);
    click("update", cx);
    let window = wait_id(WINDOW, cx);
    let buttons = ["skip", "leave", "install", "stop-download", "restart"];
    assert_eq!(focused(window, &buttons, cx), "leave");
    press(window, "tab", cx);
    assert_eq!(focused(window, &buttons, cx), "install");
    press(window, "enter", cx);
    wait_wanted(&updater, &["download"], cx);
    updater.becomes(&loading(1, None));
    wait_words("Downloading, 1 MB so far.", cx);
    for _ in 0..3 {
        if focused(window, &buttons, cx) == "stop-download" {
            break;
        }
        press(window, "tab", cx);
    }
    press(window, "space", cx);
    wait_wanted(&updater, &["stop"], cx);
    press(window, "escape", cx);
    assert!(!is_open(cx));
    assert_eq!(updater.wanted(), NOTHING, "escape decides nothing");
}

#[gpui_kit::test]
fn a_ready_version_goes_in_at_the_end(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(ready()), cx);
    wait_words("Restart to update", cx);
    act(cx.windows()[0], "wrensmith::Quit", cx);
    cx.quit();
    assert_eq!(updater.wanted(), ["install"]);
}

/// The app looks by itself and finds that the version was taken back. Nobody waits before the window then.
#[gpui_kit::test]
fn a_ready_version_that_was_taken_back_goes_out(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(ready()), cx);
    click("update", cx);
    wait_id("restart", cx);
    updater.becomes(&State::Unknown);
    wait_wanted(&updater, &["check"], cx);
    updater.becomes(&State::Newest {
        checked: SystemTime::now(),
    });
    let window = wait_words("You have the newest version", cx);
    click("leave", cx);
    wait_so("no button", cx, |cx| !has("update", window, cx));
    // Without the window nobody has to know.
    updater.becomes(&ready());
    wait_id("update", cx);
    updater.becomes(&State::Unknown);
    wait_so("no button", cx, |cx| !has("update", window, cx));
    assert_eq!(updater.wanted(), NOTHING);
}

/// Who changes their mind after the download gets rid of it.
#[gpui_kit::test]
fn a_ready_version_can_be_skipped(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(ready()), cx);
    click("update", cx);
    click("skip", cx);
    wait_wanted(&updater, &["skip"], cx);
    updater.becomes(&State::Declined(Arc::new(offer())));
    let window = cx.windows()[0];
    wait_so("no button", cx, |cx| !has("update", window, cx));
}

/// The system gives the app only a moment at the end of a session.
#[gpui_kit::test]
fn a_ready_version_waits_when_the_system_ends_the_app(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(ready()), cx);
    wait_words("Restart to update", cx);
    cx.quit();
    assert_eq!(updater.wanted(), NOTHING);
}

/// The updater knows whether a version is ready, and the last state that the app heard can be a check.
#[gpui_kit::test]
fn a_check_at_the_end_does_not_keep_a_version_out(cx: &mut TestAppContext) {
    let offer = Some(Arc::new(offer()));
    let (_desk, updater) = begin(StandIn::new(State::Checking { offer }), cx);
    wait_words("Update to 0.3.0", cx);
    act(cx.windows()[0], "wrensmith::Quit", cx);
    cx.quit();
    assert_eq!(updater.wanted(), ["install"]);
}

#[gpui_kit::test]
async fn a_restart_starts_what_took_the_place(cx: &mut TestAppContext) {
    for takes_its_place in [true, false] {
        let mut cx = cx.new_app();
        let mut updater = StandIn::new(ready());
        updater.installed = Some("/there/Wrensmith".into());
        updater.takes_its_place = takes_its_place;
        let (_desk, updater) = begin(updater, &mut cx);
        let starts = cx.expect_restart();
        click("update", &mut cx);
        wait_id(WINDOW, &mut cx);
        click("restart", &mut cx);
        cx.run_until_parked();
        assert_eq!(updater.wanted(), ["install and start"]);
        let (program, _) = starts.await.unwrap();
        // The old one starts again when the new one could not take its place.
        assert_eq!(program, Some("/there/Wrensmith".into()));
        cx.quit();
        assert_eq!(updater.wanted(), NOTHING, "it is installed once");
    }
}

#[gpui_kit::test]
fn a_restart_names_the_build_that_it_ends(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    let updater = Arc::new(StandIn::new(ready()));
    desk.updater = Some(updater.updater());
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_so("the build", cx, |_| folder.join("ran").exists());
    // The start screen goes once the project is there.
    wait_so("one window", cx, |cx| cx.windows().len() == 1);
    click("update", cx);
    wait_words("Ready. One thing is still running:", cx);
    let window = wait_words("The build of herd goes on.", cx);
    assert_eq!(updater.wanted(), NOTHING, "only a yes restarts it");
    // It is quiet for a day then, and still goes in at the end.
    click("leave", cx);
    wait_wanted(&updater, &["later"], cx);
    click("update", cx);
    wait_words("The build of herd goes on.", cx);
    wait_words(
        "Without a restart, the update is installed when you quit",
        cx,
    );
    write(&folder.join("go"), "").unwrap();
    wait_work("It is installed when you quit Wrensmith.", cx);
    assert!(cx.windows().contains(&window));
}

/// The window of one project hears nothing of another one by itself.
#[gpui_kit::test]
fn the_window_follows_a_build_of_another_project(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    let builds = desk.game("herd", MAIN).unwrap();
    write(&builds.join("build.rs"), TRAP).unwrap();
    let other = desk.game("farm", MAIN).unwrap();
    let updater = Arc::new(StandIn::new(ready()));
    desk.updater = Some(updater.updater());
    start(&desk, cx);
    open_folder(&builds, cx);
    click("trust", cx);
    wait_so("the build", cx, |_| builds.join("ran").exists());
    wait_so("one window", cx, |cx| cx.windows().len() == 1);
    let first = cx.windows()[0];
    act(first, "wrensmith::ShowProjects", cx);
    open_folder(&other, cx);
    click("open-without-trust", cx);
    wait_so("two projects", cx, |cx| {
        !cx.windows()
            .into_iter()
            .any(|window| has("home", window, cx))
            && cx.windows().len() == 2
    });
    let windows = cx.windows();
    let second = windows.into_iter().find(|window| *window != first);
    let second = second.unwrap();
    cx.update_window(second, |_, window, _| window.activate_window())
        .unwrap();
    check(cx);
    assert_eq!(wait_id(WINDOW, cx), second);
    wait_words("The build of herd goes on.", cx);
    write(&builds.join("go"), "").unwrap();
    wait_so("the end of the build", cx, |cx| {
        let words = drawn_words(second, cx);
        words
            .iter()
            .any(|text| text.contains("It is installed when you quit Wrensmith."))
    });
}

/// The look of each day would take the changes and the buttons away for a moment, and the focus for good.
#[gpui_kit::test]
fn the_app_does_not_ask_while_the_window_is_open(cx: &mut TestAppContext) {
    let mut updater = StandIn::new(ready());
    updater.is_due = true;
    let (_desk, updater) = begin(updater, cx);
    wait_wanted(&updater, &["check by the app"], cx);
    click("update", cx);
    wait_id(WINDOW, cx);
    cx.executor().advance_clock(Duration::from_hours(3));
    cx.run_until_parked();
    assert_eq!(updater.wanted(), NOTHING);
    click("leave", cx);
    cx.executor().advance_clock(Duration::from_hours(1));
    wait_wanted(&updater, &["check by the app"], cx);
}

/// Nobody closes the dialog then, and it is gone.
#[gpui_kit::test]
fn a_window_that_closes_takes_the_dialog_with_it(cx: &mut TestAppContext) {
    let mut updater = StandIn::new(State::Unknown);
    updater.is_due = true;
    let (_desk, updater) = begin(updater, cx);
    wait_wanted(&updater, &["check by the app"], cx);
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    let settings = wait_id("text-size", cx);
    cx.update_window(settings, |_, window, _| window.activate_window())
        .unwrap();
    check(cx);
    wait_wanted(&updater, &["check"], cx);
    assert_eq!(wait_id(WINDOW, cx), settings);
    cx.update_window(settings, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    updater.is_seen.store(false, Ordering::Relaxed);
    updater.becomes(&not_in_place());
    wait_words("Update failed", cx);
    assert!(!updater.is_seen.load(Ordering::Relaxed));
    updater.becomes(&offered());
    wait_words("Update to 0.3.0", cx);
    cx.executor().advance_clock(Duration::from_hours(1));
    wait_wanted(&updater, &["check by the app"], cx);
}

/// Returns what the start after a failed update knows, which is no offer.
fn not_in_place() -> State {
    State::Failed {
        step: Step::PutInPlace,
        problem: Arc::new(Problem::NotInPlace("0.3.0".parse().unwrap())),
        offer: None,
    }
}

/// The question comes before anything can answer it.
#[gpui_kit::test]
fn an_early_question_hides_no_failure(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    let updater = Arc::new(StandIn::new(not_in_place()));
    desk.updater = Some(updater.updater());
    cx.executor().allow_parking();
    cx.update(wrensmith::start);
    let folders = desk.folders().unwrap();
    cx.update(|cx| wrensmith::open_with(&folders, Ok(desk.outside()), cx));
    while cx.windows().is_empty() {
        cx.executor().tick();
    }
    cx.update(|cx| cx.dispatch_action(&CheckForUpdates));
    wait_words("The update did not work", cx);
    assert_eq!(updater.wanted(), NOTHING);
    assert!(updater.is_seen.load(Ordering::Relaxed));
}

/// An answer about versions would hide it, and then it could go wrong again and again.
#[gpui_kit::test]
fn a_version_that_did_not_take_its_place_is_told_first(cx: &mut TestAppContext) {
    let mut updater = StandIn::new(not_in_place());
    updater.is_due = true;
    let (_desk, updater) = begin(updater, cx);
    wait_words("Update failed", cx);
    cx.executor().advance_clock(Duration::from_hours(1));
    cx.run_until_parked();
    assert_eq!(updater.wanted(), NOTHING);
    assert!(!updater.is_seen.load(Ordering::Relaxed));
    // The menu asks for new versions, and this is the first thing to know about them.
    check(cx);
    wait_words("The update did not work", cx);
    assert_eq!(updater.wanted(), NOTHING);
    assert!(updater.is_seen.load(Ordering::Relaxed));
    click("try-again", cx);
    wait_wanted(&updater, &["check"], cx);
}

#[gpui_kit::test]
fn the_window_says_how_old_the_answer_is(cx: &mut TestAppContext) {
    let (_desk, updater) = begin(StandIn::new(State::Unknown), cx);
    check(cx);
    let checked = SystemTime::now();
    updater.becomes(&State::Newest { checked });
    wait_words("Checked just now.", cx);
    let checked = checked.checked_sub(Duration::from_mins(5)).unwrap();
    updater.becomes(&State::Newest { checked });
    wait_words("Checked 5 minutes ago.", cx);
}

/// The second click of a double click on "Install update" must not stop the download.
#[gpui_kit::test]
fn stop_stands_in_another_place_than_install(cx: &mut TestAppContext) {
    for text in [100, 200] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let (_desk, updater) = begin(StandIn::new(offered()), cx);
        let look_of_text = Look {
            size: InterfaceSize::new(text),
            ..Look::default()
        };
        cx.update(|cx| set_look(look_of_text, cx));
        click("update", cx);
        let window = wait_id("install", cx);
        let place = |id: &'static str, cx: &mut TestAppContext| {
            look(window, cx, |window| window.find(id).bounds()).unwrap()
        };
        let install = place("install", cx);
        updater.becomes(&State::Downloading {
            offer: Arc::new(offer()),
            amount: Amount {
                done: 1,
                total: Some(2),
            },
        });
        wait_id("stop-download", cx);
        let stop = place("stop-download", cx);
        assert!(!stop.intersects(&install), "{text}: {stop:?} {install:?}");
    }
}

#[gpui_kit::test]
fn a_problem_says_what_helps(cx: &mut TestAppContext) {
    let (desk, updater) = begin(StandIn::new(offered()), cx);
    click("update", cx);
    wait_id(WINDOW, cx);
    updater.becomes(&failed(Step::Download, Problem::DiskFull("full".into())));
    wait_words("The update did not work", cx);
    wait_words("Your Wrensmith works as before.", cx);
    wait_words("The disk is full. Make room, and try again.", cx);
    wait_words("Update failed", cx);
    click("try-again", cx);
    wait_wanted(&updater, &["download"], cx);
    let theirs = Problem::NoFolder {
        folder: desk.home().join("downloads"),
        cause: "no".into(),
    };
    updater.becomes(&failed(Step::Download, theirs));
    wait_words("Wrensmith may not write in the folder", cx);
    let window = wait_id("folder", cx);
    let named = look(window, cx, |window| {
        window.find("folder").label().map(ToString::to_string)
    });
    let named = named.flatten().unwrap();
    assert!(named.ends_with("downloads"), "{named}");
    wait_words("Make sure that this folder is yours, and try again.", cx);
    let link = Problem::NotAFolder(desk.home().join("downloads"));
    updater.becomes(&failed(Step::Download, link));
    wait_words("A link, a file or another disk stands in the place of", cx);
    wait_words("Move it away, and try again.", cx);
    click("try-again", cx);
    wait_wanted(&updater, &["download"], cx);
    let outside = Problem::OutsideOfTheProfile(desk.home().join("downloads"));
    updater.becomes(&failed(Step::Download, outside));
    wait_words("leads to a place where other users of this computer", cx);
    click("download", cx);
    let opened = cx.opened_url();
    assert!(opened.is_some_and(|page| page.ends_with("/releases")));
    updater.becomes(&failed(Step::Prepare, Problem::DoesNotStart("no".into())));
    wait_words("Wrensmith 0.3.0 does not start on this computer", cx);
    click("skip", cx);
    wait_wanted(&updater, &["skip"], cx);
    // A check that failed tries the check again.
    updater.becomes(&failed(Step::Check, Problem::NoAnswer("no".into())));
    check(cx);
    wait_wanted(&updater, &["check"], cx);
    wait_words("Wrensmith could not look for a new version", cx);
    click("try-again", cx);
    wait_wanted(&updater, &["check"], cx);
}

/// The words scroll then, and a person still reaches every button.
#[gpui_kit::test]
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
fn the_buttons_stay_below_a_long_problem_in_large_text(cx: &mut TestAppContext) {
    let name = "alexandra.vandenberghe".repeat(4);
    let folder = format!(r"C:\Users\{name}\AppData\Local\eu.wrensmith.Wrensmith");
    let problem = Problem::OutsideOfTheProfile(folder.into());
    let (_desk, _updater) = begin(StandIn::new(failed(Step::Download, problem)), cx);
    let look_of_text = Look {
        size: InterfaceSize::LARGEST,
        ..Look::default()
    };
    cx.update(|cx| set_look(look_of_text, cx));
    let window = cx.windows()[0];
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    step(cx);
    check(cx);
    wait_words("leads to a place where other users of this computer", cx);
    let place = |id: &'static str, cx: &mut TestAppContext| {
        look(window, cx, |window| window.find(id).bounds()).unwrap()
    };
    for id in ["leave", "try-again", "download"] {
        let button = place(id, cx);
        // The dialog leaves this much free around it.
        assert!(button.bottom() <= px(484.), "{id} is at {button:?}");
    }
    let before = place("why", cx);
    // The dialog can take the focus a moment after its words are there.
    wait_so("the words scroll", cx, |cx| {
        press(window, "pagedown", cx);
        place("why", cx).top() < before.top()
    });
}

/// Somebody who can put a file in the place of ours is the one that we have to hear of.
#[gpui_kit::test]
fn a_file_from_somebody_else_leads_to_us(cx: &mut TestAppContext) {
    let (_desk, _updater) = begin(
        StandIn::new(failed(Step::Prepare, Problem::NotTrusted("other".into()))),
        cx,
    );
    click("update", cx);
    wait_words("The file is not from us, or somebody changed it.", cx);
    let window = wait_words("tell us", cx);
    let buttons = ["leave", "try-again"];
    press(window, "shift-tab", cx);
    assert_eq!(focused(window, &buttons, cx), "nothing");
    press(window, "enter", cx);
    let opened = cx.opened_url();
    assert!(
        opened
            .as_ref()
            .is_some_and(|page| page.ends_with("/security/policy")),
        "{opened:?}"
    );
}

/// The person installed these in another way, so the app does not replace them.
#[gpui_kit::test]
fn a_copy_that_somebody_else_updates_has_no_install_button(cx: &mut TestAppContext) {
    let page = "https://example.com/wrensmith.deb";
    for (keeper, deb, says, has) in [
        (
            Keeper::DebPackage,
            Some(page),
            "as a .deb package",
            "download",
        ),
        (Keeper::Elsewhere, None, "in another way", "releases"),
        (
            Keeper::Unmoved,
            None,
            "Move Wrensmith to Applications",
            "skip",
        ),
    ] {
        let mut cx = cx.new_app();
        let mut updater = StandIn::new(State::Offered(Arc::new(Offer {
            deb: deb.map(ToOwned::to_owned),
            ..offer()
        })));
        updater.keeper = keeper;
        let (_desk, updater) = begin(updater, &mut cx);
        click("update", &mut cx);
        let window = wait_words(says, &mut cx);
        let found = look(window, &mut cx, |window| {
            (window.find_all("install").len(), window.find_all(has).len())
        });
        assert_eq!(found, Some((0, 1)), "{keeper:?}");
        if has == "download" {
            click(has, &mut cx);
            assert_eq!(cx.opened_url().as_deref(), deb);
        }
        assert_eq!(updater.wanted(), NOTHING);
        cx.quit();
    }
}

/// The text comes from the internet, and it can do nothing by itself.
#[gpui_kit::test]
fn the_text_of_a_version_does_nothing_by_itself(cx: &mut TestAppContext) {
    let mut offer = offer();
    offer.changes.truncate(1);
    offer.changes[0].text = "<b onclick=\"x\">bold</b> ![a picture](https://example.com/a.png) \
                             [bad](file:///etc/passwd) [worse](wrensmith://x) \
                             [good](https://example.com/page)"
        .to_owned();
    let (_desk, _updater) = begin(StandIn::new(State::Offered(Arc::new(offer))), cx);
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    let internet = FakeHttpClient::create(move |_| {
        counted.fetch_add(1, Ordering::Relaxed);
        async { Err(std::io::Error::other("nobody is there").into()) }
    });
    cx.update(|cx| cx.set_http_client(internet));
    click("update", cx);
    let window = wait_id(WINDOW, cx);
    cx.run_until_parked();
    assert_eq!(
        asked.load(Ordering::Relaxed),
        0,
        "the picture was asked for"
    );
    assert_eq!(cx.opened_url(), None);
    let said = words(window, cx).join("\n");
    assert!(
        said.contains("<b onclick=\"x\">bold</b>"),
        "HTML stays text: {said}"
    );
    assert_eq!(links(window, cx), ["All releases", "good"]);
    // Before "Later" stand "Skip this version", "All releases" and then the text.
    for _ in 0..3 {
        press(window, "shift-tab", cx);
    }
    press(window, "enter", cx);
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/page"));
}

#[gpui_kit::test]
fn the_app_asks_by_itself_only_when_it_may(cx: &mut TestAppContext) {
    for (settings, is_due, expected) in [
        ("", true, vec!["check by the app"]),
        ("", false, Vec::new()),
        ("[updates]\ncheck = false\n", true, Vec::new()),
    ] {
        let mut cx = cx.new_app();
        let mut updater = StandIn::new(State::Unknown);
        updater.is_due = is_due;
        let (_desk, updater) = begin_with(updater, settings, &mut cx);
        // A second message shows that the first moment is over.
        updater.becomes(&offered());
        wait_words("Update to 0.3.0", &mut cx);
        assert_eq!(updater.wanted(), expected, "{settings:?} {is_due}");
        // It looks once an hour whether a day passed.
        cx.executor().advance_clock(Duration::from_hours(1));
        cx.run_until_parked();
        assert_eq!(updater.wanted(), expected, "{settings:?} {is_due}");
        cx.quit();
    }
}

#[gpui_kit::test]
fn the_settings_say_the_version_and_turn_the_question_off(cx: &mut TestAppContext) {
    let mut updater = StandIn::new(offered());
    updater.is_due = true;
    updater.checked = Mutex::new(SystemTime::now().checked_sub(Duration::from_mins(5)));
    let (desk, updater) = begin(updater, cx);
    wait_wanted(&updater, &["check by the app"], cx);
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    let window = wait_id("text-size", cx);
    let place = look(window, cx, |window| {
        window.find_by_label("Updates").bounds().center()
    });
    click_at(window, place.unwrap(), cx);
    wait_id("look-for-versions", cx);
    let said = words(window, cx).join("\n");
    for text in [
        concat!("Wrensmith ", env!("CARGO_PKG_VERSION")),
        "Update to 0.3.0",
        "5 minutes ago",
        "It is the only thing that Wrensmith asks the internet by itself.",
    ] {
        assert!(said.contains(text), "{text} is missing: {said}");
    }
    let whole = look(window, cx, |window| {
        let check = window.find("check-now");
        check.description().map(ToOwned::to_owned)
    });
    assert!(whole.flatten().unwrap().starts_with("Last checked: "));
    let file = desk.folders().unwrap().settings().join("settings.toml");
    let has = |text: &str| std::fs::read_to_string(&file).unwrap().contains(text);
    click("updates-check", cx);
    wait_so("the setting", cx, |_| has("check = false"));
    cx.executor().advance_clock(Duration::from_hours(2));
    cx.run_until_parked();
    assert_eq!(updater.wanted(), NOTHING, "it asks no more");
    // It counts at once, and asks at once when it is time.
    click("updates-check", cx);
    wait_wanted(&updater, &["check by the app"], cx);
    click("check-now", cx);
    wait_wanted(&updater, &["check"], cx);
    wait_words("Wrensmith 0.3.0 is here", cx);
}

#[gpui_kit::test]
fn a_person_can_get_test_versions(cx: &mut TestAppContext) {
    let mut test = offer();
    test.version = "0.3.0-rc.1".parse().unwrap();
    let mut updater = StandIn::new(State::Offered(Arc::new(test)));
    updater.is_due = true;
    let (desk, updater) = begin_with(updater, "updates.test_versions = true\n", cx);
    wait_wanted(&updater, &["test versions", "check by the app"], cx);
    click("update", cx);
    wait_words("Wrensmith 0.3.0-rc.1 is here", cx);
    wait_words(
        "It is a test version of 0.3.0 and can have more faults.",
        cx,
    );
    click("leave", cx);
    wait_wanted(&updater, &["later"], cx);
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    let window = wait_id("text-size", cx);
    let place = look(window, cx, |window| {
        window.find_by_label("Updates").bounds().center()
    });
    click_at(window, place.unwrap(), cx);
    wait_id("test-versions", cx);
    let file = desk.folders().unwrap().settings().join("settings.toml");
    for (wanted, line) in [
        ("no test versions", "test_versions = false"),
        ("test versions", "test_versions = true"),
    ] {
        click("updates-test-versions", cx);
        wait_wanted(&updater, &[wanted, "check by the app"], cx);
        wait_so("the setting", cx, |_| {
            std::fs::read_to_string(&file).unwrap().contains(line)
        });
    }
}

/// Nobody touches the app, and the words get older.
#[gpui_kit::test]
fn the_last_look_in_the_settings_gets_older_by_itself(cx: &mut TestAppContext) {
    let ago = |minutes| SystemTime::now().checked_sub(Duration::from_mins(minutes));
    let mut updater = StandIn::new(offered());
    updater.checked = Mutex::new(ago(5));
    let (_desk, updater) = begin(updater, cx);
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    let window = wait_id("text-size", cx);
    let place = look(window, cx, |window| {
        window.find_by_label("Updates").bounds().center()
    });
    click_at(window, place.unwrap(), cx);
    let has = |words: Vec<String>, text: &str| words.iter().any(|it| it.contains(text));
    assert!(has(words(window, cx), "5 minutes ago"));
    // A tip and the like come after the click, and they draw the window too.
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    *updater.checked.lock().unwrap() = ago(20);
    cx.executor().advance_clock(Duration::from_mins(1));
    cx.run_until_parked();
    assert!(has(drawn_words(window, cx), "20 minutes ago"));
}

/// About is too small to have the window over it.
#[gpui_kit::test]
fn the_window_opens_beside_about(cx: &mut TestAppContext) {
    let (_desk, _updater) = begin(StandIn::new(offered()), cx);
    let main = cx.windows()[0];
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
    let about = cx.windows().into_iter().find(|window| *window != main);
    cx.update_window(about.unwrap(), |_, window, _| window.activate_window())
        .unwrap();
    click("check-for-updates", cx);
    assert_eq!(wait_id(WINDOW, cx), main);
}

/// Nothing starts programs here, so nothing can install a version either.
#[gpui_kit::test]
fn an_app_that_cannot_look_says_so(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    wait_id("home", cx);
    check(cx);
    wait_words("Wrensmith could not look for a new version", cx);
    click("leave", cx);
    assert!(!is_open(cx));
}
