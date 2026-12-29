// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One choice changes the look of every window: its size (DSK-15), light or dark (DSK-4) and
//! the contrast (Q-18).

#![expect(
    clippy::disallowed_methods,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "sizes in a test are pixels, and a helper of a test may fail the test"
)]

use gpui_kit::component::{ActiveTheme, WindowExt};
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Keystroke, OwnedMenuItem, TestAppContext, WindowOptions, px, size,
};
use wrensmith::MainWindow;
use wrensmith::theme::{Brightness, Contrast, InterfaceSize, Look, look, set_look};

use crate::drawn::Drawn;
use crate::gallery::{self, Gallery};

const NORMAL: f32 = 13.;
const SMALLEST: f32 = 12.;

fn open_main(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    cx.windows()[0]
}

fn open_page(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(wrensmith::start);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Gallery::new(window, cx))
        })
        .detach();
    });
    cx.run_until_parked();
    cx.windows()[0]
}

fn press(keys: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_keystroke(Keystroke::parse(keys).unwrap(), cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn percent(cx: &mut TestAppContext) -> u16 {
    cx.update(|cx| look(cx).size.percent())
}

/// Returns the keys of this system for a shortcut.
fn keys(mac: &'static str, others: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        others
    }
}

/// Returns the checked and the disabled items of the View menu.
fn marks(cx: &mut TestAppContext) -> (Vec<String>, Vec<String>) {
    let menus = cx.update(|cx| cx.get_menus()).unwrap();
    let view = menus.into_iter().find(|menu| menu.name == "View").unwrap();
    let (mut checks, mut offs) = (Vec::new(), Vec::new());
    for item in view.items {
        if let OwnedMenuItem::Action {
            name,
            checked,
            disabled,
            ..
        } = item
        {
            if checked {
                checks.push(name.clone());
            }
            if disabled {
                offs.push(name);
            }
        }
    }
    (checks, offs)
}

#[gpui_kit::test]
fn the_shortcuts_change_the_size_and_the_menu_shows_the_ends(cx: &mut TestAppContext) {
    let main = open_main(cx);
    assert_eq!(marks(cx).1, ["Normal size"]);
    press(keys("cmd-+", "ctrl-+"), main, cx);
    assert_eq!(percent(cx), 110);
    press(keys("cmd-=", "ctrl-="), main, cx);
    assert_eq!(percent(cx), 125);
    assert_eq!(marks(cx).1, [""; 0]);
    for _ in 0..5 {
        press(keys("cmd-+", "ctrl-+"), main, cx);
    }
    assert_eq!(percent(cx), 200);
    assert_eq!(marks(cx).1, ["Larger"]);
    press(keys("cmd-0", "ctrl-0"), main, cx);
    assert_eq!(percent(cx), 100);
    for _ in 0..5 {
        press(keys("cmd--", "ctrl--"), main, cx);
    }
    assert_eq!(percent(cx), 75);
    assert_eq!(marks(cx).1, ["Smaller"]);
}

#[gpui_kit::test]
fn the_menu_shows_what_the_person_chose(cx: &mut TestAppContext) {
    open_main(cx);
    assert_eq!(marks(cx).0, ["As the system"]);
    for (brightness, contrast, expected) in [
        (Brightness::Light, Contrast::Normal, &["Light"][..]),
        (
            Brightness::Dark,
            Contrast::Strong,
            &["Dark", "Strong contrast"],
        ),
    ] {
        let look = Look {
            brightness,
            contrast,
            ..Look::default()
        };
        cx.update(|cx| set_look(look, cx));
        assert_eq!(marks(cx).0, expected);
    }
}

#[gpui_kit::test]
fn a_strong_contrast_works_in_light_and_dark(cx: &mut TestAppContext) {
    open_main(cx);
    for (brightness, back, front) in [
        (Brightness::Light, gpui_kit::white(), gpui_kit::black()),
        (Brightness::Dark, gpui_kit::black(), gpui_kit::white()),
    ] {
        cx.update(|cx| {
            let look = Look {
                brightness,
                contrast: Contrast::Strong,
                ..Look::default()
            };
            set_look(look, cx);
            assert_eq!(cx.theme().background.to_rgb(), back.to_rgb());
            assert_eq!(cx.theme().foreground.to_rgb(), front.to_rgb());
        });
    }
}

/// The keys beside an item of a menu that GPUI Kit draws. They are 11.1 pixels at 100
/// percent, and no theme and no style reaches them.
const OUT_OF_REACH: [&str; 2] = ["⌘D", "Ctrl+D"];

#[test]
fn every_component_draws_our_fonts_in_our_sizes_and_grows_with_the_choice() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let page = open_page(cx);
    for steps in InterfaceSize::STEPS {
        // Everything is in view, so everything is drawn.
        cx.simulate_window_resize(page, size(px(4000.), px(4000.)));
        drawn.take_sizes();
        cx.update(|cx| {
            let look = Look {
                size: steps,
                ..Look::default()
            };
            set_look(look, cx);
        });
        cx.update_window(page, |_, window, cx| {
            window.close_all_dialogs(cx);
            window.clear_notifications(cx);
            gallery::notify(window, cx);
            gallery::ask(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(page, |_, window, cx| window.render_frame(cx))
            .unwrap();
        let scale = f32::from(steps.percent()) / 100.;
        let texts = drawn.take_sizes();
        assert!(texts.len() > 100, "{}", texts.len());
        for (text, pixels, font) in &texts {
            let at_normal = pixels / scale;
            assert!(
                at_normal > SMALLEST - 0.01 || OUT_OF_REACH.contains(&text.as_str()),
                "{text:?} is {at_normal} pixels"
            );
            assert!(
                font == "Inter" || font == "JetBrains Mono",
                "{text:?} uses {font:?}"
            );
        }
        for text in [
            "Create",
            "Kestrel 41",
            "Fast",
            "Shadows",
            "island.bsn",
            "Duplicate",
            "Cancel",
        ] {
            let found: Vec<_> = texts.iter().filter(|(drawn, ..)| drawn == text).collect();
            assert!(!found.is_empty(), "{text} is not drawn");
            for (_, pixels, _) in found {
                assert!(
                    (pixels / scale - NORMAL).abs() < 0.01,
                    "{text} is {pixels} pixels at {scale}"
                );
            }
        }
    }
    cx.quit();
}

/// The page has the bar with the menus that Windows and Linux show inside the window.
#[test]
fn the_smallest_window_shows_every_menu_at_the_largest_size() {
    let (mut cx, _) = Drawn::context();
    let cx = &mut cx;
    let page = open_page(cx);
    let window = size(px(800.), px(500.));
    cx.simulate_window_resize(page, window);
    let look = Look {
        size: InterfaceSize::LARGEST,
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    cx.run_until_parked();
    let menus: Vec<_> = cx
        .update_window(page, |_, window, cx| {
            window.render_frame(cx);
            let shown = window.find_all("menu");
            shown
                .iter()
                .map(gpui_kit::test::ElementSnapshot::bounds)
                .collect()
        })
        .unwrap();
    assert!(menus.len() >= 5, "{menus:?}");
    for menu in menus {
        assert!(menu.right() <= window.width, "{menu:?}");
        // The bar is 68 pixels high at this size.
        assert!(menu.bottom() <= px(69.), "{menu:?}");
    }
    cx.quit();
}

#[cfg(debug_assertions)]
#[gpui_kit::test]
fn the_components_read_in_the_direction_of_the_language(cx: &mut TestAppContext) {
    let page = open_page(cx);
    let left_to_right = |cx: &mut TestAppContext| {
        cx.update_window(page, |_, window, cx| {
            window.render_frame(cx);
            let left = |label| window.find_all_by_label(label)[0].bounds().left();
            left("island.bsn") < left("food_plant.bsn")
        })
        .unwrap()
    };
    for (language, expected) in [("en", true), ("ar-XB", false), ("en-XA", true)] {
        cx.update(|cx| wrensmith::set_language(language, cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(left_to_right(cx), expected, "{language}");
    }
}
