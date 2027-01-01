// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project changes no setting of the person (DSK-13), and a later start of the app opens a
//! project (DSK-14).

use std::path::{Path, PathBuf};
use std::{fs, thread};

use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, VisualTestContext};
use wrensmith::theme::{Brightness, Contrast, Look, look};
use wrensmith_desktop::start::{self, Request, Start};
use wrensmith_project::settings::SettingsFiles;

use crate::desk::{Desk, wait_until, write};
use crate::person::*;

const DARK: &str = "[settings.interface]\ntheme = \"dark\"\n";
const STRONG: &str = "[settings.interface]\ncontrast = \"strong\"\n";

fn look_now(cx: &mut TestAppContext) -> Look {
    cx.update(|cx| look(cx))
}

/// Makes a game whose repository says this about the settings.
fn game(desk: &Desk, name: &str, settings: &str) -> PathBuf {
    let folder = desk.game(name, MAIN).unwrap();
    write(&folder.join("wrensmith.toml"), settings).unwrap();
    folder
}

fn come_forward(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
}

fn window_of(name: &str, cx: &mut TestAppContext) -> Option<AnyWindowHandle> {
    let title = format!("{name} - Wrensmith");
    let mut windows = cx.windows().into_iter();
    windows.find(|window| {
        let shown = VisualTestContext::from_window(*window, cx).window_title();
        shown.as_ref() == Some(&title)
    })
}

/// Opens a folder as a later start of the app does, with the request that it hands over.
fn start_again(desk: &Desk, folder: &Path, cx: &mut TestAppContext) {
    let (folders, folder) = (desk.folders().unwrap(), folder.to_owned());
    let second = thread::spawn(move || {
        let request = Request::open([folder]).unwrap();
        start::start(&folders, &request, SOON, |_| {}, |_| {}).unwrap()
    });
    assert!(wait_until(SOON, || step(cx), || second.is_finished()));
    let second = second.join().unwrap();
    assert!(matches!(second, Start::HandedOver { .. }), "{second:?}");
}

fn trust(name: &str, cx: &mut TestAppContext) -> AnyWindowHandle {
    click("trust", cx);
    wait_so("the window of the project", cx, |cx| {
        window_of(name, cx).is_some()
    });
    let window = window_of(name, cx).unwrap();
    come_forward(window, cx);
    window
}

/// A later start opens its project in the app that runs (DSK-14).
///
/// Only a person can see that a new window comes to the front, because the windows of a test do not.
#[gpui_kit::test]
fn a_later_start_opens_its_project_and_brings_an_open_one_forward(cx: &mut TestAppContext) {
    let in_front = |cx: &mut TestAppContext| cx.update(|cx| cx.active_window());
    let desk = new_desk();
    let (first, second) = (game(&desk, "first", ""), game(&desk, "second", ""));
    start(&desk, cx);
    open_folder(&first, cx);
    let first_window = trust("first", cx);

    start_again(&desk, &second, cx);
    let second_window = trust("second", cx);
    assert_ne!(first_window, second_window);
    let windows = cx.windows();
    assert!(windows.contains(&first_window), "the first one stays open");

    // A project that is open gets no second window, and no question.
    // The second one is in front now.
    for (folder, window) in [(&first, first_window), (&second, second_window)] {
        start_again(&desk, folder, cx);
        wait_so("the window of the project in front", cx, |cx| {
            in_front(cx) == Some(window)
        });
        assert_eq!(cx.windows(), windows);
    }
    cx.quit();
}

/// Nothing that a person opens goes away, whatever they answer about the one before it (DSK-14).
#[gpui_kit::test]
fn folders_that_come_during_a_question_wait_for_it(cx: &mut TestAppContext) {
    let desk = new_desk();
    let games = ["first", "second", "third"].map(|name| game(&desk, name, ""));
    start(&desk, cx);
    open_folder(&games[0], cx);
    wait_id("trust", cx);
    start_again(&desk, &games[1], cx);
    wait_words("“second” comes after this one.", cx);
    start_again(&desk, &games[2], cx);
    wait_words("2 more folders come after this one, first “second”.", cx);
    // Leaving the first one leaves only that one.
    click("cancel", cx);
    wait_words("Do you trust “second”?", cx);
    assert!(window_of("first", cx).is_none());
    trust("second", cx);
    wait_words("Do you trust “third”?", cx);
    trust("third", cx);
    cx.quit();
}

/// All windows have the look of the person, whatever project they show. The app does not even read
/// what a project says, because no setting can stand there yet.
#[gpui_kit::test]
fn a_trusted_project_with_a_theme_changes_nothing(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (night, day) = (game(&desk, "night", DARK), game(&desk, "day", STRONG));
    let own = desk.folders().unwrap().settings().join("settings.toml");
    write(&own, "interface.theme = \"light\"\n").unwrap();
    start(&desk, cx);
    let look_of_the_person = look_now(cx);
    assert_eq!(look_of_the_person.brightness, Brightness::Light);
    open_folder(&night, cx);
    let night_window = trust("night", cx);
    // The second one comes with a later start, which really opens it.
    start_again(&desk, &day, cx);
    let day_window = trust("day", cx);
    for window in [night_window, day_window] {
        come_forward(window, cx);
        assert_eq!(look_now(cx), look_of_the_person);
    }
    // A choice goes to the file of the person, also in the window of that project.
    act(night_window, "wrensmith::StrongContrast", cx);
    wait_so("the saved choice", cx, |_| {
        fs::read_to_string(&own).is_ok_and(|text| text.contains("strong"))
    });
    // The app read all its files again when this shows.
    write(&own, "interface.text_size = 150\n").unwrap();
    wait_so("the change of the person", cx, |cx| {
        look_now(cx).size.percent() == 150
    });
    for window in [day_window, night_window] {
        come_forward(window, cx);
        let look = look_now(cx);
        assert_eq!(look.brightness, Brightness::System);
        assert_eq!(look.contrast, Contrast::System);
    }
    let shared = fs::read_to_string(night.join("wrensmith.toml")).unwrap();
    assert_eq!(shared, DARK);
    let projects = SettingsFiles::new(&desk.folders().unwrap()).projects();
    assert_eq!(projects.unwrap(), []);
    cx.quit();
}
