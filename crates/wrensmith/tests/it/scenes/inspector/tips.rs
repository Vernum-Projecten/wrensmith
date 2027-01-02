// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the code says about a component and its values, and the way to all of it.

use super::remove::{in_menu, right_click, title};
use super::*;

/// The summaries of the component of Bevy, of the one of the game and of a value of it.
const PLACE: &str = "Describe the position of an entity. If the entity has a parent, the position is relative to its \
    parent position.";
const HOUSE: &str = "A house of Village, with a Roof and its own for the people in it. They come when is_open is on, \
    sit at a [table, and go home when the sun goes down behind the hills in the west of the village. Each of them has \
    a bed in one of the rooms, a chair at the long table and a hook for the coat. In the winter they stay for weeks.";
const ROOMS: &str = "How many Rooms it has.";

fn rest_at(at: Point<Pixels>, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.pointer_move(at, None, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
}

fn at_title(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Point<Pixels> {
    let place = title(name, window, cx).bounds();
    Point::new(place.left() + px(20.), place.center().y)
}

/// The words of a tip are the ones that a screen reader says.
#[gpui_kit::test]
fn a_tip_says_the_first_paragraph_without_signs(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open("valued.bsn", cx);
    let rooms = look(window, cx, |window| window.find("value-rooms").bounds());
    let rooms = rooms.unwrap();
    let rooms = Point::new(rooms.left() + px(12.), rooms.center().y);
    for (at, says) in [
        (at_title("Transform", window, cx), PLACE),
        (at_title("House", window, cx), HOUSE),
        (rooms, ROOMS),
    ] {
        let is_there = |cx: &mut TestAppContext| words(window, cx).iter().any(|it| it == says);
        assert!(!is_there(cx), "{says}");
        rest_at(at, window, cx);
        assert!(is_there(cx), "{says}: {:?}", words(window, cx));
    }
    assert_eq!(cx.opened_url(), None);
}

/// The text of the game is longer than a tip gets.
#[test]
fn a_long_tip_stays_small_with_the_largest_text() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let (desk, _file, window) = open("valued.bsn", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    cx.run_until_parked();
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "inspector" }),
        cx,
    );
    wait_id("parts", cx);
    // The one above it takes all of the room.
    let first = at_title("Transform", window, cx);
    click_at(window, first, cx);
    let at = at_title("House", window, cx);
    rest_at(at, window, cx);
    let tip = look(window, cx, |window| window.find("summary").bounds()).unwrap();
    assert!(tip.size.height <= px(500. * 0.45), "{tip:?}");
    assert!(tip.left() >= px(0.) && tip.right() <= px(800.), "{tip:?}");
    assert!(tip.top() >= px(0.) && tip.bottom() <= px(500.), "{tip:?}");
    let has_dots =
        |text: &String| text.ends_with('…') && HOUSE.starts_with(text.trim_end_matches('…'));
    assert!(drawn.take().iter().any(has_dots), "it ends with dots");
    cx.quit();
}

#[gpui_kit::test]
fn the_menu_of_a_component_of_bevy_opens_its_documentation(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open("valued.bsn", cx);
    right_click("House", window, cx);
    let names = |cx: &mut TestAppContext| {
        let items = in_menu(window, cx).into_iter();
        items.map(|(name, _)| name).collect::<Vec<_>>()
    };
    assert_eq!(names(cx), ["Remove"], "nobody knows a page for a game");
    press(window, "escape", cx);
    right_click("Transform", window, cx);
    press(window, "up", cx);
    press(window, "enter", cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://docs.rs/bevy_transform/0.20.1/bevy_transform/?search=Transform")
    );
}
