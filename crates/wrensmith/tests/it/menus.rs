// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menus hold only what works, and every system gets its own shortcuts.

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Entity, InteractiveElement, IntoElement, Keystroke, Menu,
    MenuItem, OperatingSystem, ParentElement, Render, TestAppContext, Window, WindowOptions,
    actions, div,
};
use wrensmith::menus::{Item, MenuName, Menus, Place, SYSTEM, WINDOW_CONTEXT, add};
use wrensmith::{CloseWindow, MainWindow, Text, add_items};

const SYSTEMS: [OperatingSystem; 3] = [
    OperatingSystem::Mac,
    OperatingSystem::Windows,
    OperatingSystem::Linux,
];

fn menus(system: OperatingSystem) -> Menus {
    let mut menus = Menus::new(system);
    add_items(&mut menus);
    menus
}

/// Returns each menu as its name and its items, with a line as `-`.
fn texts(menus: Vec<Menu>) -> Vec<(String, Vec<String>)> {
    let text = |item| match item {
        MenuItem::Separator => "-".to_owned(),
        MenuItem::Action { name, .. } => name.to_string(),
        MenuItem::Submenu(menu) => menu.name.to_string(),
        MenuItem::SystemMenu(menu) => menu.name.to_string(),
    };
    menus
        .into_iter()
        .map(|menu| {
            let items = menu.items.into_iter().map(text).collect();
            (menu.name.to_string(), items)
        })
        .collect()
}

/// Returns the items that the window in front does not handle.
fn unhandled(window: AnyWindowHandle, cx: &mut TestAppContext) -> gpui_kit::Result<Vec<String>> {
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear(cx);
        let menus = menus(SYSTEM);
        let dead = menus.items().iter().filter(|item| {
            item.action()
                .is_some_and(|action| !window.is_action_available(action, cx))
        });
        dead.map(|item| item.name().to_string()).collect()
    })
}

#[gpui_kit::test]
async fn only_what_needs_a_text_field_or_a_project_is_off(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).await.unwrap();
    // GPUI disables what nothing handles. Its window always handles Copy.
    let dead = unhandled(cx.windows()[0], cx).unwrap();
    // The start screen has no project either.
    let expected = [
        "Show the folder",
        "Stop trusting this project",
        "Close project",
        "Undo",
        "Redo",
        "Cut",
        "Paste",
        "Select all",
        "Run the game",
        "Stop the game",
        "Build",
        "Stop the build",
    ];
    assert_eq!(dead, expected);
}

struct TextField(Entity<InputState>);

impl Render for TextField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context(WINDOW_CONTEXT).child(Input::new(&self.0))
    }
}

#[gpui_kit::test]
async fn the_edit_items_act_on_a_text_field(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    let opening = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let field = cx.new(|cx| InputState::new(window, cx));
            field.update(cx, |field, cx| field.focus(window, cx));
            cx.new(|_| TextField(field))
        })
    });
    let (window, _) = opening.await.unwrap();
    // This window has no commands for its size, and has all of Edit.
    let dead = unhandled(window, cx).unwrap();
    assert_eq!(
        dead,
        [
            "Show the folder",
            "Stop trusting this project",
            "Close window",
            "Close project",
            "Find a command…",
            "Run the game",
            "Stop the game",
            "Build",
            "Stop the build",
            "Minimise",
            if SYSTEM == OperatingSystem::Mac {
                "Zoom"
            } else {
                "Maximise"
            },
            "Full screen"
        ]
    );
}

#[test]
fn each_system_has_its_menus_in_the_planned_order() {
    let edit = "Undo|Redo|-|Cut|Copy|Paste|-|Select all";
    let view = "Find a command…|-|Larger|Smaller|Normal size|-|As the system|Light|Dark|-|\
                Strong contrast";
    let window = "Minimise|Maximise|Full screen";
    // The projects that were opened before come into "Open recent" when there are any.
    let file = "New project…|Open project…|Projects|-|Show the folder|\
                Stop trusting this project|-|Close window|Close project";
    let others_file = format!("{file}|-|Quit Wrensmith");
    let game = ("Game", "Run the game|Stop the game|-|Build|Stop the build");
    let tools = ("Tools", "Check this computer");
    let mac = [
        (
            "Wrensmith",
            "About Wrensmith|-|Services|-|Hide|Hide others|Show all|-|Quit Wrensmith",
        ),
        ("File", file),
        ("Edit", edit),
        ("View", view),
        game,
        tools,
        ("Window", "Minimise|Zoom|Full screen"),
        ("Help", "Guide|Report a problem…|Website"),
    ];
    let others = [
        ("File", others_file.as_str()),
        ("Edit", edit),
        ("View", view),
        game,
        tools,
        ("Window", window),
        ("Help", "Guide|Report a problem…|Website|-|About Wrensmith"),
    ];
    for system in SYSTEMS {
        let expected: &[(&str, &str)] = if system == OperatingSystem::Mac {
            &mac
        } else {
            &others
        };
        let shown: Vec<_> = texts(menus(system).native())
            .into_iter()
            .map(|(name, items)| (name, items.join("|")))
            .collect();
        let shown: Vec<_> = shown
            .iter()
            .map(|(name, items)| (name.as_str(), items.as_str()))
            .collect();
        assert_eq!(shown, expected, "{system:?}");
    }
}

#[test]
fn no_place_and_no_shortcut_is_used_twice() {
    for system in SYSTEMS {
        let menus = menus(system);
        let places: BTreeSet<_> = menus.items().iter().map(Item::place).collect();
        assert_eq!(places.len(), menus.items().len(), "{system:?}");

        // The keys of a part count only there, but never take those of the whole window.
        let mut seen = BTreeSet::new();
        let mut contexts = BTreeMap::new();
        for shortcut in menus.shortcuts() {
            // The same keys can be written in another order.
            let keys = Keystroke::parse_with_os(shortcut.keys(), system)
                .unwrap()
                .unparse(system);
            let context = shortcut.context();
            assert!(
                seen.insert((context, keys.clone())),
                "{system:?}: {context}: {keys}"
            );
            contexts.entry(keys).or_insert_with(Vec::new).push(context);
        }
        for (keys, contexts) in contexts {
            let whole = contexts.contains(&WINDOW_CONTEXT);
            assert!(!whole || contexts.len() == 1, "{system:?}: {keys}");
        }
    }
}

/// A person can change the keyboard, and the shortcut stays on the letter that its key shows. On a
/// German keyboard that is another place for Z.
#[gpui_kit::test]
fn a_shortcut_follows_the_letters_of_the_keyboard(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let menus = menus(SYSTEM);
        for shortcut in menus.shortcuts() {
            let written = Keystroke::parse_with_os(shortcut.keys(), SYSTEM).unwrap();
            let binding = shortcut.binding(cx).unwrap();
            let [bound] = binding.keystrokes() else {
                panic!("{written:?}");
            };
            assert_eq!(bound.key(), written.key, "it moved to another key");
            assert_eq!(bound.modifiers(), &written.modifiers);
        }
    });
}

#[test]
fn about_stands_first_and_alone_on_macos_and_last_in_help_elsewhere() {
    for system in SYSTEMS {
        let (name, about) = if system == OperatingSystem::Mac {
            ("Wrensmith", 0)
        } else {
            ("Help", usize::MAX)
        };
        let menus = texts(menus(system).native());
        let (_, items) = menus.iter().find(|(menu, _)| menu == name).unwrap();
        let place = about.min(items.len() - 1);
        assert_eq!(items[place], "About Wrensmith", "{system:?}: {items:?}");
        let beside = if place == 0 { 1 } else { place - 1 };
        assert_eq!(items[beside], "-", "{system:?}: {items:?}");
    }
}

#[test]
fn shortcuts_use_the_modifier_of_the_system() {
    for system in SYSTEMS {
        let mac = system == OperatingSystem::Mac;
        let menus = menus(system);
        for shortcut in menus.shortcuts() {
            let stroke = Keystroke::parse_with_os(shortcut.keys(), system).unwrap();
            // Escape and the function keys need no modifier.
            let plain = stroke.key == "escape" || stroke.key == "f11";
            assert_eq!(stroke.modifiers.platform, mac && !plain, "{stroke:?}");
            if !mac {
                assert_eq!(stroke.modifiers.control, !plain, "{stroke:?}");
            }
        }
    }
}

#[test]
fn every_shortcut_of_the_whole_window_belongs_to_an_item() {
    for system in SYSTEMS {
        let menus = menus(system);
        let whole = menus.shortcuts().iter();
        let whole = whole.filter(|shortcut| shortcut.context() == WINDOW_CONTEXT);
        for shortcut in whole {
            let found = menus.items().iter().any(|item| {
                item.action()
                    .is_some_and(|action| action.partial_eq(shortcut.action()))
            });
            assert!(found, "{system:?}: {}", shortcut.keys());
        }
    }
}

/// No menu shows the keys of a part, so the page about the menus is where they are found.
#[test]
fn every_shortcut_of_a_part_stands_in_the_documentation() {
    let page = include_str!("../../../../docs/menus.md");
    let written: BTreeSet<_> = page
        .lines()
        .skip_while(|line| *line != "## Keys of a part")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| {
            let mut cells = line.split('|').skip(1);
            let name = |cell: &str| {
                Some(
                    cell.trim()
                        .strip_prefix('`')?
                        .strip_suffix('`')?
                        .to_lowercase(),
                )
            };
            Some((name(cells.next()?)?, name(cells.next()?)?))
        })
        .collect();
    for system in SYSTEMS {
        let menus = menus(system);
        let of_parts = menus.shortcuts().iter();
        let of_parts: BTreeSet<_> = of_parts
            .filter(|shortcut| shortcut.context() != WINDOW_CONTEXT)
            .map(|shortcut| {
                (
                    shortcut.context().to_lowercase(),
                    shortcut.keys().to_owned(),
                )
            })
            .collect();
        assert_eq!(of_parts, written, "{system:?}");
    }
}

#[gpui_kit::test]
fn every_shortcut_is_bound_and_a_menu_shows_the_keys_of_its_item(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(|cx| {
        let menus = menus(SYSTEM);
        for shortcut in menus.shortcuts() {
            assert!(shortcut.binding(cx).is_some(), "{}", shortcut.keys());
        }
        // Escape closes the About window too, and a menu shows the first keys.
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let first = keymap.bindings_for_action(&CloseWindow).next().unwrap();
        assert_eq!(first.keystrokes()[0].key(), "w");
    });
}

/// A feature that comes later, with its own items.
mod feature {
    use super::{MenuName, Menus, Place, Text, actions};

    actions!(test_feature, [Measure, Hush, Fetch]);

    // A text without a translation shows its key.
    pub(super) fn add_items(menus: &mut Menus) {
        menus.item_with_keys(
            Place(MenuName::Tools, 20, 10),
            Text::new("Measure"),
            Measure,
            "mod-u",
        );
        menus.item(Place(MenuName::Git, 10, 10), Text::new("Fetch"), Fetch);
        // Between two groups that the app has already.
        menus.item(Place(MenuName::Help, 10, 15), Text::new("Hush"), Hush);
    }
}

#[gpui_kit::test]
fn a_feature_adds_its_items_at_a_fixed_place(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(|cx| add(cx, feature::add_items));

    let shown = cx.update(|cx| cx.get_menus()).unwrap();
    let names: Vec<_> = shown.iter().map(|menu| menu.name.to_string()).collect();
    let window = names.iter().position(|name| name == "Window").unwrap();
    assert_eq!(names[window - 2..window], ["Git", "Tools"]);
    cx.update(|cx| {
        let keymap = cx.key_bindings();
        assert_eq!(
            keymap
                .borrow()
                .bindings_for_action(&feature::Measure)
                .count(),
            1
        );
    });

    // The order of adding makes no difference.
    let mut before = Menus::new(SYSTEM);
    feature::add_items(&mut before);
    add_items(&mut before);
    let mut after = menus(SYSTEM);
    feature::add_items(&mut after);
    let help = texts(after.native()).pop().unwrap().1;
    assert!(help.join("|").starts_with("Guide|Hush|Report a problem…"));
    assert_eq!(texts(before.native()), texts(after.native()));
}

/// The bar inside the window is for Windows and Linux.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
async fn a_menu_that_comes_later_appears_in_an_open_window(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;

    let names = |cx: &mut TestAppContext| -> Vec<String> {
        cx.run_until_parked();
        cx.update_window(cx.windows()[0], |_, window, cx| {
            window.render_frame(cx);
            let menus = window.find_all("menu");
            let names = menus.iter().filter_map(|menu| menu.label());
            names.map(ToOwned::to_owned).collect()
        })
        .unwrap()
    };
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).await.unwrap();
    let before = names(cx);
    assert!(before.contains(&"File".to_owned()), "{before:?}");
    assert!(!before.contains(&"Git".to_owned()));
    cx.update(|cx| add(cx, feature::add_items));
    let mut after = names(cx);
    assert!(after.contains(&"Git".to_owned()), "{after:?}");
    after.retain(|name| before.contains(name));
    assert_eq!(after, before, "the others stay as they are");
}
