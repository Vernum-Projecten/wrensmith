// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One message at a time, for the mouse, the keyboard and a screen reader.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use async_channel::Receiver;
#[cfg(target_os = "macos")]
use gpui_kit::OperatingSystem;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, VisualTestContext, px, size};

use super::{Board, FileManager, Message, Offer, Topic, card_in, show, withdraw, words};
use crate::MainWindow;
use crate::language::Text;
use crate::layouts::ask_to_delete;
use crate::menus::Menus;
use crate::theme::{InterfaceSize, Look, look, set_look};
use crate::window::questions::READABLE;
use crate::window::questions::tests::activate;

/// Returns what the messages are about that nobody closed yet, the shown one first.
pub(crate) fn open_topics(cx: &mut TestAppContext) -> Vec<Topic> {
    cx.update(|cx| cx.default_global::<Board>().open.keys().copied().collect())
}

/// Returns what a screen reader says by itself, in the order of the window.
///
/// The tree does not show which node is live. Only a `LiveRegion` gives its words as the name
/// and as the value, so that is how this knows one.
pub(crate) fn words_of(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    settle(cx);
    let nodes = nodes(window, cx);
    let alert = nodes.values().find(|node| node["aria"]["role"] == "Alert");
    let Some(children) = alert.and_then(|alert| alert["children"].as_array()) else {
        return Vec::new();
    };
    let children = children.iter().map(|id| &nodes[id.as_str().unwrap()]);
    children.filter_map(live).collect()
}

/// Returns everything in a window that a screen reader says by itself.
pub(crate) fn live_words(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    nodes(window, cx).values().filter_map(live).collect()
}

fn live(node: &serde_json::Value) -> Option<String> {
    let aria = &node["aria"];
    let is_live = aria["role"] == "Status" && aria["label"] == aria["value"];
    is_live.then(|| aria["label"].as_str().unwrap_or_default().to_owned())
}

pub(crate) fn nodes(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> serde_json::Map<String, serde_json::Value> {
    let mut visual = VisualTestContext::from_window(window, cx);
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    let tree = visual.update(|window, cx| {
        window.render_frame(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    tree["nodes"].as_object().unwrap().clone()
}

/// Lets a message finish coming or going.
pub(crate) fn settle(cx: &mut TestAppContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
    }
    cx.run_until_parked();
}

/// Clicks a button of the message.
pub(crate) fn click(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    activate(window, cx);
    settle(cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    settle(cx);
}

pub(crate) fn has(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    settle(cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
    .unwrap()
}

/// Takes the place of the file manager, and returns what it is asked to show. The app looks for
/// the file on a thread of its own, so a test waits for that.
pub(crate) fn watch_file_manager(cx: &mut TestAppContext) -> Receiver<PathBuf> {
    let (asks, asked) = async_channel::unbounded();
    cx.set_global(FileManager(Rc::new(move |path: &Path, _: &mut _| {
        asks.try_send(path.to_owned()).unwrap();
    })));
    asked
}

/// Returns the next file that the app asks the file manager to show.
///
/// The app looks for it on another thread and goes on in this one, so waiting has to let it.
pub(crate) fn file_shown(asked: &Receiver<PathBuf>, cx: &mut TestAppContext) -> PathBuf {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        cx.run_until_parked();
        if let Ok(file) = asked.try_recv() {
            return file;
        }
        assert!(Instant::now() < end, "the app showed no file");
        thread::sleep(Duration::from_millis(10));
    }
}

fn open(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    cx.windows()[0]
}

fn message(topic: Topic, title: Text) -> Message {
    Message {
        topic,
        kind: NotificationType::Info,
        title: words(title),
        lines: vec![words(Text::new("stopped.report"))],
        offers: Vec::new(),
        on_close: None,
    }
}

#[gpui_kit::test]
fn the_most_important_message_stands_alone_and_the_next_one_follows(cx: &mut TestAppContext) {
    cx.update(crate::start);
    // They come before there is a window.
    cx.update(|cx| {
        show(message(Topic::Stopped, Text::new("stopped.show_log")), cx);
        show(message(Topic::Start, Text::new("start.trouble.title")), cx);
        show(message(Topic::Settings, Text::new("menu.view.light")), cx);
    });
    let window = {
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        cx.windows()[0]
    };
    for (title, waiting) in [
        ("Light", Some("2 more messages after this one")),
        (
            "Not everything works",
            Some("1 more message after this one"),
        ),
        ("Show the log", None),
    ] {
        let told = words_of(window, cx);
        assert_eq!(told.len(), 2, "{told:?}");
        assert_eq!(told[0], title);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find_all("close-message").len(), 1);
            let shown = window.try_find("waiting");
            assert_eq!(shown.as_ref().and_then(|text| text.value()), waiting);
        })
        .unwrap();
        click("close-message", window, cx);
    }
    assert!(!has("close-message", window, cx));
}

#[gpui_kit::test]
fn a_message_that_is_no_longer_true_goes_without_being_closed(cx: &mut TestAppContext) {
    let window = open(cx);
    let closed = Rc::new(Cell::new(0));
    let mut message = message(Topic::Settings, Text::new("menu.view.light"));
    let count = Rc::clone(&closed);
    message.on_close = Some(Rc::new(move |_| count.set(count.get() + 1)));
    cx.update(|cx| show(message, cx));
    assert!(has("close-message", window, cx));
    cx.update(|cx| withdraw(Topic::Settings, cx));
    assert!(!has("close-message", window, cx));
    assert_eq!(closed.get(), 0);
}

/// Whether the list of GPUI Kit has the focus, which shows nothing.
fn is_around_the_card(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| {
        let card = card_in(window, cx).unwrap();
        let focused = window.focused(cx);
        focused.is_some_and(|focused| focused != card && focused.contains(&card, window))
    })
    .unwrap()
}

#[gpui_kit::test]
fn the_keyboard_reaches_every_button_and_escape_closes(cx: &mut TestAppContext) {
    use_the_message_with_keys(cx);
}

/// The part that had the focus before the message can be gone when it closes, as an item of these menus is.
/// The other systems have this row in the test above.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn escape_closes_it_with_the_row_of_menus_too(cx: &mut TestAppContext) {
    cx.set_global(Menus::new(OperatingSystem::Linux));
    use_the_message_with_keys(cx);
}

fn use_the_message_with_keys(cx: &mut TestAppContext) {
    let window = open(cx);
    activate(window, cx);
    let acted = Rc::new(Cell::new(0));
    let mut message = message(Topic::Settings, Text::new("menu.view.light"));
    let count = Rc::clone(&acted);
    message.offers.push(Offer {
        id: "show-file",
        name: Text::new("message.show_file"),
        act: Rc::new(move |_| count.set(count.get() + 1)),
    });
    cx.update(|cx| show(message, cx));
    settle(cx);
    let focused = |id: &'static str, cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find(id).focused() == Some(true)
        })
        .unwrap()
    };
    let press = |key: &'static str, cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let is_mac = cx.update(|cx| cx.global::<Menus>().is_mac());
    let keys = if is_mac { "cmd-+" } else { "ctrl-+" };
    let percent = |cx: &mut TestAppContext| cx.update(|cx| look(cx).size.percent());
    press(keys, cx);
    assert_eq!(percent(cx), 110);
    // It does not take the focus from what a person is doing.
    assert!(!focused("show-file", cx) && !focused("close-message", cx));
    let mut steps = 0;
    while !focused("show-file", cx) {
        press("tab", cx);
        steps += 1;
        assert!(steps < 30, "the first button is out of reach");
        assert!(
            !is_around_the_card(window, cx),
            "press {steps} shows no focus"
        );
    }
    cx.executor().advance_clock(READABLE);
    press("enter", cx);
    assert_eq!(acted.get(), 1);
    press("tab", cx);
    assert!(focused("close-message", cx));
    press("tab", cx);
    assert!(
        !is_around_the_card(window, cx),
        "the next one shows no focus"
    );
    press("shift-tab", cx);
    assert!(focused("close-message", cx));
    // They work inside it too.
    press(keys, cx);
    assert_eq!(percent(cx), 125);
    press("escape", cx);
    assert!(!has("close-message", window, cx));
    // The shortcuts of the window still work after the focused button went away.
    press(keys, cx);
    assert_eq!(percent(cx), 150);
}

/// The longest message that there is, in the smallest window with the largest text.
#[gpui_kit::test]
fn every_button_is_there_and_every_word_can_be_read_at_every_size(cx: &mut TestAppContext) {
    let window = open(cx);
    let room = size(px(800.), px(500.));
    cx.simulate_window_resize(window, room);
    let languages: &[&str] = if cfg!(debug_assertions) {
        &["en", "en-XA", "ar-XB"]
    } else {
        &["en"]
    };
    for percent in [75, 100, 200] {
        for language in languages {
            cx.update(|cx| {
                crate::set_language(language, cx).unwrap();
                let size = InterfaceSize::new(percent);
                set_look(
                    Look {
                        size,
                        ..Look::default()
                    },
                    cx,
                );
                let mut message = message(Topic::Start, Text::new("start.trouble.title"));
                message.lines = [
                    Text::new("start.trouble.second_start"),
                    Text::new("start.trouble.not_noticed"),
                    Text::new("start.trouble.places"),
                    Text::new("start.trouble.logs"),
                    Text::new("start.trouble.what_to_do"),
                ]
                .map(words)
                .to_vec();
                show(message, cx);
                show(self::message(Topic::Stopped, Text::new("stopped.log")), cx);
            });
            settle(cx);
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let card = window.find("message").bounds();
                assert!(card.top() >= px(0.) && card.left() >= px(0.), "{card:?}");
                assert!(
                    card.bottom() <= room.height && card.right() <= room.width,
                    "{percent} {language}: {card:?}"
                );
                let button = window.find("close-message").bounds();
                assert!(
                    button.top() >= card.top() && button.bottom() <= card.bottom() + px(1.),
                    "{percent} {language}: {button:?} in {card:?}"
                );
                assert!(button.right() <= card.right() + px(1.), "{button:?}");
                // The keys bring the last words, however much there is to read.
                let read = |window: &gpui_kit::Window| window.find("waiting").visible();
                // The test language makes every text longer.
                if percent == 200 || *language == "en" {
                    assert_eq!(read(window), percent < 200, "{percent} {language}");
                }
                while window.find("close-message").focused() != Some(true) {
                    window.press("tab", cx);
                }
                for _ in 0..12 {
                    window.press("pagedown", cx);
                }
                assert!(read(window), "{percent} {language}");
                window.press("pageup", cx);
                window.press("up", cx);
            })
            .unwrap();
        }
    }
}

/// A message comes by itself, over what a person works on.
#[gpui_kit::test]
fn a_click_for_something_else_presses_no_button_of_a_message(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    let window = {
        cx.update(|cx| MainWindow::open(cx).detach());
        cx.run_until_parked();
        cx.windows()[0]
    };
    activate(window, cx);
    let acted = Rc::new(Cell::new(0));
    let mut message = message(Topic::Settings, Text::new("menu.view.light"));
    let count = Rc::clone(&acted);
    message.offers.push(Offer {
        id: "show-file",
        name: Text::new("message.show_file"),
        act: Rc::new(move |_| count.set(count.get() + 1)),
    });
    cx.update(|cx| show(message, cx));
    cx.run_until_parked();
    let press = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("show-file", cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    press(cx);
    assert_eq!(acted.get(), 0);
    cx.executor().advance_clock(READABLE);
    press(cx);
    assert_eq!(acted.get(), 1);
}

/// In a small window the card would cover the buttons of the dialog.
#[gpui_kit::test]
fn a_message_waits_until_the_dialog_is_gone(cx: &mut TestAppContext) {
    let window = open(cx);
    cx.update(|cx| show(message(Topic::Settings, Text::new("menu.view.light")), cx));
    assert!(has("close-message", window, cx), "there before the dialog");
    cx.update_window(window, |_, window, cx| {
        ask_to_delete("Mine", window, cx, |_, _| {});
    })
    .unwrap();
    settle(cx);
    assert!(!has("close-message", window, cx));
    cx.update(|cx| show(message(Topic::Start, Text::new("menu.view.dark")), cx));
    settle(cx);
    assert!(!has("close-message", window, cx), "a new one waits too");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    settle(cx);
    assert!(has("close-message", window, cx));
    assert_eq!(open_topics(cx).len(), 2, "nothing got lost");
}

/// A person who works in another window reads it there.
#[gpui_kit::test]
fn a_message_goes_to_a_window_without_a_dialog(cx: &mut TestAppContext) {
    let first = open(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let all = cx.windows();
    let second = *all.iter().find(|window| **window != first).unwrap();
    cx.update(|cx| show(message(Topic::Settings, Text::new("menu.view.light")), cx));
    let shown = |cx: &mut TestAppContext| {
        settle(cx);
        [first, second].map(|window| has("close-message", window, cx))
    };
    assert_eq!(shown(cx), [false, true], "the newest one");
    let ask = |window: AnyWindowHandle, cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            ask_to_delete("Mine", window, cx, |_, _| {});
        })
        .unwrap();
    };
    let leave = |window: AnyWindowHandle, cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press("escape", cx);
        })
        .unwrap();
    };
    ask(second, cx);
    assert_eq!(shown(cx), [true, false]);
    leave(second, cx);
    assert_eq!(shown(cx), [true, false], "a person reads it there");
    ask(second, cx);
    ask(first, cx);
    assert_eq!(shown(cx), [false, false]);
    leave(first, cx);
    assert_eq!(shown(cx), [true, false]);
}

/// The question about the second file closes, and only then the trash answers.
#[gpui_kit::test]
fn good_news_takes_no_place_of_a_failure_that_nobody_closed(cx: &mut TestAppContext) {
    let window = open(cx);
    let say = |kind, title, cx: &mut TestAppContext| {
        let message = Message {
            kind,
            ..message(Topic::SceneFile, title)
        };
        cx.update(|cx| show(message, cx));
        settle(cx);
    };
    let (failed, good) = (Text::new("menu.view.dark"), Text::new("menu.view.light"));
    cx.update_window(window, |_, window, cx| {
        ask_to_delete("Mine", window, cx, |_, _| {});
    })
    .unwrap();
    settle(cx);
    say(NotificationType::Error, failed, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    settle(cx);
    say(NotificationType::Info, good, cx);
    assert_eq!(words_of(window, cx)[0], "Dark");
    click("close-message", window, cx);
    say(NotificationType::Info, good, cx);
    assert_eq!(words_of(window, cx)[0], "Light");
}

/// The next message comes at the moment when the one before it closes.
#[gpui_kit::test]
fn a_second_press_does_not_close_the_next_message_unread(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(|cx| MainWindow::open(cx).detach());
    cx.run_until_parked();
    let window = cx.windows()[0];
    activate(window, cx);
    cx.update(|cx| {
        show(message(Topic::Start, Text::new("menu.view.light")), cx);
        show(message(Topic::Settings, Text::new("menu.view.dark")), cx);
    });
    let close = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            // The focus can go to the next card with the Tab key too.
            let card = card_in(window, cx).unwrap();
            card.focus(window, cx);
            window.render_frame(cx);
            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(window.find("close-message").focused(), Some(true));
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    cx.executor().advance_clock(READABLE);
    close(cx);
    assert_eq!(open_topics(cx).len(), 1);
    close(cx);
    assert_eq!(open_topics(cx).len(), 1);
    cx.executor().advance_clock(READABLE);
    close(cx);
    assert_eq!(open_topics(cx).len(), 0);
}
