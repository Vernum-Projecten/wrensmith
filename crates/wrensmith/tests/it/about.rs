// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The About window opens once, works with the keyboard and tells nothing about a person.

use std::env;
use std::error::Error;
use std::time::Duration;

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, Decorations, Role, TestAppContext, Tiling};
use wrensmith::{About, CloseWindow, MainWindow};

/// Opens the main window and the About window.
async fn open(
    cx: &mut TestAppContext,
) -> Result<(AnyWindowHandle, AnyWindowHandle), Box<dyn Error>> {
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).await?;
    let main = cx.windows().first().copied().ok_or("no window")?;
    show(cx);
    let about = cx.windows().into_iter().find(|window| *window != main);
    Ok((main, about.ok_or("the About window is not there")?))
}

fn show(cx: &mut TestAppContext) {
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn opening_about_twice_shows_the_same_window(cx: &mut TestAppContext) {
    let (_, about) = open(cx).await.unwrap();
    // The first time puts About in front. After that, the menu acts on About itself.
    for time in 1..=3 {
        show(cx);
        assert_eq!(cx.windows().len(), 2, "time {time}");
        assert!(cx.windows().contains(&about), "time {time}");
    }
}

#[gpui_kit::test]
async fn about_asked_for_twice_at_once_opens_once(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).await.unwrap();
    cx.update(|cx| {
        cx.dispatch_action(&About);
        cx.dispatch_action(&About);
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
}

#[gpui_kit::test]
async fn closing_about_keeps_the_main_window_and_about_opens_again(cx: &mut TestAppContext) {
    let (main, about) = open(cx).await.unwrap();
    cx.dispatch_action(about, CloseWindow);
    cx.run_until_parked();
    assert_eq!(cx.windows(), [main]);
    show(cx);
    assert_eq!(cx.windows().len(), 2);
}

#[gpui_kit::test]
async fn escape_closes_about(cx: &mut TestAppContext) {
    let (main, about) = open(cx).await.unwrap();
    cx.update_window(about, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_keystroke(gpui_kit::Keystroke::parse("escape").unwrap(), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows(), [main]);
}

#[gpui_kit::test]
async fn the_copied_text_names_no_person_and_no_folder(cx: &mut TestAppContext) {
    let (_, about) = open(cx).await.unwrap();
    cx.update_window(about, |_, window, cx| {
        window.render_frame(cx);
        window.click("copy", cx);
    })
    .unwrap();
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    let text = copied.unwrap();
    assert!(text.starts_with("Wrensmith\nVersion: "), "{text}");
    // The system tells its name after the window is there.
    assert!(!text.contains("System: Not known"), "{text}");
    assert!(!text.contains(['/', '\\']), "{text}");
    for variable in ["USER", "USERNAME", "HOME", "USERPROFILE"] {
        if let Ok(value) = env::var(variable) {
            let personal = text.split_whitespace().any(|word| word == value);
            assert!(!personal, "{variable} is in: {text}");
        }
    }
}

/// Draws About, looks for the button with this name, and clicks on it when asked.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn button(cx: &mut TestAppContext, about: AnyWindowHandle, name: &str, clicks: bool) {
    cx.run_until_parked();
    cx.update_window(about, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find_by_label(name).role(), Some(Role::Button));
        if clicks {
            window.click("copy", cx);
        }
    })
    .unwrap();
}

#[gpui_kit::test]
async fn the_button_says_for_a_moment_that_it_copied(cx: &mut TestAppContext) {
    let (_, about) = open(cx).await.unwrap();
    let places = |cx: &mut TestAppContext| {
        cx.update_window(about, |_, window, cx| {
            window.render_frame(cx);
            ["check-for-updates", "copy", "close"].map(|id| window.find(id).bounds())
        })
        .unwrap()
    };
    let before = places(cx);
    button(cx, about, "Copy", true);
    button(cx, about, "Copied", false);
    assert_eq!(places(cx), before, "nothing moves");
    // A second click starts the time anew.
    cx.executor().advance_clock(Duration::from_millis(1500));
    button(cx, about, "Copied", true);
    cx.executor().advance_clock(Duration::from_millis(1500));
    button(cx, about, "Copied", false);
    cx.executor().advance_clock(Duration::from_millis(600));
    button(cx, about, "Copy", false);
}

#[gpui_kit::test]
async fn the_links_work_with_the_keyboard(cx: &mut TestAppContext) {
    let (_, about) = open(cx).await.unwrap();
    for (id, address) in [
        ("website", "https://wrensmith.eu"),
        ("source", "https://github.com/Vernum-Projecten/wrensmith"),
        (
            "licence",
            "https://github.com/Vernum-Projecten/wrensmith#licence",
        ),
        ("licences", "https://wrensmith.eu/licences/"),
    ] {
        cx.update_window(about, |_, window, cx| {
            window.render_frame(cx);
            window.press("tab", cx);
            let link = window.find(id);
            assert_eq!(link.focused(), Some(true), "{id}");
            assert_eq!(link.role(), Some(Role::Link), "{id}");
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.opened_url().as_deref(), Some(address));
    }
    // Windows and some desktops of Linux have another Close in the title bar.
    let tiling = Tiling::default();
    cx.simulate_window_decorations_change(about, Decorations::Client { tiling });
    cx.update_window(about, |_, window, cx| {
        window.render_frame(cx);
        window.find("close-window");
    })
    .unwrap();
    // The Tab key never goes there.
    for id in ["check-for-updates", "copy", "close", "website"] {
        cx.update_window(about, |_, window, cx| {
            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(window.find(id).focused(), Some(true), "{id}");
        })
        .unwrap();
    }
}

#[gpui_kit::test]
async fn enter_closes_about_at_once(cx: &mut TestAppContext) {
    let (main, about) = open(cx).await.unwrap();
    cx.update_window(about, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("close").focused(), Some(true));
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows(), [main]);
}

/// The bar inside the window is for Windows and Linux.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
async fn about_opens_from_the_bar_with_the_keyboard(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).await.unwrap();
    let main = cx.windows()[0];
    // F10 reaches the bar, Left goes round to Help, and Up goes round to About.
    for key in ["f10", "left", "down", "up", "enter"] {
        cx.update_window(main, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    assert_eq!(cx.windows().len(), 2);
}
