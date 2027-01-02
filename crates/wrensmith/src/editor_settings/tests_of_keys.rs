// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A person gives commands other keys, and they count everywhere at once.

use std::path::Path;

use gpui_kit::component::input::Copy;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{Action, AnyWindowHandle, Keystroke, TestAppContext, px, size};

use super::tests::{click_name, look_now, open, press, read, says, see, write};
use crate::menus::{Menus, SYSTEM};
use crate::messages::Topic;
use crate::messages::tests::{click, open_topics};
use crate::process::tests::{start_app, start_app_with};
use crate::theme::{Larger, NormalSize, Smaller};

/// Returns what the menu of macOS shows beside the item: it takes the first keys that are bound.
fn in_the_menu(action: &dyn Action, cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| {
        let keys = cx.key_bindings();
        let keys = keys.borrow();
        let first = keys.bindings_for_action(action).next()?;
        let strokes = first.keystrokes().iter();
        let strokes: Vec<_> = strokes
            .map(|stroke| stroke.inner().unparse(SYSTEM))
            .collect();
        Some(strokes.join(" "))
    })
}

fn percent(cx: &mut TestAppContext) -> u16 {
    look_now(cx).size.percent()
}

/// Opens the settings at the shortcuts, and finds the few commands with "er" in their name, such
/// as Larger and Smaller. The window has room for all of them.
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
fn open_page(cx: &mut TestAppContext) -> AnyWindowHandle {
    let settings = open(cx);
    cx.simulate_window_resize(settings, size(px(900.), px(1000.)));
    press(&["e", "r"], settings, cx);
    click_name("Shortcuts", settings, cx);
    settings
}

/// Writes a line as it stands in the answer of [`says`].
fn json(line: &str) -> String {
    line.replace('"', "\\\"")
}

/// Reads the file again, as the app does when a person comes back to it.
fn change_file(around: &Path, text: &str, cx: &mut TestAppContext) {
    write(around, text);
    cx.update(crate::preferences::look_again);
    cx.run_until_parked();
}

/// Presses keys in the question for one command, and answers it.
fn give(name: &str, keys: &str, settings: AnyWindowHandle, cx: &mut TestAppContext) {
    click_name(&format!("Change the shortcut: {name}"), settings, cx);
    press(&[keys, "enter"], settings, cx);
    crate::messages::tests::settle(cx);
}

#[gpui_kit::test]
fn a_new_shortcut_counts_in_every_window_and_in_the_menus(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = start_app(around.path(), cx);
    let settings = open_page(cx);
    assert_eq!(
        in_the_menu(&NormalSize, cx)
            .as_deref()
            .map(|it| it.ends_with("-0")),
        Some(true)
    );
    give("Larger", "ctrl-alt-l", settings, cx);
    assert_eq!(percent(cx), 100, "the press was for the field");
    assert_eq!(in_the_menu(&Larger, cx).as_deref(), Some("ctrl-alt-l"));
    for (window, wanted) in [(main, 110), (settings, 125)] {
        press(&["ctrl-alt-l"], window, cx);
        assert_eq!(percent(cx), wanted);
    }
    // The keys of before do nothing any more, and those of other commands still do.
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    press(
        &[&format!("{modifier}-+"), &format!("{modifier}-=")],
        main,
        cx,
    );
    assert_eq!(percent(cx), 125);
    press(&[&format!("{modifier}-0")], main, cx);
    assert_eq!(percent(cx), 100);
    // Back again, and then the old ones work.
    click_name("Put back: Larger", settings, cx);
    press(&["ctrl-alt-l"], main, cx);
    assert_eq!(percent(cx), 100);
    press(&[&format!("{modifier}-=")], main, cx);
    assert_eq!(percent(cx), 110);
    assert!(!read(around.path()).contains("Larger"));
}

#[gpui_kit::test]
fn taken_keys_leave_the_other_command_without_any(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let start = "[shortcuts]\n\"wrensmith::Larger\" = \"ctrl-alt-l\"\n";
    write(around.path(), start);
    start_app(around.path(), cx);
    let settings = open_page(cx);
    click_name("Change the shortcut: Smaller", settings, cx);
    press(&["ctrl-alt-l"], settings, cx);
    assert!(says("“Larger” then has no shortcut", settings, cx));
    assert!(says("Take the keys", settings, cx));
    // Nothing changes before the answer.
    assert_eq!(read(around.path()), start);
    press(&["enter"], settings, cx);
    crate::messages::tests::settle(cx);
    let text = read(around.path());
    assert!(text.contains("\"wrensmith::Larger\" = []"), "{text}");
    assert!(
        text.contains("\"wrensmith::Smaller\" = \"ctrl-alt-l\""),
        "{text}"
    );
    assert_eq!(in_the_menu(&Larger, cx), None);
    assert_eq!(in_the_menu(&Smaller, cx).as_deref(), Some("ctrl-alt-l"));
}

/// The first command has the keys of the app again, and the second one still has them too.
#[gpui_kit::test]
fn a_command_takes_its_own_keys_back(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let keys = format!("{modifier}-=");
    write(
        around.path(),
        &format!("[shortcuts]\n\"wrensmith::Smaller\" = \"{keys}\"\n"),
    );
    let main = start_app(around.path(), cx);
    let settings = open_page(cx);
    click_name("Change the shortcut: Larger", settings, cx);
    press(&[&keys], settings, cx);
    assert!(says("“Smaller” then has no shortcut", settings, cx));
    press(&["enter"], settings, cx);
    crate::messages::tests::settle(cx);
    let text = read(around.path());
    assert!(text.contains("\"wrensmith::Smaller\" = []"), "{text}");
    assert!(!text.contains("Larger"), "nobody chose anything: {text}");
    press(&[&keys], main, cx);
    assert_eq!(percent(cx), 110);
}

/// The next start of the test above.
#[gpui_kit::test]
fn a_command_without_keys_stays_without_after_a_new_start(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[shortcuts]\n\"wrensmith::Larger\" = []\n\"wrensmith::Smaller\" = \"ctrl-alt-l\"\n",
    );
    let main = start_app(around.path(), cx);
    assert_eq!(in_the_menu(&Larger, cx), None);
    press(&["ctrl-alt-l"], main, cx);
    assert_eq!(percent(cx), 90);
}

/// GPUI Kit has keys of its own for this one, in every field.
#[gpui_kit::test]
fn new_keys_for_copy_count_in_a_field_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let before = in_the_menu(&Copy, cx);
    change_file(
        around.path(),
        "[shortcuts]\n\"input::Copy\" = \"ctrl-alt-c\"\n",
        cx,
    );
    assert_eq!(in_the_menu(&Copy, cx).as_deref(), Some("ctrl-alt-c"));
    let count = cx.update(|cx| {
        let keys = cx.key_bindings();
        let keys = keys.borrow();
        keys.bindings_for_action(&Copy).count()
    });
    assert_eq!(count, 1);
    let settings = open(cx);
    press(&["l", "i", "g"], settings, cx);
    cx.dispatch_action(settings, gpui_kit::component::input::SelectAll);
    press(&["ctrl-alt-c"], settings, cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("lig"));
    change_file(around.path(), "", cx);
    assert_eq!(in_the_menu(&Copy, cx), before);
}

#[gpui_kit::test]
fn keys_that_do_not_work_stand_at_their_command(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let ours = "ctrl-alt-l";
    write(
        around.path(),
        "[shortcuts]\n\"wrensmith::Larger\" = \"banana\"\n\"wrensmith::Smaller\" = 5\n",
    );
    let main = start_app(around.path(), cx);
    let settings = open_page(cx);
    for text in [
        "\"wrensmith::Larger\" = \"banana\"",
        "\"wrensmith::Smaller\" = 5",
    ] {
        assert!(says(&json(text), settings, cx), "{text}");
    }
    // Both have the keys of the app, and these work.
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    press(&[&format!("{modifier}-=")], main, cx);
    assert_eq!(percent(cx), 110);
    press(&[&format!("{modifier}--")], main, cx);
    assert_eq!(percent(cx), 100);
    assert_ne!(in_the_menu(&Larger, cx), None);
    assert_ne!(in_the_menu(&Smaller, cx), None);
    give("Larger", ours, settings, cx);
    assert_eq!(in_the_menu(&Larger, cx).as_deref(), Some(ours));
    assert!(!says("banana", settings, cx));
    assert!(says(&json("\"wrensmith::Smaller\" = 5"), settings, cx));
}

#[gpui_kit::test]
fn a_key_that_types_a_letter_is_refused(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open_page(cx);
    click_name("Change the shortcut: Larger", settings, cx);
    press(&["l"], settings, cx);
    assert!(says("This types something", settings, cx));
    // Without keys there is nothing to use, and Escape leaves.
    press(&["enter", "escape"], settings, cx);
    crate::messages::tests::settle(cx);
    assert_eq!(read(around.path()), "");
    assert!(cx.windows().contains(&settings), "only the question closes");
}

#[gpui_kit::test]
fn a_command_is_found_by_its_keys(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[shortcuts]\n\"wrensmith::Larger\" = \"ctrl-alt-l\"\n",
    );
    start_app(around.path(), cx);
    let settings = open(cx);
    click_name("Shortcuts", settings, cx);
    see(settings, cx, |window, cx| window.click("keys", cx));
    for (keys, wanted) in [("ctrl-alt-l", 1), ("ctrl-alt-shift-f9", 0)] {
        press(&[keys], settings, cx);
        see(settings, cx, |window, _| {
            assert_eq!(window.find_all("change").len(), wanted, "{keys}");
            assert_eq!(window.try_find("nothing").is_some(), wanted == 0);
        });
    }
    press(&["backspace"], settings, cx);
    see(settings, cx, |window, _| {
        assert!(window.find_all("change").len() > 5);
    });
    assert_eq!(percent(cx), 100);
}

/// Everything of the person goes, also what does not count, and only after a question.
#[gpui_kit::test]
fn all_shortcuts_go_back_together(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[shortcuts]\n\"wrensmith::Larger\" = \"ctrl-alt-l\"\n\"wrensmith::Smaller\" = 5\n",
    );
    start_app(around.path(), cx);
    let settings = open(cx);
    click_name("Shortcuts", settings, cx);
    see(settings, cx, |window, cx| window.click("put-all-back", cx));
    crate::messages::tests::settle(cx);
    assert!(read(around.path()).contains("Larger"));
    // The button that changes nothing comes first.
    press(&["tab", "enter"], settings, cx);
    crate::messages::tests::settle(cx);
    let text = read(around.path());
    assert!(
        !text.contains("Larger") && !text.contains("Smaller"),
        "{text}"
    );
}

/// The first keys of a list are those that the menus show.
#[gpui_kit::test]
fn a_command_can_have_several_shortcuts(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[shortcuts]\n\"wrensmith::Larger\" = [\"ctrl-alt-l\", \"ctrl-alt-k ctrl-alt-m\"]\n",
    );
    let main = start_app(around.path(), cx);
    assert_eq!(in_the_menu(&Larger, cx).as_deref(), Some("ctrl-alt-l"));
    press(&["ctrl-alt-l", "ctrl-alt-k", "ctrl-alt-m"], main, cx);
    assert_eq!(percent(cx), 125);
    let stroke = Keystroke::parse_with_os("ctrl-alt-k", SYSTEM).unwrap();
    let others = cx.update(|cx| {
        let menus = cx.global::<crate::menus::Menus>();
        menus.also_run_by("wrensmith::Smaller", &[stroke])
    });
    assert_eq!(others.len(), 1, "a press that begins other keys is taken");
}

/// Two commands of the app can share keys, where one is only for a part of the window. New keys never do.
#[gpui_kit::test]
fn keys_of_a_part_of_the_window_are_told_before_they_are_taken(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    // The panels bring the commands for tabs.
    start_app_with(around.path(), crate::panels::tests::add_all, cx);
    let ids = |id: &str, keys: &str, cx: &mut TestAppContext| -> Vec<&'static str> {
        let keys = keys.replace(
            "mod",
            if cfg!(target_os = "macos") {
                "cmd"
            } else {
                "ctrl"
            },
        );
        let stroke = Keystroke::parse_with_os(&keys, SYSTEM).unwrap();
        cx.update(|cx| {
            let taken = cx.global::<Menus>().taken_from(id, &[stroke]);
            taken.iter().map(|command| command.id).collect()
        })
    };
    let both = ids("wrensmith::Larger", "mod-w", cx);
    assert_eq!(both.len(), 2, "{both:?}");
    let settings = ids("panel::CloseTab", "mod-,", cx);
    assert_eq!(settings, ["wrensmith::EditorSettings"]);
    // Its own keys are its own.
    assert_eq!(ids("panel::CloseTab", "mod-w", cx).len(), 0);
    let window = open(cx);
    press(&["t", "a", "b"], window, cx);
    click_name("Shortcuts", window, cx);
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    click_name("Change the shortcut: Close tab", window, cx);
    press(&[&format!("{modifier}-w"), "enter"], window, cx);
    crate::messages::tests::settle(cx);
    assert_eq!(read(around.path()), "", "nobody chose anything");
    click_name("Change the shortcut: Close tab", window, cx);
    press(&[&format!("{modifier}-,")], window, cx);
    assert!(says("“Settings…” has these keys already", window, cx));
}

/// No message says it any more when the page is open, so the page has to.
#[gpui_kit::test]
fn what_is_wrong_and_belongs_to_no_command_stands_on_the_page(cx: &mut TestAppContext) {
    for (text, shown, repair) in [
        ("shortcuts = 5\n", "shortcuts = 5", "use-usual"),
        (
            "[shortcuts]\n\"wrensmith::Gone\" = 5\n",
            "\"wrensmith::Gone\" = 5",
            "take-out",
        ),
        (
            "[shortcuts]\n\"wrensmith::Gone\" = \"banana\"\n",
            "\"wrensmith::Gone\" = \"banana\"",
            "take-out",
        ),
    ] {
        let mut app = cx.new_app();
        let around = tempfile::tempdir().unwrap();
        write(around.path(), text);
        start_app(around.path(), &mut app);
        assert_eq!(open_topics(&mut app), [Topic::Settings], "{text}");
        let settings = open(&mut app);
        click_name("Shortcuts", settings, &mut app);
        assert_eq!(open_topics(&mut app), [], "{text}");
        assert!(says(&json(shown), settings, &mut app), "{text}");
        assert!(says("Put all back", settings, &mut app), "{text}");
        click(repair, settings, &mut app);
        assert!(!says(&json(shown), settings, &mut app), "{text}");
        assert!(!read(around.path()).contains("shortcuts = 5"));
        assert!(!read(around.path()).contains("Gone"));
        app.quit();
    }
}

/// The keys are right, and a letter is missing in the name.
#[gpui_kit::test]
fn a_name_that_no_command_has_is_told_with_good_keys_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let lines = "[shortcuts]\n\"wrensmith::Large\" = \"ctrl-alt-l\"\n\"wrensmith::Gone\" = []\n";
    write(around.path(), lines);
    start_app(around.path(), cx);
    let settings = open_page(cx);
    for line in [
        "\"wrensmith::Large\" = \"ctrl-alt-l\"",
        "\"wrensmith::Gone\" = []",
    ] {
        assert!(says(&json(line), settings, cx), "{line}");
    }
    click_name("Take it out of the file: wrensmith::Large", settings, cx);
    crate::messages::tests::settle(cx);
    assert!(!says("wrensmith::Large ", settings, cx));
    let text = read(around.path());
    assert!(!text.contains("wrensmith::Large\""), "{text}");
    assert!(text.contains("Gone"), "{text}");
}

/// One settings file can be in use on a Mac and on another computer.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn a_command_of_macos_is_told_and_its_line_stays(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(
        around.path(),
        "[shortcuts]\n\"wrensmith::HideOthers\" = \"cmd-f5\"\n",
    );
    start_app(around.path(), cx);
    let settings = open_page(cx);
    assert!(says("exists only on macOS", settings, cx));
    assert!(!says("No command in this list", settings, cx));
    see(settings, cx, |window, _| {
        assert!(window.find_all("take-out").is_empty());
    });
}

#[expect(clippy::disallowed_methods, reason = "a window has its size in pixels")]
#[gpui_kit::test]
fn a_command_of_an_open_file_says_where_its_keys_count(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app_with(around.path(), crate::scenes::add_panels, cx);
    let settings = open(cx);
    click_name("Shortcuts", settings, cx);
    // Only a wide window has this column.
    let wide = gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(4000.));
    cx.simulate_window_resize(settings, wide);
    crate::messages::tests::click("find-name", settings, cx);
    press(
        &["c", "l", "o", "s", "e", "space", "t", "a", "b"],
        settings,
        cx,
    );
    assert!(says("An open file", settings, cx));
}

#[gpui_kit::test]
fn two_commands_with_the_same_keys_name_each_other_in_their_row(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let lines = "[shortcuts]\n\"wrensmith::Larger\" = \"f5\"\n\"wrensmith::Smaller\" = \"f5\"\n";
    write(around.path(), lines);
    start_app(around.path(), cx);
    let settings = open_page(cx);
    see(settings, cx, |window, _| {
        assert_eq!(window.find_all("also").len(), 2);
    });
    assert!(says("“Smaller” has these keys too", settings, cx));
    assert!(says("“Larger” has these keys too", settings, cx));
    // The same button solves it, and has another name there.
    give("Larger", "f6", settings, cx);
    see(settings, cx, |window, _| {
        assert_eq!(window.find_all("also").len(), 0);
    });
}

#[gpui_kit::test]
fn the_page_finds_a_command_by_its_name(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open_page(cx);
    let has = |id: &'static str, cx: &mut TestAppContext| {
        see(settings, cx, |window, _| window.try_find(id).is_some())
    };
    assert!(has("wrensmith::Larger", cx) && has("wrensmith::Smaller", cx));
    crate::messages::tests::click("find-name", settings, cx);
    press(&["l", "a", "r", "g"], settings, cx);
    assert!(has("wrensmith::Larger", cx) && !has("wrensmith::Smaller", cx));
    press(&["x"], settings, cx);
    assert!(says("No command fits.", settings, cx));
}

/// Only what stands in the list has keys that a person can change.
#[gpui_kit::test]
fn the_keys_of_a_text_field_stay_whatever_the_file_says(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "[shortcuts]\n\"input::Backspace\" = []\n");
    start_app(around.path(), cx);
    let settings = open(cx);
    press(&["l", "i", "g", "backspace"], settings, cx);
    cx.dispatch_action(settings, gpui_kit::component::input::SelectAll);
    cx.dispatch_action(settings, Copy);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("li"));
}

#[gpui_kit::test]
fn keys_that_a_text_field_uses_itself_are_told(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open_page(cx);
    click_name("Change the shortcut: Larger", settings, cx);
    press(&["alt-shift-left"], settings, cx);
    assert!(says("A text field uses these keys itself", settings, cx));
    // A key that types takes the earlier press away, and there is nothing to use.
    press(&["l"], settings, cx);
    assert!(says("This types something", settings, cx));
    press(&["enter", "escape"], settings, cx);
    crate::messages::tests::settle(cx);
    assert_eq!(read(around.path()), "");
}

/// Enter and Space press no button of a new question, and with another key they can still be the new shortcut.
#[gpui_kit::test]
fn a_shortcut_with_space_counts_at_once(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let settings = open_page(cx);
    click_name("Change the shortcut: Larger", settings, cx);
    see(settings, cx, |window, cx| {
        window.press("ctrl-alt-space", cx);
    });
    press(&["enter"], settings, cx);
    crate::messages::tests::settle(cx);
    let saved = read(around.path());
    assert!(saved.contains("ctrl-alt-space"), "{saved}");
}
