// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Taking a component off a thing.

use super::*;

/// The title of a component is the button that folds it.
pub(super) fn title(
    name: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> ElementSnapshot {
    let found = look(window, cx, |window| {
        let all = window.elements();
        let mut titles = all.iter();
        titles
            .find(|it| it.label() == Some(name) && it.role() == Some(Role::Button))
            .cloned()
    });
    let found = found.flatten();
    found.unwrap_or_else(|| panic!("no title {name}: {:?}", words(window, cx)))
}

pub(super) fn right_click(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let place = title(name, window, cx).bounds();
    // The words stand at the start of it.
    let at = Point::new(place.left() + px(20.), place.center().y);
    cx.update_window(window, |_, window, cx| {
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Returns the name of what has the focus.
fn focused(window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    let found = look(window, cx, |window| {
        let all = window.elements();
        // NOTE: gpui-base, `Tree`: the test tools do not see its focus, and `focused` ends the test for that.
        let found = all.iter().rfind(|it| it.try_focused() == Ok(Some(true)));
        found.and_then(|it| it.label()).map(ToOwned::to_owned)
    });
    found.flatten().unwrap_or_default()
}

/// Returns the words of the open menu, and whether each can be chosen.
pub(super) fn in_menu(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<(String, bool)> {
    let items = look(window, cx, |window| {
        let items = window.find_all_by_role(Role::MenuItem);
        let items = items.iter().map(|it| {
            let name = it.label().unwrap_or_default().to_owned();
            (name, it.disabled() != Some(true))
        });
        // On Windows and Linux the bar at the top of the window has items too, and they come first.
        items.skip_while(|(name, _)| name != "Remove").collect()
    });
    items.unwrap_or_default()
}

/// What the menu of a component of Bevy has too.
fn documentation() -> (String, bool) {
    ("Open the documentation".to_owned(), true)
}

fn stays(why: &str) -> Vec<(String, bool)> {
    vec![("Remove".to_owned(), false), (why.to_owned(), false)]
}

#[gpui_kit::test]
fn the_menu_of_a_title_takes_the_component_off_in_one_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let places = |cx: &mut TestAppContext| {
        let names = ["Transform", "House", "Mesh and material"];
        names.map(|name| title(name, window, cx).bounds())
    };
    let before = places(cx);
    right_click("House", window, cx);
    assert_eq!(in_menu(window, cx), [("Remove".to_owned(), true)]);
    assert_eq!(places(cx), before);
    press(window, "down", cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(focused(window, cx), "Mesh and material", "the next title");
    let text = save(&file, window, cx);
    assert_eq!(
        text,
        INN.replace(
            "village::House { rooms: 3, height: 2.5, sign: \"Inn\" }\n",
            ""
        )
    );
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), INN);
    click("bar-redo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), text, "redo");
}

/// Every change in the inspector is for the last one.
#[gpui_kit::test]
fn with_several_things_the_menu_says_which_one_loses_it(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open("several.bsn", cx);
    wait_id("several", cx);
    right_click("House", window, cx);
    let only = |words: &str| vec![("Remove".to_owned(), true), (words.to_owned(), false)];
    assert_eq!(in_menu(window, cx), only("Only from Inn"));
}

#[gpui_kit::test]
fn with_several_things_the_menu_also_speaks_of_one_without_a_name(cx: &mut TestAppContext) {
    let text = INN.replace("#Inn\n", "");
    let (_desk, _file, window) = open_with("several.bsn", &text, cx);
    wait_id("several", cx);
    right_click("House", window, cx);
    let only = |words: &str| vec![("Remove".to_owned(), true), (words.to_owned(), false)];
    assert_eq!(in_menu(window, cx), only("Only from the last one selected"));
}

/// The material stands below its mesh, under one title.
#[gpui_kit::test]
fn a_mesh_goes_with_its_material(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    // The focus can be in the component that gets it.
    click_field("Rooms", window, cx);
    right_click("Mesh and material", window, cx);
    press(window, "down", cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    // The file has nothing of what comes behind it, so that can go along.
    assert_eq!(focused(window, cx), "House");
    let text = save(&file, window, cx);
    assert!(
        !text.contains("Mesh3d") && !text.contains("MeshMaterial3d"),
        "{text}"
    );
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), INN);
}

#[gpui_kit::test]
fn a_component_that_has_to_stay_says_why(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    right_click("Transform", window, cx);
    assert_eq!(
        in_menu(window, cx),
        [stays("Mesh and material needs it"), vec![documentation()]].concat()
    );
    press(window, "down", cx);
    press(window, "enter", cx);
    press(window, "escape", cx);
    // A house brings it along.
    right_click("Shown", window, cx);
    assert_eq!(
        in_menu(window, cx),
        [stays("House needs it"), vec![documentation()]].concat()
    );
    press(window, "escape", cx);
    act(window, "scene::LockOrUnlock", cx);
    wait_so("the lock", cx, |cx| {
        right_click("House", window, cx);
        let is_locked = in_menu(window, cx) == stays("Inn is locked");
        press(window, "escape", cx);
        is_locked
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
    wait_without(NOT_SAVED, cx);
}

/// What somebody typed goes to the scene first, and it may not bring the component back.
#[gpui_kit::test]
fn the_keyboard_takes_a_component_off_from_a_field(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Rooms", "7", window, cx);
    act(window, "palette::OpenPalette", cx);
    wait_id("palette", cx);
    cx.update_window(window, |_, window, cx| {
        window.input("remove the component", cx);
    })
    .unwrap();
    wait_words("Remove the component House", cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(focused(window, cx), "Mesh and material", "the next title");
    let text = save(&file, window, cx);
    assert!(!text.contains("House"), "{text}");
    // From the title itself, the keys open its menu.
    press(window, "shift-f10", cx);
    assert_eq!(
        in_menu(window, cx),
        [("Remove".to_owned(), true), documentation()]
    );
}
