// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How large the icons in the buttons are.

use super::*;

const LARGE: [&str; 13] = [
    "Show all projects",
    "Undo",
    "Redo",
    "Run the game",
    "Find a command",
    "Settings",
    "Select",
    "Move",
    "Turn",
    "Scale",
    "Fill the window with this panel",
    "Hide Inspector",
    "Hide Assets",
];

/// Beside a word or inside a row.
const SMALL: [&str; 5] = [
    "Close valued.bsn",
    "Let Position be as at the start",
    "Axes of the handles: World",
    "Steps for moving: 0.5 m",
    "New scene…",
];

/// Returns the place of a button and of the icon in it.
fn icon_of(
    name: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let found = look(window, cx, |window| {
        let all = window.elements();
        let mut buttons = all.iter();
        let button =
            buttons.find(|it| it.label() == Some(name) && it.role() == Some(Role::Button))?;
        let button = button.bounds();
        let icons = window.find_all("icon");
        let mut icons = icons.iter().map(ElementSnapshot::bounds);
        Some((button, icons.find(|it| button.contains(&it.center()))?))
    });
    let found = found.flatten();
    found.unwrap_or_else(|| panic!("{name} has no icon of ours"))
}

fn assert_sizes(percent: f32, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let all = LARGE.map(|name| (name, 20.)).into_iter();
    for (name, size) in all.chain(SMALL.map(|name| (name, 16.))) {
        let (button, icon) = icon_of(name, window, cx);
        let wanted = px(size * percent / 100.);
        let is_right = |side: Pixels| (side - wanted).abs() <= px(1.);
        assert!(
            is_right(icon.size.width) && is_right(icon.size.height),
            "{name} at {percent} %: {icon:?}"
        );
        assert!(
            button.contains(&icon.origin) && button.contains(&icon.bottom_right()),
            "{name} at {percent} %: {icon:?} in {button:?}"
        );
    }
}

#[gpui_kit::test]
fn the_icons_in_the_buttons_have_the_sizes_of_the_design(cx: &mut TestAppContext) {
    let (desk, _file, window) = open("valued.bsn", cx);
    cx.simulate_window_resize(window, size(px(2400.), px(1400.)));
    cx.run_until_parked();
    assert_sizes(100., window, cx);
    // At 200% the assets have too little room here for a bar of their own.
    let up = "Go to the folder around this one";
    wait_words(up, cx);
    let (_, icon) = icon_of(up, window, cx);
    assert!((icon.size.width - px(20.)).abs() <= px(1.), "{icon:?}");
    let off = icon_of("Undo", window, cx);
    type_in("Rooms", "7", window, cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(
        icon_of("Undo", window, cx),
        off,
        "the button can be used now"
    );
    size_text(200, &desk, window, cx);
    assert_sizes(200., window, cx);
}
