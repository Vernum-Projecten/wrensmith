// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menus hold only what works, and every system gets its own shortcuts.

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, ClipboardItem, Context, Entity, InteractiveElement,
    IntoElement, Keystroke, Menu, MenuItem, OperatingSystem, ParentElement, Pixels, Render, Role,
    TestAppContext, VisualTestContext, Window, WindowOptions, actions, div,
};
use wrensmith::menus::{Item, MenuName, Menus, Place, SYSTEM, WINDOW_CONTEXT, add};
use wrensmith::{CloseWindow, MainWindow, Text, add_items};

use crate::person::{MAIN, center, chosen, click_at, new_desk, press, start};
use crate::scenes::open_and_trust;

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
pub(crate) fn unhandled(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> gpui_kit::Result<Vec<String>> {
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

/// The commands that need a scene, from the menu Edit.
const SCENE: &[&str] = &[
    "Select",
    "Move",
    "Turn",
    "Scale",
    "One step on the X axis",
    "One step back on the X axis",
    "One step on the Y axis",
    "One step back on the Y axis",
    "One step on the Z axis",
    "One step back on the Z axis",
    "One step larger on all sides",
    "One step smaller on all sides",
    "Use the axes of the world",
    "Use the axes of the thing",
    "Snap",
    "Move in steps of 0.01 m",
    "Move in steps of 0.1 m",
    "Move in steps of 0.25 m",
    "Move in steps of 0.5 m",
    "Move in steps of 1 m",
    "Move in steps of 2 m",
    "Move in steps of 5 m",
    "Turn in steps of 1°",
    "Turn in steps of 5°",
    "Turn in steps of 15°",
    "Turn in steps of 30°",
    "Turn in steps of 45°",
    "Turn in steps of 90°",
    "Scale in steps of 5%",
    "Scale in steps of 10%",
    "Scale in steps of 25%",
    "Scale in steps of 50%",
    "Find in this scene",
    "Move up in the scene",
    "Move down in the scene",
    "Move into the thing above",
    "Move out of the thing around it",
    "Hide or show",
    "Lock or unlock",
    "Left",
    "Centre",
    "Right",
    "Top",
    "Middle",
    "Bottom",
    "Even gaps",
    "Same turn",
    "Put on the ground",
    "Put this camera where I look",
    "Put this light where I look",
];

/// The commands that need the assets or a scene, from the menu View.
const VIEW: &[&str] = &[
    "Go to the folder from before",
    "Go on to the folder after it",
    "Go to the folder around this one",
    "Look in perspective",
    "Look from the top",
    "Look from the bottom",
    "Look from the front",
    "Look from the back",
    "Look from the right",
    "Look from the left",
    "Lit",
    "Unlit",
    "Wireframe",
    "Grid",
    "Lights",
    "Cameras",
    "Empty things",
    "Sky",
    "What the camera sees",
    "Look through this camera",
    "Back to my view",
    "Fly at 0.5 m/s",
    "Fly at 1 m/s",
    "Fly at 2 m/s",
    "Fly at 4 m/s",
    "Fly at 8 m/s",
    "Fly at 16 m/s",
    "Fly at 32 m/s",
    "Focus on the selection",
    "Turn the view left",
    "Turn the view right",
    "Turn the view up",
    "Turn the view down",
    "Slide the view left",
    "Slide the view right",
    "Slide the view up",
    "Slide the view down",
    "Zoom in",
    "Zoom out",
];

#[gpui_kit::test]
async fn only_what_needs_a_text_field_or_a_project_is_off(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(MainWindow::open).await.unwrap();
    // GPUI disables what nothing handles. Its window always handles Copy.
    let dead = unhandled(cx.windows()[0], cx).unwrap();
    // The start screen has no project either.
    let expected = [
        &[
            "New scene…",
            "Save",
            "Save all",
            "Show the folder",
            "Stop trusting this project",
            "Close project",
            "Undo",
            "Redo",
            "Cut",
            "Paste",
            "Duplicate",
            "Group",
            "Ungroup",
            "Rename",
            "Delete",
            "Remove a component",
            "Select all",
        ][..],
        SCENE,
        &["Add something…", "Add component…"][..],
        VIEW,
        &[
            "Run the game",
            "Stop the game",
            "Build",
            "Stop the build",
            "Use the newer library…",
            "Go back to the older library",
        ][..],
    ]
    .concat();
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
            &[
                "New scene…",
                "Save",
                "Save all",
                "Show the folder",
                "Stop trusting this project",
                "Close window",
                "Close project",
                "Duplicate",
                "Group",
                "Ungroup",
                "Rename",
                "Delete",
                "Remove a component",
            ][..],
            SCENE,
            &["Add something…", "Add component…", "Find a command…",][..],
            VIEW,
            &[
                "Run the game",
                "Stop the game",
                "Build",
                "Stop the build",
                "Use the newer library…",
                "Go back to the older library",
                "Minimise",
                if SYSTEM == OperatingSystem::Mac {
                    "Zoom"
                } else {
                    "Maximise"
                },
                "Full screen"
            ][..]
        ]
        .concat()
    );
}

#[test]
fn a_menu_inside_a_menu_keeps_the_lines_between_its_groups() {
    let menus = menus(OperatingSystem::Linux).native().into_iter();
    let items = menus.flat_map(|menu| menu.items);
    let inside = items.filter_map(|item| match item {
        MenuItem::Submenu(menu) if menu.name == "Line up" => Some(menu),
        _ => None,
    });
    let inside = texts(inside.collect()).pop().unwrap().1;
    assert_eq!(
        inside.join("|"),
        "Left|Centre|Right|-|Top|Middle|Bottom|-|Even gaps|Same turn"
    );
}

#[test]
fn each_system_has_its_menus_in_the_planned_order() {
    let edit = "Undo|Redo|-|Cut|Copy|Paste|-|Duplicate|Group|Ungroup|Rename|Delete|-|Select all|-|Select|Move|Turn|Scale|-|Use the axes of the world|Use the axes of the thing|-|Snap|Steps|-|Line up|Put on the ground|Put this camera where I look|Put this light where I look";
    let others_edit = "Undo|Redo|-|Cut|Copy|Paste|-|Duplicate|Group|Ungroup|Rename|Delete|-|Select all|-|Select|Move|Turn|Scale|-|Use the axes of the world|Use the axes of the thing|-|Snap|Steps|-|Line up|Put on the ground|Put this camera where I look|Put this light where I look|-|Settings…";
    let view = "Find a command…|-|Side of the view|-|Lit|Unlit|Wireframe|-|Grid|Lights|Cameras|Empty things|Sky|What the camera sees|-|Look through this camera|Back to my view|-|Speed of the camera|-|Focus on the selection|-|Larger|Smaller|Normal size|-|As the system|Light|Dark|-|\
                Strong contrast";
    let window = "Minimise|Maximise|Full screen|-|Background work";
    // The projects that were opened before come into "Open recent" when there are any.
    let file = "New project…|Open project…|Projects|-|New scene…|Save|Save all|-|Show the folder|\
                Stop trusting this project|-|Close window|Close project";
    let others_file = format!("{file}|-|Quit Wrensmith");
    let game = (
        "Game",
        "Run the game|Stop the game|-|Build|Stop the build|-|\
         Use the newer library…|Go back to the older library",
    );
    let tools = ("Tools", "Check this computer");
    let mac = [
        (
            "Wrensmith",
            "About Wrensmith|-|Check for updates…|Settings…|-|Services|-|Hide|Hide others|Show all|-|Quit Wrensmith",
        ),
        ("File", file),
        ("Edit", edit),
        ("Add", "Add something…|Add component…"),
        ("View", view),
        game,
        tools,
        ("Window", "Minimise|Zoom|Full screen|-|Background work"),
        (
            "Help",
            "Guide|Your first scene|Shortcuts|Report a problem…|Website",
        ),
    ];
    let others = [
        ("File", others_file.as_str()),
        ("Edit", others_edit),
        ("Add", "Add something…|Add component…"),
        ("View", view),
        game,
        tools,
        ("Window", window),
        (
            "Help",
            "Guide|Your first scene|Shortcuts|Report a problem…|Website|-|Check for updates…|About Wrensmith",
        ),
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
        // On the others, the check for a new version is in the same part.
        let beside = if place == 0 {
            items[1].as_str()
        } else {
            assert_eq!(items[place - 1], "Check for updates…");
            items[place - 2].as_str()
        };
        assert_eq!(beside, "-", "{system:?}: {items:?}");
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
            let plain = matches!(stroke.key.as_str(), "escape" | "f5" | "f8" | "f11");
            // In a part, a key can stand for itself or go with Shift.
            let has_one = stroke.modifiers.control || stroke.modifiers.platform;
            if shortcut.context() != WINDOW_CONTEXT && !has_one {
                continue;
            }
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

#[gpui_kit::test]
fn help_opens_the_page_about_the_first_scene(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    cx.update(|cx| {
        let open = cx.build_action("wrensmith::OpenFirstScene", None).unwrap();
        cx.dispatch_action(&*open);
    });
    cx.run_until_parked();
    let page = "https://wrensmith.eu/docs/guide/first-scene.html";
    assert_eq!(cx.opened_url().as_deref(), Some(page));
    let pages = include_str!("../../../../docs/SUMMARY.md");
    assert!(pages.contains("(guide/first-scene.md)"));
}

/// No menu shows the keys of a part, so the page about the menus is where they are found.
#[test]
fn every_shortcut_of_a_part_stands_in_the_documentation() {
    let page = include_str!("../../../../docs/menus.md");
    // A row without the name of a system counts for all three.
    let written = |system| -> BTreeSet<(String, String)> {
        let other = if system == OperatingSystem::Mac {
            "On Windows and Linux:"
        } else {
            "On macOS:"
        };
        page.lines()
            .skip_while(|line| *line != "## Keys of a part")
            .skip(1)
            .take_while(|line| !line.starts_with("## "))
            .filter(|line| !line.contains(other))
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
            .collect()
    };
    for system in SYSTEMS {
        let menus = menus(system);
        let of_parts = menus.shortcuts().iter();
        let of_parts: BTreeSet<_> = of_parts
            .filter(|shortcut| shortcut.context() != WINDOW_CONTEXT)
            .map(|shortcut| {
                let modifier = if system == OperatingSystem::Mac {
                    "cmd-"
                } else {
                    "ctrl-"
                };
                let keys = shortcut.keys().replace(modifier, "mod-");
                (shortcut.context().to_lowercase(), keys)
            })
            .collect();
        assert_eq!(of_parts, written(system), "{system:?}");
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
    assert!(
        help.join("|")
            .starts_with("Guide|Your first scene|Shortcuts|Hush|Report a problem…")
    );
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

/// Runs an item of the menu, or the keys that it shows.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn edit(name: &str, with_keys: bool, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear(cx);
        let menus = menus(SYSTEM);
        let item = menus.items().iter().find(|item| item.name() == name);
        let action = item.unwrap().action().unwrap();
        if with_keys {
            let mut shortcuts = menus.shortcuts().iter();
            let shortcut = shortcuts.find(|it| it.action().partial_eq(action));
            let keys = shortcut.unwrap().binding(cx).unwrap();
            for keystroke in keys.keystrokes() {
                window.dispatch_keystroke(keystroke.inner().clone(), cx);
            }
        } else {
            window.dispatch_action(action.boxed_clone(), cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn text_goes_to_the_clipboard_and_back(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    for with_keys in [false, true] {
        let opening = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                let field = cx.new(|cx| InputState::new(window, cx));
                field.update(cx, |field, cx| field.focus(window, cx));
                cx.new(|_| TextField(field))
            })
        });
        let (window, view) = opening.await.unwrap();
        let holds = |cx: &mut TestAppContext| cx.read(|cx| view.read(cx).0.read(cx).value());
        let copied = |cx: &mut TestAppContext| cx.read_from_clipboard().and_then(|it| it.text());
        VisualTestContext::from_window(window, cx).simulate_input("wren");
        assert_eq!(holds(cx), "wren");
        for (name, text, clipboard) in [
            ("Select all", "wren", ""),
            ("Copy", "wren", "wren"),
            ("Cut", "", "wren"),
            ("Paste", "wren", "wren"),
            ("Paste", "wrenwren", "wren"),
            ("Undo", "wren", "wren"),
            ("Redo", "wrenwren", "wren"),
        ] {
            if name == "Select all" {
                cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
            }
            edit(name, with_keys, window, cx);
            assert_eq!(holds(cx), text, "{name}, keys: {with_keys}");
            assert_eq!(copied(cx).unwrap_or_default(), clipboard, "{name}");
        }
    }
}

/// The mouse and the arrow keys choose the same item, and it looks the same.
#[gpui_kit::test]
fn an_item_looks_the_same_with_the_mouse_and_with_the_keys(cx: &mut TestAppContext) {
    fn point_at(row: Bounds<Pixels>, window: AnyWindowHandle, cx: &mut TestAppContext) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.pointer_move(row.center(), None, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    click_at(window, center("cog", window, cx), cx);
    press(window, "down", cx);
    let first = chosen(Role::MenuItem, window, cx).unwrap();
    press(window, "down", cx);
    let second = chosen(Role::MenuItem, window, cx).unwrap();
    assert_ne!(first, second);
    for row in [first, second] {
        point_at(row.1, window, cx);
        assert_eq!(chosen(Role::MenuItem, window, cx), Some(row));
    }
}

/// Walks through the bar as somebody does who has no mouse. macOS has a bar of its own, with keys of its own.
#[cfg(not(target_os = "macos"))]
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper of a test may fail the test"
)]
mod bar {
    use gpui_kit::test::TestQueryExt;
    use gpui_kit::{AnyWindowHandle, OwnedMenuItem, Role, TestAppContext};

    use crate::person::*;

    /// An item as the open menus show it.
    struct Shown {
        name: String,
        is_grey: bool,
        is_chosen: bool,
        /// A menu inside another one is deeper.
        depth: usize,
    }

    fn shown(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<Shown> {
        look(window, cx, |window| {
            let rows = window.find_all_by_role(Role::MenuItem).into_iter();
            // The names in the bar itself have the same role, and nobody can choose one of them this way.
            rows.filter_map(|row| {
                Some(Shown {
                    name: row.label()?.to_owned(),
                    is_grey: row.disabled() == Some(true),
                    is_chosen: row.selected()?,
                    depth: row.path().len(),
                })
            })
            .collect()
        })
        .unwrap()
    }

    /// The one in the innermost menu that is open.
    fn chosen(window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<String> {
        let rows = shown(window, cx).into_iter().filter(|row| row.is_chosen);
        rows.max_by_key(|row| row.depth).map(|row| row.name)
    }

    /// Goes down until the first item comes again.
    fn walk(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        loop {
            let name = chosen(window, cx).unwrap();
            if seen.first() == Some(&name) {
                return seen;
            }
            assert!(seen.len() < 60, "{seen:?}");
            seen.push(name);
            press(window, "down", cx);
        }
    }

    /// Shows a project, where most commands can do something.
    fn open_a_game(cx: &mut TestAppContext) -> (crate::desk::Desk, AnyWindowHandle) {
        let desk = new_desk();
        let folder = desk.game("herd", MAIN).unwrap();
        start(&desk, cx);
        open_folder(&folder, cx);
        click("trust", cx);
        let window = wait_work("The game is built", cx);
        (desk, window)
    }

    /// Walks through the open menu and through each one inside it. Returns how many items the keys reached.
    fn reaches_all(
        items: &[OwnedMenuItem],
        window: AnyWindowHandle,
        cx: &mut TestAppContext,
    ) -> usize {
        let before = shown(window, cx);
        let mut wanted = before.iter().filter(|row| !row.is_grey);
        let mut reached = 0;
        // Nothing in the menu can do something, such as in Add without a scene. Then the keys choose nothing.
        let seen = if before.iter().all(|row| row.is_grey) {
            assert_eq!(chosen(window, cx), None);
            Vec::new()
        } else {
            walk(window, cx)
        };
        assert!(
            seen.iter().eq(wanted.by_ref().map(|row| &row.name)),
            "{seen:?}"
        );
        for item in items {
            let OwnedMenuItem::Submenu(inside) = item else {
                continue;
            };
            if !seen.contains(&inside.name.to_string()) {
                continue;
            }
            while chosen(window, cx).as_deref() != Some(&*inside.name) {
                press(window, "down", cx);
            }
            press(window, "right", cx);
            let depth = before.iter().map(|row| row.depth).max().unwrap();
            let rows = shown(window, cx).into_iter();
            let rows: Vec<_> = rows.filter(|row| row.depth > depth).collect();
            // The lines between groups are no rows.
            let items = inside.items.iter();
            let items = items.filter(|item| !matches!(item, OwnedMenuItem::Separator));
            assert_eq!(rows.len(), items.count(), "{}", inside.name);
            let enabled = rows.iter().filter(|row| !row.is_grey).count();
            let first = chosen(window, cx).unwrap();
            // All of it is grey, such as the steps of the handles without a scene. Then the keys choose nothing in it.
            if enabled == 0 {
                assert_eq!(first, *inside.name);
                press(window, "left", cx);
                assert_eq!(chosen(window, cx).as_deref(), Some(&*inside.name));
                continue;
            }
            assert_ne!(first, *inside.name, "the keyboard is inside it");
            let seen = walk(window, cx);
            assert_eq!(seen.len(), enabled, "{}: {seen:?}", inside.name);
            reached += seen.len();
            press(window, "left", cx);
        }
        reached + seen.len()
    }

    #[gpui_kit::test]
    fn the_keys_reach_every_item_that_does_something(cx: &mut TestAppContext) {
        let (_desk, window) = open_a_game(cx);
        let menus = cx.update(|cx| cx.get_menus()).unwrap();
        let mut reached = 0;
        for (place, menu) in menus.iter().enumerate() {
            press(window, "f10", cx);
            for _ in 0..place {
                press(window, "right", cx);
            }
            press(window, "down", cx);
            if chosen(window, cx).is_none() {
                press(window, "down", cx);
            }
            let is_item = |item: &&OwnedMenuItem| {
                matches!(
                    item,
                    OwnedMenuItem::Action { .. } | OwnedMenuItem::Submenu(_)
                )
            };
            let items = menu.items.iter().filter(is_item).count();
            assert_eq!(shown(window, cx).len(), items, "{}", menu.name);
            reached += reaches_all(&menu.items, window, cx);
            press(window, "escape", cx);
            if !shown(window, cx).is_empty() {
                press(window, "escape", cx);
            }
            assert!(shown(window, cx).is_empty(), "{}", menu.name);
        }
        assert!(reached > 25, "{reached}");
        cx.quit();
    }

    /// Chooses an item with the keys alone.
    fn choose(menu: &str, item: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
        let menus = cx.update(|cx| cx.get_menus()).unwrap();
        let place = menus.iter().position(|it| it.name == menu).unwrap();
        press(window, "f10", cx);
        for _ in 0..place {
            press(window, "right", cx);
        }
        press(window, "down", cx);
        for _ in 0..60 {
            if chosen(window, cx).as_deref() == Some(item) {
                press(window, "enter", cx);
                return;
            }
            press(window, "down", cx);
        }
        panic!("{item} is not in {menu}");
    }

    #[gpui_kit::test]
    fn an_edit_item_of_the_bar_acts_on_the_text_that_had_the_keyboard(cx: &mut TestAppContext) {
        let desk = new_desk();
        let folders = ["wren", "owl"].map(|name| desk.real_game(name, "0.20.1").unwrap());
        remember(&desk, &folders);
        start(&desk, cx);
        let home = wait_words("wren, ", cx);
        cx.simulate_keystrokes(home, "w r e n");
        let has_owl =
            |cx: &mut TestAppContext| words(home, cx).iter().any(|it| it.starts_with("owl, "));
        wait_so("one project", cx, |cx| !has_owl(cx));
        choose("Edit", "Select all", home, cx);
        choose("Edit", "Cut", home, cx);
        wait_so("both projects", cx, has_owl);
        let cut = cx.read_from_clipboard().and_then(|it| it.text());
        assert_eq!(cut.as_deref(), Some("wren"));
        choose("Edit", "Undo", home, cx);
        wait_so("one project again", cx, |cx| !has_owl(cx));
    }
}
