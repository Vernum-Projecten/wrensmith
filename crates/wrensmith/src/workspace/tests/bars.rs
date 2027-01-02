// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bars at the left and the right of the panels.

use gpui_kit::OperatingSystem;
use gpui_kit::component::ActiveTheme;

use super::*;
use crate::bars::sides::{ShowNames, width as bar_width};
use crate::panels::documents::{self, Document, Then};
use crate::preferences;

const ALL: [&str; 5] = ["place-scene", "assets", "console", "inspector", "agent"];

/// Returns the buttons of both bars that have the blue of work, and those with the grey of what is open.
fn looks(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> (Vec<&'static str>, Vec<&'static str>) {
    cx.update_window(window, |_, window, cx| {
        // The first drawing knows where the focus went.
        window.render_frame(cx);
        window.render_frame(cx);
        let (blue, grey) = (cx.theme().list_active, cx.theme().secondary_active);
        let scale = window.scale_factor();
        let quads = window.painted_quads();
        let with = |colour: gpui_kit::Hsla| {
            let has = |name: &&str| {
                let at = button(name, window).unwrap();
                quads.iter().any(|quad| {
                    let same = |one: gpui_kit::ScaledPixels, other: Pixels| {
                        (one.as_f32() - f32::from(other) * scale).abs() < 1.5
                    };
                    quad.background == colour.into()
                        && same(quad.bounds.left(), at.left())
                        && same(quad.bounds.top(), at.top())
                        && same(quad.bounds.bottom(), at.bottom())
                })
            };
            ALL.into_iter().filter(has).collect()
        };
        (with(blue), with(grey))
    })
    .unwrap()
}

/// The panels have ids of their own, so this looks in the bars only.
fn button(name: &str, window: &Window) -> Option<Bounds<Pixels>> {
    let bars = ["left-bar", "right-bar"].map(|bar| window.find(bar).bounds());
    let mut titles = kinds().into_iter();
    let title = titles.find(|kind| kind.name() == name);
    let title = title.map(|kind| gpui_kit::SharedString::from(kind.title()));
    let title = title.unwrap_or_else(|| "Scene".into());
    let buttons = window.find_all_by_role(Role::Button).into_iter();
    let mut buttons = buttons.filter(|it| it.label() == Some(title.as_ref()));
    let found = buttons.find(|it| bars.iter().any(|bar| bar.contains(&it.bounds().center())));
    found.map(|it| it.bounds())
}

fn click(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let at = button(name, window).unwrap().center();
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn one_icon_is_blue_and_it_is_where_the_person_works(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let blue = |name| (vec![name], ["place-scene", "assets", "inspector"]);
    let see = |name, cx: &mut TestAppContext| {
        let (work, all) = blue(name);
        let open = all.into_iter().filter(|open| *open != name).collect();
        assert_eq!(looks(window, cx), (work, open), "{name}");
    };
    see("place-scene", cx);
    // The bar, the tree and the 3D view belong to the place.
    for name in [
        "place-scene",
        "place-scene",
        "place-scene",
        "assets",
        "inspector",
    ] {
        cx.simulate_keystrokes(window, "f6");
        cx.run_until_parked();
        see(name, cx);
    }
    // The bars are no place to work, so the inspector keeps the blue.
    for _ in 0..2 {
        cx.simulate_keystrokes(window, "f6");
        cx.run_until_parked();
        see("inspector", cx);
    }
    click("place-scene", window, cx);
    assert_eq!(focused(window, cx), Some("view"));
    see("place-scene", cx);
}

#[gpui_kit::test]
fn an_icon_opens_its_panel_and_a_second_click_hides_it(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    click("console", window, cx);
    assert!(on_screen(cx).contains(&"console"));
    assert_eq!(focused(window, cx), Some("console"));
    click("console", window, cx);
    assert!(!on_screen(cx).contains(&"console"));
    // A panel that moves to another side takes its icon along.
    act(window, toggle("agent"), cx);
    act(window, panels::MoveDown, cx);
    let at = |name, cx: &mut TestAppContext| {
        let found = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            button(name, window)
        });
        found.unwrap()
    };
    let (agent, assets) = (at("agent", cx).unwrap(), at("assets", cx).unwrap());
    assert_eq!(agent.left(), assets.left());
    act(window, panels::MoveLeft, cx);
    assert_eq!(at("agent", cx), None, "it is a tab of the place");
}

/// Nothing but this choice changes the width.
#[gpui_kit::test]
fn the_names_come_and_go_and_the_choice_stays(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let widths = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let bars = ["left-bar", "right-bar"].map(|bar| window.find(bar).bounds());
            assert_eq!(bars.map(|bar| bar.size.width), [bar_width(cx); 2]);
            let room = workspace_bounds(cx);
            assert_eq!(room.left(), bars[0].right());
            assert_eq!(room.right(), bars[1].left());
            bar_width(cx)
        })
        .unwrap()
    };
    let icons = widths(cx);
    act(window, ShowNames, cx);
    let names = widths(cx);
    assert!(names > icons);
    let is_marked =
        |cx: &TestAppContext| cx.read(|cx| cx.global::<Menus>().state(&ShowNames).unwrap().checked);
    assert!(is_marked(cx));
    wait(cx);
    let file = fs::read_to_string(around.path().join("settings/settings.toml")).unwrap();
    assert!(file.contains("bar_names = true"), "{file}");
    act(window, ShowNames, cx);
    assert_eq!(widths(cx), icons);
    assert!(!is_marked(cx));
    assert!(!cx.read(|cx| preferences::current(cx).shows_bar_names()));
}

/// The largest text at which the smallest window has the bars.
#[gpui_kit::test]
fn every_icon_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 800., 500., cx);
    let look = Look {
        size: InterfaceSize::new(150),
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let bars = ["left-bar", "right-bar"].map(|bar| window.find(bar).bounds());
            let all = ALL.map(|name| button(name, window).unwrap());
            for (at, one) in all.iter().enumerate() {
                let is_inside = |bar: &Bounds<Pixels>| {
                    bar.contains(&one.origin) && bar.contains(&one.bottom_right())
                };
                assert!(bars.iter().any(is_inside), "{one:?}");
                let mut others = all.iter().skip(at + 1);
                assert!(others.all(|other| !one.intersects(other)), "{all:?}");
            }
        })
        .unwrap();
        act(window, ShowNames, cx);
    }
}

/// A button at the top has all of it while there is no room for the bars.
#[gpui_kit::test]
fn one_button_takes_the_place_of_both_bars(cx: &mut TestAppContext) {
    take_the_place_of_both_bars(cx);
}

/// Windows and Linux have their menus in the window.
#[gpui_kit::test]
fn one_button_takes_the_place_of_both_bars_below_the_menus(cx: &mut TestAppContext) {
    cx.set_global(Menus::new(OperatingSystem::Linux));
    take_the_place_of_both_bars(cx);
}

fn take_the_place_of_both_bars(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let size_text = |percent, cx: &mut TestAppContext| {
        let size = InterfaceSize::new(percent);
        let look = Look {
            size,
            ..Look::default()
        };
        cx.update(|cx| set_look(look, cx));
        cx.run_until_parked();
    };
    // The left bar, the right bar and the button.
    let shown = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            ["left-bar", "right-bar", "place"].map(|id| window.try_find(id).is_some())
        })
        .unwrap()
    };
    resize_window(window, 800., 500., cx);
    assert_eq!(shown(cx), [true, true, false]);
    // The keyboard is in the bar when it goes.
    cx.simulate_keystrokes(window, "f6");
    cx.run_until_parked();
    size_text(200, cx);
    assert_eq!(shown(cx), [false, false, true]);
    let room = cx.read(workspace_bounds);
    assert_eq!((room.left(), room.size.width), (px(0.), px(800.)));

    cx.simulate_keystrokes(window, "enter");
    cx.run_until_parked();
    let items = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // The row with the menus of the app has such items too, at the very top.
        let menu = window.find_all_by_role(Role::Menu).into_iter().next_back();
        let menu = menu.unwrap().bounds();
        let items = window.find_all_by_role(Role::MenuItem).into_iter();
        let items = items.map(|item| (item.label().unwrap().to_owned(), item.bounds().center()));
        items
            .filter(|(_, at)| menu.contains(at))
            .collect::<Vec<_>>()
    });
    let items = items.unwrap();
    let names: Vec<_> = items.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Scene", "Add", "File", "Tools", "Edit", "Task"]);
    let (_, tools) = items[3];
    gpui_kit::VisualTestContext::from_window(window, cx)
        .simulate_click(tools, gpui_kit::Modifiers::default());
    assert!(on_screen(cx).contains(&"console"));
    assert_eq!(focused(window, cx), Some("console"));
    click_label("Scene", window, cx);
    cx.simulate_keystrokes(window, "enter");
    cx.run_until_parked();
    assert_eq!(focused(window, cx), Some("view"));

    size_text(100, cx);
    assert_eq!(shown(cx), [true, true, false]);
    // Wide enough, and too low for the icons of the left bar.
    resize_window(window, 1440., 160., cx);
    assert_eq!(shown(cx), [false, false, true]);
}

/// Nothing stands there first and then goes.
#[gpui_kit::test]
fn a_start_in_a_small_window_has_the_button_at_once(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 800., 500., cx);
    wait(cx);
    act(window, CloseWindow, cx);
    cx.quit();
    let mut cx = cx.new_app();
    let settings = around.path().join("settings");
    fs::create_dir_all(&settings).unwrap();
    fs::write(
        settings.join("settings.toml"),
        "interface.text_size = 200\n",
    )
    .unwrap();
    let window = start(around.path(), &mut cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // On Linux the shadow of the window comes on top of its smallest size.
        assert!(window.viewport_size().width < px(900.));
        assert!(window.try_find("place").is_some());
        assert!(window.try_find("left-bar").is_none());
    })
    .unwrap();
}

/// Somebody without a mouse reads the name too, and hears whether a panel is open.
#[gpui_kit::test]
fn the_keyboard_reaches_every_icon_and_shows_its_name(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let texts = |cx: &mut TestAppContext| {
        let texts = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find_all_by_role(Role::Tooltip).len()
        });
        texts.unwrap()
    };
    let press = |key: &str, cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    assert_eq!(texts(cx), 0);
    cx.simulate_keystrokes(window, "f6");
    cx.run_until_parked();
    assert_eq!(texts(cx), 1);
    press("down", cx);
    press("enter", cx);
    assert!(!on_screen(cx).contains(&"assets"), "it was open");
    press("down", cx);
    press("enter", cx);
    assert_eq!(focused(window, cx), Some("console"));
    assert_eq!(texts(cx), 0);
}

/// A file that is open in a tab.
struct Sheet(gpui_kit::FocusHandle);

impl Focusable for Sheet {
    fn focus_handle(&self, _: &App) -> gpui_kit::FocusHandle {
        self.0.clone()
    }
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Document for Sheet {
    fn set_seen(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) {}

    fn is_unsaved(&self, _: &App) -> bool {
        false
    }

    fn before_close(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        then(window, cx);
    }
}

/// A scene that a person puts beside the inspector is still the scene, and no icon of a panel takes it away.
#[gpui_kit::test]
fn a_file_at_the_right_belongs_to_the_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let with_files = |cx: &mut App| {
        add_all(cx);
        let build = |_: &str, _: &mut Window, cx: &mut App| {
            Some(cx.new(|cx: &mut Context<Sheet>| Sheet(cx.focus_handle())))
        };
        documents::add("sheet", build, cx);
    };
    let window = start_in_front(around.path(), with_files, cx);
    let tab = documents::name("sheet", "one");
    act(window, documents::Open { tab: tab.clone() }, cx);
    act(window, panels::MoveRight, cx);
    assert_eq!(side(&tab, cx), Some(Side::Right));
    assert_eq!(looks(window, cx).0, ["place-scene"]);
    // No icon leads to the file, so this side has its tabs again.
    let tabs = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let tabs = window.find_all_by_role(Role::Tab).into_iter();
        tabs.filter_map(|tab| Some(tab.label()?.to_owned()))
            .collect::<Vec<_>>()
    });
    let tabs = tabs.unwrap();
    assert!(
        ["one", "Edit"]
            .iter()
            .all(|name| tabs.iter().any(|tab| tab == name)),
        "{tabs:?}"
    );
    click("inspector", window, cx);
    assert_eq!(looks(window, cx).0, ["inspector"]);
    click("inspector", window, cx);
    let workspace = workspace(cx);
    assert!(cx.read(|cx| workspace.read(cx).is_on_screen(&tab, cx)));
    assert_eq!(looks(window, cx).0, ["place-scene"]);
}

#[gpui_kit::test]
fn a_panel_that_fills_the_window_hides_as_any_other(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("console"), cx);
    act(window, panels::FillWindow, cx);
    assert_eq!(on_screen(cx), ["console"]);
    click("console", window, cx);
    assert_eq!(on_screen(cx), ["scene", "view", "inspector"]);
}

/// The next part is the one after the bar, and not the first of all.
#[gpui_kit::test]
fn the_keys_go_on_from_any_icon(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    for (icon, key, to) in [
        ("console", "f6", "scene"),
        ("console", "shift-f6", "agent"),
        ("agent", "shift-f6", "inspector"),
    ] {
        let workspace = workspace(cx);
        cx.update_window(window, |_, window, cx| {
            let icon = workspace.update(cx, |it, cx| it.icon(&icon.into(), cx));
            icon.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.simulate_keystrokes(window, key);
        cx.run_until_parked();
        let now = focused(window, cx);
        if to == "agent" {
            assert_eq!(
                now, None,
                "the bar at the right is before the one at the left"
            );
        } else {
            assert_eq!(now, Some(to));
        }
    }
}

#[gpui_kit::test]
fn a_screen_reader_hears_what_is_open(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    gpui_kit::VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.run_until_parked();
    let tree = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    let tree: serde_json::Value = serde_json::from_str(&tree.unwrap()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let heard = |name: &str| {
        let mut all = nodes.values().map(|node| &node["aria"]);
        let button = all.find(|aria| aria["role"] == "Button" && aria["label"] == name);
        button.unwrap().clone()
    };
    assert_eq!(heard("Scene")["selected"], true);
    assert_eq!(heard("File")["toggled"], "True");
    assert_eq!(heard("Task")["toggled"], "False");
}

#[gpui_kit::test]
fn the_names_are_still_there_after_a_restart(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, ShowNames, cx);
    wait(cx);
    cx.quit();
    let mut cx = cx.new_app();
    start(around.path(), &mut cx);
    assert!(cx.read(|cx| preferences::current(cx).shows_bar_names()));
}

/// The sizes of the design, which nobody sees by eye.
#[gpui_kit::test]
fn the_buttons_and_the_heads_have_the_sizes_of_the_design(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 2400., 1300., cx);
    for (percent, scale) in [(100, 1.), (200, 2.)] {
        let look = Look {
            size: InterfaceSize::new(percent),
            ..Look::default()
        };
        for (bar, width, height) in [(48., 40., 36.), (72., 64., 46.)] {
            // A change of a setting brings back the look of the settings.
            cx.update(|cx| set_look(look, cx));
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let is = |one: Pixels, other: f32| (one - px(other * scale)).abs() < px(0.1);
                assert!(is(bar_width(cx), bar), "{percent}");
                for name in ALL {
                    let size = button(name, window).unwrap().size;
                    assert!(is(size.width, width) && is(size.height, height), "{size:?}");
                }
                let heads = heads(window).into_iter();
                let heads: Vec<_> = heads.map(|head| head.bounds().size.height).collect();
                // A title stands over a line of one pixel.
                let fits = |head: &Pixels| is(*head, 32.) || is(*head + px(1.), 32.);
                assert!(heads.iter().all(fits), "{percent}: {heads:?}");
            })
            .unwrap();
            act(window, ShowNames, cx);
        }
    }
}

/// On Linux GPUI Kit draws the menu of the system in the window, so a test can use it there.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn a_right_click_on_a_bar_shows_the_names(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let shows = |cx: &TestAppContext| cx.read(|cx| preferences::current(cx).shows_bar_names());
    for (bar, is_by_keys) in [("right-bar", false), ("left-bar", true)] {
        let before = shows(cx);
        if is_by_keys {
            cx.simulate_keystrokes(window, "f6 shift-f10");
        } else {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let at = window.find(bar).bounds().center();
                window.pointer_down(at, MouseButton::Right, cx);
                window.pointer_up(at, MouseButton::Right, cx);
            })
            .unwrap();
        }
        cx.run_until_parked();
        let at = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find_by_label("Show names").bounds().center()
        });
        let at = at.unwrap();
        cx.update_window(window, |_, window, cx| {
            window.pointer_down(at, MouseButton::Left, cx);
            window.pointer_up(at, MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_ne!(shows(cx), before, "{bar}");
    }
}
