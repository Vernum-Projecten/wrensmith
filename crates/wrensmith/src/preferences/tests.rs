// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The look and the language come from the files, and a choice is never lost silently.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::component::ActiveTheme;
use gpui_kit::{
    AppContext, Context, IntoElement, Render, TestAppContext, VisualTestContext, Window,
    WindowOptions, div,
};

use super::{Preferences, look_again};
use crate::messages::Topic;
use crate::messages::tests::{click, open_topics, words_of};
use crate::process::tests::start_app;
use crate::theme::{Brightness, Contrast, Look, look};
use crate::theme::{Dark, Larger, Light, NormalSize, StrongContrast};

fn file(around: &Path) -> PathBuf {
    around.join("settings/settings.toml")
}

fn write(around: &Path, text: &str) {
    fs::create_dir_all(around.join("settings")).unwrap();
    fs::write(file(around), text).unwrap();
}

fn read(around: &Path) -> String {
    fs::read_to_string(file(around)).unwrap_or_default()
}

fn look_now(cx: &mut TestAppContext) -> Look {
    cx.update(|cx| look(cx))
}

fn read_again(cx: &mut TestAppContext) {
    cx.update(look_again);
    cx.run_until_parked();
}

fn set_read_only(file: &Path, read_only: bool) {
    let mut permissions = fs::metadata(file).unwrap().permissions();
    permissions.set_readonly(read_only);
    fs::set_permissions(file, permissions).unwrap();
}

/// A window that counts how often it is drawn, and remembers the first look.
struct Probe {
    draws: Rc<Cell<u32>>,
    first: Rc<Cell<Option<(bool, f32)>>>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws.set(self.draws.get() + 1);
        if self.first.get().is_none() {
            let theme = cx.theme();
            self.first
                .set(Some((theme.is_dark(), theme.font_size.into())));
        }
        div()
    }
}

type FirstLook = Rc<Cell<Option<(bool, f32)>>>;

fn open_probe(cx: &mut TestAppContext) -> (Rc<Cell<u32>>, FirstLook) {
    let (draws, first) = (Rc::new(Cell::new(0)), FirstLook::default());
    let probe = Probe {
        draws: Rc::clone(&draws),
        first: Rc::clone(&first),
    };
    cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| probe)).detach();
    });
    cx.run_until_parked();
    (draws, first)
}

#[gpui_kit::test]
fn the_first_frame_has_the_look_of_the_files(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[interface]\ntheme = \"dark\"\ncontrast = \"strong\"\ntext_size = 200\n",
    );
    cx.executor().allow_parking();
    let folders = crate::process::tests::folders(around.path());
    let crate::process::Beginning::First(begun) = crate::process::begin(Some(&folders), []) else {
        panic!("another app has this folder");
    };
    cx.update(crate::start);
    cx.update(|cx| begun.connect(cx));
    // No task in the background ran yet.
    let look = look_now(cx);
    assert_eq!(look.brightness, Brightness::Dark);
    assert_eq!(look.contrast, Contrast::Strong);
    assert_eq!(look.size.percent(), 200);
    let (_, first) = open_probe(cx);
    let (dark, size) = first.get().unwrap();
    assert!(dark && size > 29., "{size}");
}

#[gpui_kit::test]
fn a_choice_is_there_at_the_next_start(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "# mine\n[interface]\nlater = 1\n");
    start_app(around.path(), cx);
    cx.update(|cx| {
        cx.dispatch_action(&Dark);
        cx.dispatch_action(&StrongContrast);
        // Quick steps, of which the last one counts.
        cx.dispatch_action(&Larger);
        cx.dispatch_action(&Larger);
    });
    cx.run_until_parked();
    let text = read(around.path());
    for part in [
        "# mine",
        "later = 1",
        "theme = \"dark\"",
        "contrast = \"strong\"",
        "text_size = 125",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let chosen = look_now(cx);
    cx.quit();
    let mut next = cx.new_app();
    start_app(around.path(), &mut next);
    assert_eq!(look_now(&mut next), chosen);
    assert_eq!(open_topics(&mut next), []);
}

/// On macOS the process is gone right after this moment.
#[gpui_kit::test]
fn a_choice_just_before_the_end_is_saved(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    cx.update(|cx| cx.dispatch_action(&Dark));
    cx.quit();
    assert!(read(around.path()).contains("theme = \"dark\""));
}

#[gpui_kit::test]
fn a_change_by_another_program_shows(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    write(around.path(), "interface.theme = \"light\"\n");
    read_again(cx);
    assert_eq!(look_now(cx).brightness, Brightness::Light);
    fs::remove_file(file(around.path())).unwrap();
    read_again(cx);
    assert_eq!(look_now(cx), Look::default());
}

/// Q-10: a window is only drawn when something in it changed.
#[gpui_kit::test]
fn nothing_is_drawn_when_nothing_changed(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.theme = \"dark\"\n");
    start_app(around.path(), cx);
    let (draws, _) = open_probe(cx);
    let before = draws.get();
    for text in [
        "interface.theme = \"dark\"\n",
        "# a comment\ninterface.theme = \"dark\"\nother.name = 1\n",
    ] {
        write(around.path(), text);
        read_again(cx);
    }
    assert_eq!(draws.get(), before);
    write(around.path(), "interface.theme = \"light\"\n");
    read_again(cx);
    assert!(draws.get() > before, "the probe sees every drawing");
    // Choosing draws at once, and saving the choice does not draw again.
    let before = draws.get();
    cx.update(|cx| cx.dispatch_action(&Dark));
    let chosen = draws.get();
    cx.run_until_parked();
    assert!(read(around.path()).contains("dark"));
    assert!(chosen > before);
    assert_eq!(draws.get(), chosen);
}

#[gpui_kit::test]
fn a_choice_that_cannot_be_saved_stays_and_is_told(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.theme = \"light\"\n");
    let window = start_app(around.path(), cx);
    set_read_only(&file(around.path()), true);
    cx.update(|cx| cx.dispatch_action(&Dark));
    cx.run_until_parked();
    assert_eq!(look_now(cx).brightness, Brightness::Dark);
    assert_eq!(
        words_of(window, cx),
        [
            "Your choice was not saved",
            "settings.toml is read-only. Allow changes to it, and try again.",
            "It counts until you quit Wrensmith."
        ]
    );
    // Reading the file again does not take the choice away.
    read_again(cx);
    assert_eq!(look_now(cx).brightness, Brightness::Dark);

    set_read_only(&file(around.path()), false);
    click("try-again", window, cx);
    assert!(read(around.path()).contains("dark"));
    assert_eq!(open_topics(cx), []);
}

#[gpui_kit::test]
fn a_newer_value_in_the_file_wins_over_a_choice_that_failed(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.text_size = 100\n");
    start_app(around.path(), cx);
    set_read_only(&file(around.path()), true);
    cx.update(|cx| {
        cx.dispatch_action(&Light);
        cx.dispatch_action(&Larger);
    });
    cx.run_until_parked();
    assert_eq!(open_topics(cx), [Topic::NotSaved]);
    set_read_only(&file(around.path()), false);
    write(around.path(), "interface.text_size = 150\n");
    read_again(cx);
    let look = look_now(cx);
    assert_eq!(look.size.percent(), 150);
    assert_eq!(
        look.brightness,
        Brightness::Light,
        "nobody changed this one"
    );
    assert_eq!(open_topics(cx), [Topic::NotSaved]);
}

#[gpui_kit::test]
fn a_wrong_value_is_told_once_and_the_others_count(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let wrong = "[interface]\ntheme = \"hunter2\"\ncontrast = 1\ntext_size = 150\nlanguage = \"xx\"\n[updates]\ncheck = 5\n";
    write(around.path(), wrong);
    let window = start_app(around.path(), cx);
    assert_eq!(look_now(cx).size.percent(), 150);
    let told = words_of(window, cx);
    assert_eq!(told[0], "Some settings in settings.toml do not count");
    assert_eq!(
        told[1],
        "interface.theme needs one of these: system, light, dark."
    );
    assert_eq!(told[4], "1 more problem is in the file.");
    assert!(!told.concat().contains("hunter"));
    click("close-message", window, cx);
    read_again(cx);
    assert_eq!(open_topics(cx), []);
    // Another problem is new, and a repair needs no message.
    write(around.path(), "interface.theme = 5\n");
    read_again(cx);
    assert_eq!(open_topics(cx), [Topic::Settings]);
    write(around.path(), "interface.theme = \"dark\"\n");
    read_again(cx);
    assert_eq!(open_topics(cx), []);
    assert_eq!(look_now(cx).brightness, Brightness::Dark);
}

#[gpui_kit::test]
fn a_broken_file_is_kept_when_a_choice_makes_a_new_one(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "[interface]\ntheme = \"dark\n");
    let window = start_app(around.path(), cx);
    assert_eq!(
        words_of(window, cx),
        [
            "settings.toml cannot be used",
            "Line 2 has a mistake. No setting in it counts until you repair it."
        ]
    );
    cx.update(|cx| cx.dispatch_action(&Light));
    cx.run_until_parked();
    assert_eq!(
        words_of(window, cx),
        [
            "settings.toml is new",
            "The old one had a mistake. It is kept as settings.broken-1.toml in the same folder."
        ]
    );
    assert!(read(around.path()).contains("light"));
    let kept = fs::read_to_string(around.path().join("settings/settings.broken-1.toml"));
    assert_eq!(kept.unwrap(), "[interface]\ntheme = \"dark\n");
}

#[gpui_kit::test]
fn a_file_of_a_newer_app_is_told_and_never_written(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "version = 99\n");
    let window = start_app(around.path(), cx);
    assert_eq!(open_topics(cx), [Topic::Settings]);
    cx.update(|cx| {
        cx.dispatch_action(&Dark);
        cx.dispatch_action(&NormalSize);
    });
    cx.run_until_parked();
    assert_eq!(open_topics(cx), [Topic::NotSaved, Topic::Settings]);
    assert!(!crate::messages::tests::has("try-again", window, cx));
    assert_eq!(read(around.path()), "version = 99\n");
}

/// Puts a folder in the place of the file, which no system can read as a file.
fn hide(around: &Path) {
    fs::rename(file(around), around.join("hidden.toml")).unwrap();
    fs::create_dir_all(file(around)).unwrap();
}

fn show_again(around: &Path) {
    fs::remove_dir(file(around)).unwrap();
    fs::rename(around.join("hidden.toml"), file(around)).unwrap();
}

#[gpui_kit::test]
fn a_choice_made_while_the_file_was_unreadable_stays_when_it_is_back(cx: &mut TestAppContext) {
    for unreadable_from_the_start in [false, true] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let around = tempfile::tempdir().unwrap();
        write(around.path(), "interface.theme = \"light\"\n");
        if unreadable_from_the_start {
            hide(around.path());
        }
        let window = start_app(around.path(), cx);
        if !unreadable_from_the_start {
            hide(around.path());
        }
        cx.update(|cx| cx.dispatch_action(&Dark));
        cx.run_until_parked();
        assert_eq!(open_topics(cx), [Topic::NotSaved, Topic::Settings]);
        show_again(around.path());
        read_again(cx);
        assert_eq!(look_now(cx).brightness, Brightness::Dark);
        // The person can still save it.
        assert_eq!(open_topics(cx), [Topic::NotSaved]);
        click("try-again", window, cx);
        assert!(read(around.path()).contains("dark"));
        assert_eq!(open_topics(cx), []);
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_choice_that_failed_survives_a_file_that_cannot_be_read(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[interface]\ntheme = \"light\"\ntext_size = 150\n",
    );
    start_app(around.path(), cx);
    set_read_only(&file(around.path()), true);
    cx.update(|cx| cx.dispatch_action(&Dark));
    cx.run_until_parked();
    set_read_only(&file(around.path()), false);
    let chosen = look_now(cx);
    assert_eq!(chosen.brightness, Brightness::Dark);
    hide(around.path());
    read_again(cx);
    // The size does not jump to the usual one either.
    assert_eq!(look_now(cx), chosen);
    write_broken_and_repair(around.path(), cx);
    assert_eq!(look_now(cx), chosen);
    assert_eq!(open_topics(cx), [Topic::NotSaved]);
}

/// Lets the app see the file while a program has written only half of it.
fn write_broken_and_repair(around: &Path, cx: &mut TestAppContext) {
    show_again(around);
    let whole = read(around);
    write(around, "[interface");
    read_again(cx);
    write(around, &whole);
    read_again(cx);
}

#[gpui_kit::test]
fn a_closed_message_stays_away_while_one_of_its_problems_is_left(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "[interface]\ntheme = 1\ncontrast = 1\n");
    let window = start_app(around.path(), cx);
    click("close-message", window, cx);
    write(
        around.path(),
        "[interface]\ntheme = \"dark\"\ncontrast = 1\n",
    );
    read_again(cx);
    assert_eq!(open_topics(cx), []);
    // A new problem comes alone, and one that was repaired is new when it is back.
    write(around.path(), "[interface]\ntheme = 1\ncontrast = 1\n");
    read_again(cx);
    let told = words_of(window, cx);
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[1].starts_with("interface.theme"), "{told:?}");
    // The same mistake with another value is new too.
    click("close-message", window, cx);
    write(around.path(), "[interface]\ntheme = 2\ncontrast = 1\n");
    read_again(cx);
    let told = words_of(window, cx);
    assert_eq!(told.len(), 2, "{told:?}");
}

#[gpui_kit::test]
fn a_file_that_cannot_be_read_says_what_is_wrong(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "");
    let window = start_app(around.path(), cx);
    write(around.path(), &"#".repeat(5 * 1024 * 1024));
    read_again(cx);
    let told = words_of(window, cx);
    assert!(told[1].contains("4 MB"), "{told:?}");
    write(around.path(), "");
    hide(around.path());
    read_again(cx);
    let told = words_of(window, cx);
    assert!(told[1].contains("folder"), "{told:?}");
    cx.update(|cx| cx.dispatch_action(&Dark));
    cx.run_until_parked();
    let told = words_of(window, cx);
    assert!(told[1].contains("folder has the name"), "{told:?}");
    show_again(around.path());
    write(around.path(), &"#".repeat(5 * 1024 * 1024));
    click("try-again", window, cx);
    let told = words_of(window, cx);
    assert!(told[1].contains("4 MB"), "{told:?}");
}

/// Lets the clock of the app run until this is so, which the thread that looks needs time for.
fn wait_while_time_goes(cx: &mut TestAppContext, wanted: Brightness) -> bool {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        cx.executor().advance_clock(crate::tasks::EVERY);
        cx.run_until_parked();
        if look_now(cx).brightness == wanted {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Lets the clock of the app run, and gives its threads time.
fn time_goes(cx: &mut TestAppContext) {
    for _ in 0..50 {
        cx.executor().advance_clock(crate::tasks::EVERY);
        cx.run_until_parked();
        thread::sleep(Duration::from_millis(5));
    }
}

/// Nobody touches the app, and the file changes once each time.
#[gpui_kit::test]
fn every_change_of_the_file_shows_while_the_window_is_in_front(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "");
    let window = start_app(around.path(), cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    for _ in 0..5 {
        write(around.path(), "interface.theme = \"dark\"\n");
        assert!(wait_while_time_goes(cx, Brightness::Dark));
        // A program that saves safely puts a new file in its place.
        let new = around.path().join("new");
        fs::write(&new, "interface.theme = \"light\"\n").unwrap();
        fs::rename(&new, file(around.path())).unwrap();
        assert!(wait_while_time_goes(cx, Brightness::Light));
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn the_file_behind_a_link_is_followed_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "");
    let real = around.path().join("dotfiles.toml");
    fs::rename(file(around.path()), &real).unwrap();
    std::os::unix::fs::symlink(&real, file(around.path())).unwrap();
    let window = start_app(around.path(), cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    // This shows only that a change comes through. `seen` tests that the stamp is of the file itself.
    for (theme, brightness) in [("dark", Brightness::Dark), ("light", Brightness::Light)] {
        fs::write(&real, format!("interface.theme = \"{theme}\"\n")).unwrap();
        assert!(wait_while_time_goes(cx, brightness), "{theme}");
    }
}

/// The end of a lock changes nothing that the system tells about a file. Here a file stands in the
/// place of the folder, which tells nothing at all.
#[cfg(unix)]
#[gpui_kit::test]
fn a_file_that_the_system_refuses_is_read_again_and_again(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.theme = \"light\"\n");
    let window = start_app(around.path(), cx);
    fs::rename(around.path().join("settings"), around.path().join("away")).unwrap();
    fs::write(around.path().join("settings"), "in the way").unwrap();
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    read_again(cx);
    assert_eq!(open_topics(cx), [Topic::Settings]);
    for _ in 0..3 {
        // Each reading puts back what counts.
        let other = Look {
            brightness: Brightness::Dark,
            ..look_now(cx)
        };
        cx.update(|cx| crate::theme::set_look(other, cx));
        assert!(wait_while_time_goes(cx, Brightness::Light));
    }
}

#[gpui_kit::test]
fn no_timer_runs_while_no_window_is_in_front(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "");
    let window = start_app(around.path(), cx);
    let runs = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.read(|cx| cx.global::<Preferences>().repeats.is_some())
    };
    for _ in 0..2 {
        cx.update_window(window, |_, window, _| window.activate_window())
            .unwrap();
        assert!(runs(cx));
        cx.executor().advance_clock(crate::tasks::EVERY);
        assert!(runs(cx));
        VisualTestContext::from_window(window, cx).deactivate_window();
        cx.executor().advance_clock(crate::tasks::EVERY);
        assert!(!runs(cx));
    }
}

#[gpui_kit::test]
fn nothing_looks_at_the_file_while_no_window_is_in_front(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "");
    let window = start_app(around.path(), cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    // The first look of the start is over when this shows.
    write(around.path(), "interface.theme = \"dark\"\n");
    assert!(wait_while_time_goes(cx, Brightness::Dark));
    let mut shown = VisualTestContext::from_window(window, cx);
    shown.deactivate_window();
    // A look that began before still ends.
    time_goes(cx);
    write(around.path(), "interface.theme = \"light\"\n");
    time_goes(cx);
    assert_eq!(look_now(cx).brightness, Brightness::Dark);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert!(wait_while_time_goes(cx, Brightness::Light));
}

/// The app looks every two seconds, and a change of the settings draws their window again.
#[gpui_kit::test]
fn a_look_that_finds_nothing_tells_nobody(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    // There is no file yet, because one that just changed is read again for some seconds.
    let window = start_app(around.path(), cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    time_goes(cx);
    let told = Rc::new(Cell::new(0));
    let count = Rc::clone(&told);
    let _hears =
        cx.update(|cx| cx.observe_global::<Preferences>(move |_| count.set(count.get() + 1)));
    for _ in 0..10 {
        cx.executor().advance_clock(crate::tasks::EVERY);
        cx.run_until_parked();
    }
    assert_eq!(told.get(), 0);
    write(around.path(), "interface.theme = \"light\"\n");
    assert!(wait_while_time_goes(cx, Brightness::Light));
    assert!(told.get() > 0, "it still looks");
}

/// A look can still be on its way when the app ends.
#[gpui_kit::test]
fn nothing_follows_the_file_after_the_app_is_gone(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "");
    let mut first = cx.new_app();
    let window = start_app(around.path(), &mut first);
    first
        .update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    // From here on it is sure that changes are followed.
    write(around.path(), "interface.theme = \"dark\"\n");
    assert!(wait_while_time_goes(&mut first, Brightness::Dark));
    write(around.path(), "interface.theme = \"light\"\n");
    first.executor().advance_clock(crate::tasks::EVERY);
    first.run_until_parked();
    first.quit();
    drop(first);
    // The apps of one test share what runs their tasks, and a task that asks for the app panics.
    for _ in 0..100 {
        cx.executor().advance_clock(crate::tasks::EVERY);
        cx.run_until_parked();
        thread::sleep(Duration::from_millis(5));
    }
}

/// These use the test language, which a release does not have.
#[cfg(debug_assertions)]
#[gpui_kit::test]
fn the_language_comes_from_the_file_and_messages_follow_it(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.language = \"en-XA\"\n");
    let window = start_app(around.path(), cx);
    assert_eq!(crate::language::current(), "en-XA");
    write(
        around.path(),
        "interface.language = \"en-XA\"\ninterface.theme = 1\n",
    );
    read_again(cx);
    assert!(words_of(window, cx)[0].starts_with("[Some settings"));
    write(
        around.path(),
        "interface.language = \"en\"\ninterface.theme = 1\n",
    );
    read_again(cx);
    assert_eq!(crate::language::current(), "en");
    assert!(words_of(window, cx)[0].starts_with("Some settings"));
}
