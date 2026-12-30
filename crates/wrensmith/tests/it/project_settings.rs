// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project changes no setting of the person and one that tries is told (DSK-13), and a later
//! start of the app opens a project (DSK-14).

use std::path::{Path, PathBuf};
use std::{fs, thread};

use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, VisualTestContext};
use wrensmith::theme::{Brightness, Look, look};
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

/// All windows have the look of the person, whatever project they show.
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
    wait_words(
        "interface.theme can only stand in your editor settings.",
        cx,
    );
    assert_eq!(look_now(cx), look_of_the_person);
    click("close-message", cx);
    // Somebody pulls a change, and nobody touches the window.
    let wrong = format!("{DARK}text_size = 200\n");
    write(&night.join("wrensmith.toml"), &wrong).unwrap();
    wait_words(
        "interface.text_size can only stand in your editor settings.",
        cx,
    );
    assert_eq!(look_now(cx), look_of_the_person);
    click("close-message", cx);
    // The second one comes with a later start, which really opens it.
    start_again(&desk, &day, cx);
    let day_window = trust("day", cx);
    wait_words(
        "interface.contrast can only stand in your editor settings.",
        cx,
    );
    for window in [night_window, day_window] {
        come_forward(window, cx);
        assert_eq!(look_now(cx), look_of_the_person);
    }
    // A choice goes to the file of the person, also in the window of that project.
    act(night_window, "wrensmith::Dark", cx);
    wait_so("the saved choice", cx, |_| {
        fs::read_to_string(&own).is_ok_and(|text| text.contains("dark"))
    });
    come_forward(day_window, cx);
    assert_eq!(look_now(cx).brightness, Brightness::Dark);
    let shared = fs::read_to_string(night.join("wrensmith.toml")).unwrap();
    assert_eq!(shared, wrong);
    let projects = SettingsFiles::new(&desk.folders().unwrap()).projects();
    assert_eq!(projects.unwrap(), []);
    // Without trust nothing of the project is told any more.
    act(day_window, "wrensmith::StopTrusting", cx);
    wait_so("the end of the message", cx, |cx| {
        let words = all_words(cx);
        !words.iter().any(|text| text.contains("interface.contrast"))
    });
    cx.quit();
}

/// A mistake is told with its file, and a setting that only the person may make does not count.
#[gpui_kit::test]
fn what_a_project_may_not_set_is_told(cx: &mut TestAppContext) {
    let desk = new_desk();
    let settings = "[settings]\nupdates.check = false\n[settings.interface]\ncontrast = 5\n";
    let folder = game(&desk, "odd", settings);
    let own = desk.folders().unwrap().settings().join("settings.toml");
    write(&own, "interface.theme = 5\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    trust("odd", cx);
    // One file after the other, and that of the person first.
    wait_words("Some settings in settings.toml do not count", cx);
    click("close-message", cx);
    wait_words("Some settings in wrensmith.toml do not count", cx);
    wait_words("updates.check can only stand in your editor settings.", cx);
    cx.quit();
}
