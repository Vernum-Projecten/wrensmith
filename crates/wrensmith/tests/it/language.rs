// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changing the language changes the whole app, and a language with long texts fits.

use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn a_language_without_a_file_changes_nothing(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(|cx| {
        assert!(wrensmith::set_language("xx", cx).is_err());
        assert_eq!(&*gpui_kit::component::locale(), "en");
        assert!(wrensmith::set_language("en", cx).is_ok());
    });
}

#[cfg(not(debug_assertions))]
#[gpui_kit::test]
fn a_release_has_no_test_language(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    for language in ["en-XA", "ar-XB"] {
        assert!(
            cx.update(|cx| wrensmith::set_language(language, cx))
                .is_err()
        );
    }
}

/// These use the test languages, which a release does not have.
#[cfg(debug_assertions)]
#[expect(
    clippy::disallowed_methods,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "windows and text have sizes in pixels, and a helper may fail the test"
)]
mod test_language {
    use std::collections::BTreeSet;

    use gpui_kit::base::LayoutDirection;
    use gpui_kit::component::Theme;
    use gpui_kit::component::clipboard::Clipboard;
    use gpui_kit::test::{ElementSnapshot, TestQueryExt, TestWindowExt};
    use gpui_kit::{
        AnyWindowHandle, AppContext, Bounds, Context, Decorations, IntoElement, OwnedMenu,
        OwnedMenuItem, Pixels, Render, Role, ScrollDelta, ScrollEvent, Size, TestAppContext,
        Tiling, VisualTestContext, Window, WindowOptions, point, px, size,
    };
    use wrensmith::theme::{InterfaceSize, Look, set_look};
    use wrensmith::{About, MainWindow, set_language};

    use crate::drawn::Drawn;

    /// These names are the same in every language.
    const NAMES: [&str; 2] = ["Wrensmith", "GPUI Kit"];

    fn change(language: &str, cx: &mut TestAppContext) {
        cx.update(|cx| set_language(language, cx)).unwrap();
        cx.run_until_parked();
    }

    /// Opens the main window and the About window.
    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, AnyWindowHandle) {
        cx.update(wrensmith::start);
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let main = cx.windows()[0];
        cx.update(|cx| cx.dispatch_action(&About));
        cx.run_until_parked();
        let about = cx.windows().into_iter().find(|window| *window != main);
        (main, about.unwrap())
    }

    fn elements(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<ElementSnapshot> {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.elements()
        })
        .unwrap()
    }

    /// Returns the name of each menu and of each of its items.
    fn names(menus: Vec<OwnedMenu>) -> Vec<String> {
        let mut names = Vec::new();
        for menu in menus {
            names.push(menu.name.to_string());
            for item in menu.items {
                match item {
                    OwnedMenuItem::Separator => {}
                    OwnedMenuItem::Action { name, .. } => names.push(name),
                    OwnedMenuItem::Submenu(menu) => names.extend(self::names(vec![menu])),
                    OwnedMenuItem::SystemMenu(menu) => names.push(menu.name.to_string()),
                }
            }
        }
        names
    }

    fn is_translated(text: &str) -> bool {
        text.starts_with('[')
    }

    #[gpui_kit::test]
    fn open_windows_titles_and_menus_change_at_once(cx: &mut TestAppContext) {
        let (_, about) = open(cx);
        let title =
            |cx: &mut TestAppContext| VisualTestContext::from_window(about, cx).window_title();
        let shows = |text: &str, cx: &mut TestAppContext| {
            let shown = elements(about, cx);
            shown.iter().any(|element| element.value() == Some(text))
        };
        let menus = |cx: &mut TestAppContext| names(cx.update(|cx| cx.get_menus()).unwrap());
        let english = menus(cx);
        assert!(shows("Version", cx));

        change("ar-XB", cx);
        assert_eq!(
            title(cx).as_deref(),
            Some("[About Wrensmith About Wrensmith]")
        );
        assert!(shows("[Version Version]", cx));
        assert!(!shows("Version", cx));
        assert!(menus(cx).contains(&"[Close window Close window]".to_owned()));
        assert_eq!(
            cx.update(|cx| LayoutDirection::global(cx)),
            LayoutDirection::Rtl
        );

        change("en", cx);
        assert_eq!(title(cx).as_deref(), Some("About Wrensmith"));
        assert!(shows("Version", cx));
        assert_eq!(menus(cx), english);
        assert_eq!(
            cx.update(|cx| LayoutDirection::global(cx)),
            LayoutDirection::Ltr
        );
    }

    #[gpui_kit::test]
    fn an_item_keeps_its_shortcut_in_another_language(cx: &mut TestAppContext) {
        cx.update(wrensmith::start);
        let count =
            |cx: &mut TestAppContext| cx.update(|cx| cx.key_bindings().borrow().bindings().count());
        let before = count(cx);
        change("en-XA", cx);
        assert_eq!(count(cx), before);
    }

    struct CopyButton;

    impl Render for CopyButton {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            // GPUI Kit names a copy button without a label.
            Clipboard::new("kit")
        }
    }

    #[gpui_kit::test]
    fn the_texts_of_gpui_kit_follow(cx: &mut TestAppContext) {
        cx.update(wrensmith::start);
        cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| CopyButton))
        })
        .detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        for (language, expected) in [("en-XA", "[Copy Copy]"), ("en", "Copy")] {
            change(language, cx);
            let shown = elements(window, cx);
            let button = shown
                .iter()
                .find(|element| element.role() == Some(Role::Button));
            assert_eq!(button.unwrap().label(), Some(expected));
        }
    }

    #[test]
    fn no_text_of_the_menus_or_about_skips_the_files() {
        let (mut cx, drawn) = Drawn::context();
        let cx = &mut cx;
        let (main, about) = open(cx);
        // Linux lets the app draw the title bar of About.
        for (tiling, text) in [(None, 110), (Some(Tiling::default()), 125)] {
            if let Some(tiling) = tiling {
                cx.simulate_window_decorations_change(about, Decorations::Client { tiling });
            }
            change("en", cx);
            // The facts themselves have no language. The copied lines end with them.
            cx.update_window(about, |_, window, cx| {
                window.render_frame(cx);
                window.click("copy", cx);
            })
            .unwrap();
            let copied = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap();
            let facts = copied.lines().filter_map(|line| line.split_once(": "));
            let facts = facts
                .map(|(_, fact)| fact)
                .filter(|fact| *fact != "Not known");
            let same: BTreeSet<_> = facts.chain(NAMES).collect();

            // A text that stays the same is only drawn anew at another size.
            choose_size(text, cx);
            drawn.take();
            change("en-XA", cx);
            for window in [main, about] {
                for element in elements(window, cx) {
                    let spoken = [
                        element.label(),
                        element.value(),
                        element.description(),
                        element.placeholder(),
                    ];
                    for text in spoken.into_iter().flatten() {
                        assert!(is_translated(text) || same.contains(text), "{element:?}");
                    }
                }
            }
            let drawn = drawn.take();
            assert!(drawn.contains("[Licence Licence]"), "{drawn:?}");
            // GPUI measures the letters one by one when it shortens a title, as on Linux.
            let skipped: Vec<_> = drawn
                .iter()
                .filter(|text| text.chars().count() > 1 && !is_translated(text))
                .filter(|text| !same.contains(text.as_str()))
                .collect();
            assert!(skipped.is_empty(), "{skipped:?}");
        }
        let menus = names(cx.update(|cx| cx.get_menus()).unwrap());
        assert!(menus.len() > 15, "{menus:?}");
        for name in menus {
            assert!(is_translated(&name) || name == "Wrensmith", "{name}");
        }
        cx.quit();
    }

    /// Chooses the size of the interface and returns its root size.
    fn choose_size(percent: u16, cx: &mut TestAppContext) -> Pixels {
        let look = Look {
            size: InterfaceSize::new(percent),
            ..Look::default()
        };
        cx.update(|cx| {
            set_look(look, cx);
            Theme::global(cx).font_size
        })
    }

    /// Returns the links and the texts of About, without the button that shows an icon only.
    fn parts(about: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<(String, Bounds<Pixels>)> {
        let shown = elements(about, cx).into_iter().filter_map(|element| {
            let text = match element.role() {
                Some(Role::Link) => element.label(),
                Some(Role::Label) => element.value(),
                _ => None,
            };
            Some((text?.to_owned(), element.bounds()))
        });
        // A title bar shortens a title that is too long, as the system does.
        shown.filter(|(text, _)| !text.contains("About")).collect()
    }

    /// Fails when a part of About lies outside the window, is too small for its text, or
    /// covers another part.
    fn check_fits(
        about: AnyWindowHandle,
        window: Size<Pixels>,
        text: Pixels,
        cx: &mut TestAppContext,
    ) {
        let parts = parts(about, cx);
        // Two names, seven facts with their names, four links and the text of the button.
        assert!(parts.len() >= 20, "{parts:?}");
        // The smallest text of the window, with the letters of the text system for tests.
        let letter = text * 0.875 * 0.6;
        for (index, (name, bounds)) in parts.iter().enumerate() {
            let what = format!("{name:?} at {bounds:?} in {window:?}");
            assert!(
                bounds.left() >= px(0.) && bounds.right() <= window.width,
                "{what}"
            );
            let letters = f32::from(u16::try_from(name.chars().count()).unwrap());
            let needed = letter * letters / bounds.size.width;
            assert!(bounds.size.height >= text * 0.875 * needed, "{what}");
            for (other, others) in &parts[index + 1..] {
                assert!(
                    !bounds.intersects(others),
                    "{what} covers {other:?} at {others:?}"
                );
            }
        }
        // Everything can be scrolled into view.
        for (delta, first) in [(px(-10_000.), false), (px(10_000.), true)] {
            VisualTestContext::from_window(about, cx).simulate_event(ScrollEvent {
                position: point(window.width / 2., window.height / 2.),
                delta: ScrollDelta::Pixels(point(px(0.), delta)),
                ..ScrollEvent::default()
            });
            let parts = self::parts(about, cx);
            let top = parts.iter().map(|(_, bounds)| bounds.top()).min().unwrap();
            let bottom = parts
                .iter()
                .map(|(_, bounds)| bounds.bottom())
                .max()
                .unwrap();
            if first {
                assert!(top >= px(0.), "{top:?}");
            } else {
                assert!(bottom <= window.height, "{bottom:?} in {window:?}");
            }
        }
    }

    #[test]
    fn nothing_in_about_is_cut_off() {
        let (mut cx, drawn) = Drawn::context();
        let cx = &mut cx;
        let (_, about) = open(cx);
        // The smallest size of the window, and the size it opens with.
        let sizes = [size(px(360.), px(320.)), size(px(480.), px(440.))];
        // Windows and some desktops of Linux let the app draw the title bar.
        for (window, bar) in sizes.map(|size| [(size, false), (size, true)]).concat() {
            let decorations = if bar {
                Decorations::Client {
                    tiling: Tiling::tiled(),
                }
            } else {
                Decorations::Server
            };
            cx.simulate_window_decorations_change(about, decorations);
            cx.simulate_window_resize(about, window);
            for percent in [100, 200] {
                let text = choose_size(percent, cx);
                for language in ["en", "en-XA", "ar-XB"] {
                    drawn.take();
                    change(language, cx);
                    check_fits(about, window, text, cx);
                    // A text that does not fit on its line gets this at its end.
                    let cut: Vec<_> = drawn
                        .take()
                        .into_iter()
                        .filter(|text| text.contains('…') && !text.contains("problem"))
                        .filter(|text| !text.contains("About"))
                        .collect();
                    assert!(cut.is_empty(), "{cut:?}");
                }
            }
        }
        cx.quit();
    }

    /// The bar inside the window is for Windows and Linux.
    #[cfg(not(target_os = "macos"))]
    #[gpui_kit::test]
    fn the_bar_inside_the_window_changes_too(cx: &mut TestAppContext) {
        let (main, _) = open(cx);
        change("en-XA", cx);
        let shown = elements(main, cx);
        assert!(
            shown
                .iter()
                .any(|element| element.label() == Some("[File File]"))
        );
        assert!(!shown.iter().any(|element| element.label() == Some("File")));
    }
}
