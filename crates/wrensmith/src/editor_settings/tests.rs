// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A person opens the settings, finds one, changes it, and puts it back.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::fs;
use std::path::Path;

use gpui_kit::component::{ActiveTheme, Theme};
use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, MouseButton, Pixels, Point, Role, TestAppContext,
    VisualTestContext, Window, px,
};
use wrensmith_desktop::look::{ChosenColours, Contrast as SystemContrast, SystemLook};

use super::{EditorSettings, KeyboardShortcuts};
use crate::about::About;
use crate::language::Text;
use crate::messages::Topic;
use crate::messages::tests::{click, file_shown, has, nodes, open_topics, watch_file_manager};
use crate::preferences::{self, Edit, Name};
use crate::process::tests::start_app;
use crate::theme::{self, Brightness, Contrast, Look, look};
use crate::window::{CloseWindow, questions};

pub(super) fn write(around: &Path, text: &str) {
    fs::create_dir_all(around.join("settings")).unwrap();
    fs::write(around.join("settings/settings.toml"), text).unwrap();
}

pub(super) fn read(around: &Path) -> String {
    fs::read_to_string(around.join("settings/settings.toml")).unwrap_or_default()
}

pub(super) fn look_now(cx: &mut TestAppContext) -> Look {
    cx.update(|cx| look(cx))
}

/// Chooses the item of the menu, and returns the window that is new.
pub(super) fn open(cx: &mut TestAppContext) -> AnyWindowHandle {
    let before = cx.windows();
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    cx.run_until_parked();
    let mut windows = cx.windows().into_iter();
    windows.find(|window| !before.contains(window)).unwrap()
}

pub(super) fn see<R>(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
    look: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    cx.run_until_parked();
    let seen = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        look(window, cx)
    });
    cx.run_until_parked();
    seen.unwrap()
}

pub(super) fn press(keys: &[&str], window: AnyWindowHandle, cx: &mut TestAppContext) {
    for key in keys {
        questions::tests::read(window, cx);
        see(window, cx, |window, cx| window.press(key, cx));
    }
}

/// Returns whether a screen reader finds these words, or words around them.
pub(super) fn says(words: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    let tree = see(window, cx, |window, _| window.debug_a11y_tree_json());
    tree.unwrap().contains(words)
}

fn click_at(place: Point<Pixels>, window: &mut Window, cx: &mut App) {
    window.pointer_down(place, MouseButton::Left, cx);
    window.pointer_up(place, MouseButton::Left, cx);
}

pub(super) fn click_name(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    questions::tests::read(window, cx);
    see(window, cx, |window, cx| {
        let place = window.find_by_label(name).bounds().center();
        click_at(place, window, cx);
    });
}

/// The cog and the Help menu go to the shortcuts, also when the window is open on another page.
#[gpui_kit::test]
fn the_shortcuts_open_at_their_page(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let page = gpui_kit::SharedString::from(Text::new("editor_settings.find_by_keys"));
    cx.update(|cx| cx.dispatch_action(&KeyboardShortcuts));
    cx.run_until_parked();
    let window = cx.windows()[1];
    assert!(says(&page, window, cx), "it opens there");
    // A search that leaves the page out goes too.
    for search in ["", "contrast"] {
        click_name("General", window, cx);
        if !search.is_empty() {
            see(window, cx, |window, cx| {
                let fields = window.find_all_by_role(Role::TextInput);
                // The search stands over the list of pages.
                click_at(fields[0].bounds().center(), window, cx);
                window.input(search, cx);
            });
        }
        assert!(!says(&page, window, cx));
        cx.update(|cx| cx.dispatch_action(&KeyboardShortcuts));
        cx.run_until_parked();
        assert!(says(&page, window, cx), "it goes there from \"{search}\"");
    }
    assert_eq!(cx.windows().len(), 2);
}

#[gpui_kit::test]
fn there_is_one_window_however_often_a_person_asks(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = start_app(around.path(), cx);
    cx.update(|cx| {
        cx.dispatch_action(&EditorSettings);
        cx.dispatch_action(&EditorSettings);
    });
    cx.run_until_parked();
    let windows = cx.windows();
    assert_eq!(windows.len(), 2);
    let settings = windows[1];
    cx.update_window(main, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    cx.run_until_parked();
    assert_eq!(cx.windows(), windows);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(settings));
}

#[gpui_kit::test]
fn closing_it_leaves_the_editor_open_and_it_opens_again(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = start_app(around.path(), cx);
    let settings = open(cx);
    press(&["escape"], settings, cx);
    assert_eq!(cx.windows(), [main]);
    assert_ne!(open(cx), settings);
}

#[gpui_kit::test]
fn the_app_does_not_stay_for_the_settings_alone(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = start_app(around.path(), cx);
    let settings = open(cx);
    cx.update_window(settings, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert!(
        !cx.update(|cx| crate::process::is_quitting(cx)),
        "the editor is open"
    );
    open(cx);
    cx.update_window(main, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert!(cx.update(|cx| crate::process::is_quitting(cx)));
}

/// Neither About nor the settings are the editor.
#[gpui_kit::test]
fn the_app_ends_with_its_last_window_of_the_editor(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = start_app(around.path(), cx);
    let settings = open(cx);
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
    let about = cx.windows()[2];
    let is_one = |window: AnyWindowHandle, cx: &mut TestAppContext| {
        cx.update(|cx| crate::window::single::is_one(window.window_id(), cx))
    };
    assert!(!is_one(main, cx));
    assert!(is_one(settings, cx) && is_one(about, cx));
    cx.dispatch_action(settings, CloseWindow);
    cx.run_until_parked();
    assert_eq!(cx.windows(), [main, about]);
}

#[gpui_kit::test]
fn a_theme_counts_at_once_says_who_chose_it_and_goes_back(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    assert!(!has("put-back", settings, cx));
    for (id, brightness, in_file) in [
        ("theme-light", Brightness::Light, "theme = \"light\""),
        ("theme-dark", Brightness::Dark, "theme = \"dark\""),
        ("theme-system", Brightness::System, "theme = \"system\""),
    ] {
        click(id, settings, cx);
        assert_eq!(look_now(cx).brightness, brightness);
        assert!(read(around.path()).contains(in_file), "{id}");
        // It says so also when the choice is what the app has by itself.
        assert!(has("source", settings, cx), "{id}");
    }
    click_name("Put back: Theme", settings, cx);
    assert!(!read(around.path()).contains("theme"));
    assert!(!has("source", settings, cx));
}

#[gpui_kit::test]
fn a_switch_turns_up_and_down_around(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    click("turns-around", settings, cx);
    assert!(read(around.path()).contains("up_is_down = true"));
    let name = "Put back: Invert up and down in the 3D view";
    click_name(name, settings, cx);
    assert!(!read(around.path()).contains("up_is_down"));
}

/// The contrast leaves light and dark as they are.
#[gpui_kit::test]
fn strong_contrast_goes_with_the_theme(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.theme = \"dark\"\n");
    start_app(around.path(), cx);
    let settings = open(cx);
    // The list begins at what counts now, and that is the system at first.
    for (keys, contrast) in [
        (&["down", "down", "enter"][..], Contrast::Strong),
        (&["up", "enter"], Contrast::Normal),
        (&["up", "enter"], Contrast::System),
    ] {
        see(settings, cx, |window, cx| window.click("contrasts", cx));
        press(keys, settings, cx);
        let look = look_now(cx);
        assert_eq!(
            (look.brightness, look.contrast),
            (Brightness::Dark, contrast)
        );
    }
}

#[gpui_kit::test]
fn a_size_from_the_list_shows_in_every_window(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = start_app(around.path(), cx);
    let settings = open(cx);
    let size = |window, cx: &mut TestAppContext| {
        see(window, cx, |window, cx| {
            assert_eq!(window.rem_size(), Theme::global(cx).font_size);
            cx.theme().font_size
        })
    };
    let before = size(main, cx);
    see(settings, cx, |window, cx| window.click("sizes", cx));
    // The list begins at the size that counts now, which is the third.
    press(&["down", "enter"], settings, cx);
    let percent = look_now(cx).size.percent();
    assert_ne!(percent, 100);
    assert!(read(around.path()).contains(&format!("text_size = {percent}")));
    for window in [main, settings] {
        assert_ne!(size(window, cx), before);
    }
}

#[gpui_kit::test]
fn a_change_somewhere_else_shows_in_the_open_window(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    cx.update(|cx| cx.dispatch_action(&crate::theme::Larger));
    cx.run_until_parked();
    let name = see(settings, cx, |window, _| {
        window.find("sizes").label().map(ToString::to_string)
    });
    assert_eq!(name.as_deref(), Some("Text size: 110%"));
}

#[gpui_kit::test]
fn a_wrong_value_stands_at_its_setting_with_two_ways_out(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.text_size = 900\n");
    let shown = watch_file_manager(cx);
    cx.executor().allow_parking();
    start_app(around.path(), cx);
    let settings = open(cx);
    see(settings, cx, |window, _| {
        assert_eq!(window.find_all("problem").len(), 1);
        assert_eq!(window.find_all("put-back").len(), 0, "nobody chose a value");
    });
    see(settings, cx, |window, cx| {
        // The message about the file has the same button, after this one.
        let place = window.find_all("show-file")[0].bounds().center();
        click_at(place, window, cx);
    });
    let file = file_shown(&shown, cx);
    assert!(
        file.ends_with("settings/settings.toml"),
        "{}",
        file.display()
    );
    click("use-usual", settings, cx);
    assert!(!has("problem", settings, cx));
    assert!(!read(around.path()).contains("text_size"));
}

/// The message is there for a person who does not see the setting.
#[gpui_kit::test]
fn a_problem_that_stands_at_its_setting_needs_no_message(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.text_size = 900\n");
    start_app(around.path(), cx);
    assert_eq!(open_topics(cx), [Topic::Settings]);
    let settings = open(cx);
    assert_eq!(open_topics(cx), []);
    // One that comes while the window is open is there too, and a whole file is no setting.
    for (text, problems, topics) in [
        (
            "interface.text_size = 900\ninterface.theme = 1\n",
            2,
            vec![],
        ),
        ("[interface\n", 0, vec![Topic::Settings]),
    ] {
        write(around.path(), text);
        cx.update(crate::preferences::look_again);
        see(settings, cx, |window, _| {
            assert_eq!(window.find_all("problem").len(), problems, "{text}");
        });
        assert_eq!(open_topics(cx), topics, "{text}");
    }
}

#[gpui_kit::test]
fn a_language_without_texts_shows_its_line_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.language = \"xx\"\n");
    start_app(around.path(), cx);
    let settings = open(cx);
    assert!(says("There are no texts in the language xx", settings, cx));
    assert!(says("language = \\\"xx\\\"", settings, cx));
}

/// It is about another page, and stands below this one.
#[gpui_kit::test]
fn a_message_covers_no_button_that_repairs_something(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "programs.git = \"git\"\ninterface.text_size = 900\ninterface.language = \"xx\"\n",
    );
    start_app(around.path(), cx);
    let settings = open(cx);
    assert_eq!(open_topics(cx), [Topic::Settings]);
    for (width, height, text) in [(960., 680., 100), (640., 440., 100), (640., 440., 200)] {
        let look = Look {
            size: crate::theme::InterfaceSize::new(text),
            ..Look::default()
        };
        cx.update(|cx| crate::theme::set_look(look, cx));
        cx.simulate_window_resize(settings, gpui_kit::size(px(width), px(height)));
        cx.run_until_parked();
        see(settings, cx, |window, _| {
            let [message] = window.find_all("message").try_into().ok().unwrap();
            let pages = window.find("settings").bounds();
            let message = message.bounds();
            let at = format!("{width} by {height}, text at {text}%");
            assert!(
                pages.bottom() <= message.top(),
                "{at}: {pages:?} {message:?}"
            );
            assert!(message.bottom() <= px(height), "{at}: {message:?}");
            assert!(pages.size.height > px(height * 0.3), "{at}: {pages:?}");
        });
    }
    // With the focus in it, Escape closes the message and not the window.
    click("close-message", settings, cx);
    assert_eq!(open_topics(cx), []);
    assert!(!has("message", settings, cx));
    assert_eq!(cx.windows().len(), 2);
}

#[gpui_kit::test]
fn the_search_finds_a_setting_by_its_name(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    // The search has the focus from the start.
    press(&["l", "a", "n", "g"], settings, cx);
    see(settings, cx, |window, _| {
        assert!(window.try_find("language").is_some());
        assert!(window.try_find("theme").is_none());
    });
    // The first Escape empties the search, and the second one closes the window.
    press(&["escape"], settings, cx);
    see(settings, cx, |window, _| {
        assert!(window.try_find("theme").is_some());
    });
    press(&["escape"], settings, cx);
    assert!(!cx.windows().contains(&settings));
}

/// Nobody needs a mouse, and the focus stays in the window when a button goes away.
#[gpui_kit::test]
fn everything_works_with_the_keyboard(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "interface.contrast = \"strong\"\n");
    start_app(around.path(), cx);
    let settings = open(cx);
    let mut reached = Vec::new();
    let ids = [
        "theme-system",
        "put-back",
        "contrasts",
        "sizes",
        "languages",
    ];
    for _ in 0..12 {
        press(&["tab"], settings, cx);
        let now = see(settings, cx, |window, _| {
            let mut ids = ids.into_iter();
            ids.find(|id| {
                window
                    .try_find(*id)
                    .is_some_and(|it| it.focused() == Some(true))
            })
        });
        reached.extend(now.filter(|now| !reached.contains(now)));
        if now == Some("languages") {
            break;
        }
    }
    assert_eq!(reached, ids);
    press(&["shift-tab", "shift-tab", "shift-tab"], settings, cx);
    press(&["enter"], settings, cx);
    assert_eq!(look_now(cx).contrast, Contrast::System);
    press(&["escape"], settings, cx);
    assert!(
        !cx.windows().contains(&settings),
        "the window lost the keys"
    );
}

/// The language of the tests, which a release does not have, puts signs around each text.
#[cfg(debug_assertions)]
#[gpui_kit::test]
fn another_language_changes_the_window_itself(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    write(around.path(), "interface.language = \"en-XA\"\n");
    cx.update(crate::preferences::look_again);
    cx.run_until_parked();
    see(settings, cx, |window, _| {
        let name = window.find("languages").label().unwrap().to_string();
        assert!(name.starts_with('['), "{name}");
    });
}

/// Windows decides about light and dark then, and a desktop that tells nothing needs the person.
#[gpui_kit::test]
fn the_page_says_who_decides_about_the_contrast(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    let colours = ChosenColours {
        background: [32, 32, 32],
        text: [255, 255, 255],
        link: [117, 233, 252],
        disabled: [166, 166, 166],
        selection: [142, 227, 240],
        selected_text: [38, 59, 80],
        button: [32, 32, 32],
        button_text: [255, 255, 255],
    };
    for (contrast, words, themes_are_off) in [
        (
            SystemContrast::Normal,
            "Goes with light and with dark",
            false,
        ),
        (
            SystemContrast::Chosen(colours),
            "Windows has a contrast theme on, and the app uses its colours.",
            true,
        ),
        (
            SystemContrast::Unknown,
            "This desktop does not tell apps which contrast you chose. You can choose Strong here.",
            false,
        ),
    ] {
        let look = SystemLook {
            contrast,
            ..SystemLook::default()
        };
        cx.update(|cx| theme::told(look, cx));
        cx.run_until_parked();
        let seen = format!("{:?}", nodes(settings, cx));
        assert!(seen.contains(words), "{seen}");
        let is_off =
            seen.contains("These do nothing now, because Windows has a contrast theme on.");
        assert_eq!(is_off, themes_are_off);
        // A click on another theme does nothing then.
        click("theme-dark", settings, cx);
        let is_dark = look_now(cx).brightness == Brightness::Dark;
        assert_eq!(is_dark, !themes_are_off);
        cx.update(|cx| preferences::change(Edit::PutBack(Name::Theme), cx));
        cx.run_until_parked();
    }
}
