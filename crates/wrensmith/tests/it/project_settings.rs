// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a project sets for its own window, in the project and on this computer (DSK-13), and a
//! project that a later start of the app opens (DSK-14).

use std::path::{Path, PathBuf};
use std::{fs, thread};

use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, VisualTestContext};
use wrensmith::theme::{Brightness, Look, look};
use wrensmith_desktop::start::{self, Request, Start};
use wrensmith_project::ProjectRoot;
use wrensmith_project::settings::{Place, SettingsFiles, THEME, Theme};

use crate::desk::{Desk, wait_until, write};
use crate::person::*;

const DARK: &str = "[settings.interface]\ntheme = \"dark\"\n";
const LIGHT: &str = "[settings.interface]\ntheme = \"light\"\n";

fn look_now(cx: &mut TestAppContext) -> Look {
    cx.update(|cx| look(cx))
}

fn wait_brightness(what: &str, brightness: Brightness, cx: &mut TestAppContext) {
    wait_so(what, cx, |cx| look_now(cx).brightness == brightness);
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

#[gpui_kit::test]
fn each_window_has_the_settings_of_its_own_project(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (night, day) = (game(&desk, "night", DARK), game(&desk, "day", LIGHT));
    start(&desk, cx);
    assert_eq!(look_now(cx).brightness, Brightness::System);
    open_folder(&night, cx);
    wait_id("trust", cx);
    assert_eq!(
        look_now(cx).brightness,
        Brightness::System,
        "nobody trusts it"
    );
    let night_window = trust("night", cx);
    wait_brightness("the look of the first", Brightness::Dark, cx);
    // The second one comes with a later start, which really opens it.
    start_again(&desk, &day, cx);
    let day_window = trust("day", cx);
    wait_brightness("the look of the second", Brightness::Light, cx);
    come_forward(night_window, cx);
    assert_eq!(look_now(cx).brightness, Brightness::Dark);
    come_forward(day_window, cx);
    assert_eq!(look_now(cx).brightness, Brightness::Light);
    // Without its project a window has what the person set for everything.
    act(day_window, "wrensmith::StopTrusting", cx);
    wait_brightness("the look of the person", Brightness::System, cx);
    cx.quit();
}

#[gpui_kit::test]
fn a_change_of_the_files_of_a_project_is_heard(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = game(&desk, "night", DARK);
    start(&desk, cx);
    open_folder(&folder, cx);
    trust("night", cx);
    wait_brightness("the look of the project", Brightness::Dark, cx);
    // Somebody pulls a change, and nobody touches the window.
    write(&folder.join("wrensmith.toml"), LIGHT).unwrap();
    wait_brightness("the change in the project", Brightness::Light, cx);
    let files = SettingsFiles::new(&desk.folders().unwrap());
    let root = ProjectRoot::open(&folder).unwrap();
    let own = Place::LocalProject(&root);
    files.set(own, &THEME, &Theme::Dark).unwrap();
    wait_brightness("the change on this computer", Brightness::Dark, cx);
    cx.quit();
}

/// Otherwise the choice would have no effect, or change the project for everybody.
#[gpui_kit::test]
fn a_choice_that_the_project_makes_goes_to_this_computer(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = game(&desk, "night", DARK);
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = trust("night", cx);
    wait_brightness("the look of the project", Brightness::Dark, cx);
    act(window, "wrensmith::Light", cx);
    act(window, "wrensmith::StrongContrast", cx);
    assert_eq!(look_now(cx).brightness, Brightness::Light);
    let folders = desk.folders().unwrap();
    let files = SettingsFiles::new(&folders);
    let root = ProjectRoot::open(&folder).unwrap();
    wait_so("the saved choice", cx, |_| {
        files.read(Some(&root)).get(&THEME) == Theme::Light
    });
    assert_eq!(files.read(None).get(&THEME), Theme::System);
    let shared = fs::read_to_string(folder.join("wrensmith.toml")).unwrap();
    assert_eq!(shared, DARK);
    let own = folders.settings().join("settings.toml");
    wait_so("the choice for everything", cx, |_| {
        fs::read_to_string(&own).is_ok_and(|text| text.contains("strong"))
    });
    assert_eq!(look_now(cx).brightness, Brightness::Light);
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
    wait_words("updates.check can only stand in your own settings.", cx);
    cx.quit();
}

#[gpui_kit::test]
fn a_choice_that_the_file_of_a_project_refuses_stays_and_is_told(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = game(&desk, "night", DARK);
    let files = SettingsFiles::new(&desk.folders().unwrap());
    let root = ProjectRoot::open(&folder).unwrap();
    files
        .set(Place::LocalProject(&root), &THEME, &Theme::Dark)
        .unwrap();
    let own = files.projects().unwrap()[0].file.clone();
    let read_only = |is_read_only| {
        let mut rights = fs::metadata(&own).unwrap().permissions();
        rights.set_readonly(is_read_only);
        fs::set_permissions(&own, rights).unwrap();
    };
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = trust("night", cx);
    wait_brightness("the look of the project", Brightness::Dark, cx);
    read_only(true);
    act(window, "wrensmith::Light", cx);
    let name = own.file_name().unwrap().to_str().unwrap();
    let told = format!("{name} is read-only. Allow changes to it, and try again.");
    wait_words(&told, cx);
    assert_eq!(look_now(cx).brightness, Brightness::Light);
    read_only(false);
    click("try-again", cx);
    wait_so("the saved choice", cx, |_| {
        files.read(Some(&root)).get(&THEME) == Theme::Light
    });
    assert_eq!(look_now(cx).brightness, Brightness::Light);
    cx.quit();
}
