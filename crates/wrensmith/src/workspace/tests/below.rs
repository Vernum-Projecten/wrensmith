// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the bottom stands below, and that each side works as before in every place.

use gpui_kit::base::LayoutDirection;

use super::*;

/// The panel in front at the left, in the middle, at the bottom and at the right.
const FRONTS: [&str; 4] = ["Add", "Game", "File", "Edit"];

fn put(place: BottomPlace, window: AnyWindowHandle, cx: &mut TestAppContext) {
    run(place.action(), window, cx);
}

fn run(action: Box<dyn Action>, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| window.dispatch_action(action, cx))
        .unwrap();
    cx.run_until_parked();
}

fn is_near(one: Pixels, other: Pixels) -> bool {
    (one - other).abs() <= px(1.5)
}

/// Checks that the bottom goes on below the right panels, and only below them.
fn assert_below(place: BottomPlace, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let all = places(window, cx);
    let [left, middle, bottom, right] = FRONTS.map(|name| all[name]);
    let room = cx.read(workspace_bounds);
    assert!(is_near(bottom.bottom(), room.bottom()), "{all:?}");
    assert!(middle.bottom() <= bottom.top() + px(1.), "{all:?}");
    for (side, panel) in [(Side::Left, left), (Side::Right, right)] {
        let (is_below, center) = (place.is_below(side), panel.center().x);
        let goes_on = bottom.left() <= center && center <= bottom.right();
        assert_eq!(goes_on, is_below, "{place:?}, {side:?}: {all:?}");
        let is_full = is_near(panel.bottom(), room.bottom());
        assert_eq!(is_full, !is_below, "{place:?}, {side:?}: {all:?}");
    }
    let size = cx.update_window(window, |_, window, _| window.viewport_size());
    let size = size.unwrap();
    assert_no_overlap(&all, size.width.into(), size.height.into());
}

#[gpui_kit::test]
fn the_person_chooses_what_the_bottom_stands_below(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for direction in [LayoutDirection::Ltr, LayoutDirection::Rtl] {
        cx.update(|cx| {
            direction.set_global(cx);
            cx.refresh_windows();
        });
        act(window, Reset, cx);
        assert_below(BottomPlace::LeftAndMiddle, window, cx);
        for place in BottomPlace::ALL {
            put(place, window, cx);
            assert_below(place, window, cx);
            let checked = BottomPlace::ALL.map(|it| state(&*it.action(), cx).checked);
            assert_eq!(checked, BottomPlace::ALL.map(|it| it == place));
        }
    }
}

/// Each side moves with the mouse and the keys, hides and comes back, and a panel goes to it.
#[gpui_kit::test]
fn every_side_works_in_every_place_of_the_bottom(cx: &mut TestAppContext) {
    for direction in [LayoutDirection::Ltr, LayoutDirection::Rtl] {
        for place in BottomPlace::ALL {
            let around = tempfile::tempdir().unwrap();
            let mut cx = cx.new_app();
            let window = start(around.path(), &mut cx);
            resize_window(window, 1440., 900., &mut cx);
            cx.update(|cx| {
                direction.set_global(cx);
                cx.refresh_windows();
            });
            put(place, window, &mut cx);
            every_side_works(place, direction.is_rtl(), window, &mut cx);
            cx.quit();
        }
    }
}

fn every_side_works(
    place: BottomPlace,
    is_rtl: bool,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    // The mouse makes each side 40 pixels larger.
    let inward = if is_rtl { px(-40.) } else { px(40.) };
    for (name, side, by) in [
        ("Add", Side::Left, point(inward, px(0.))),
        ("Edit", Side::Right, point(-inward, px(0.))),
        ("File", Side::Bottom, point(px(0.), px(-40.))),
    ] {
        let (panel, before) = (places(window, cx)[name], width(side, cx).unwrap());
        let center = panel.center();
        let from = match side {
            Side::Bottom => point(
                center.x,
                cx.read(workspace_bounds).bottom() - before + px(0.5),
            ),
            _ if by.x > px(0.) => point(panel.right() - px(0.5), center.y),
            _ => point(panel.left() + px(0.5), center.y),
        };
        drag(window, from, from + by, cx);
        let after = width(side, cx).unwrap();
        assert!(
            is_near(after, before + px(40.)),
            "{place:?} {name}: {after:?}"
        );
    }
    assert_below(place, window, cx);
    for (panel, side) in [
        ("scene", Side::Left),
        ("inspector", Side::Right),
        ("assets", Side::Bottom),
    ] {
        go_to(panel, window, cx);
        let before = width(side, cx).unwrap();
        if side == Side::Bottom {
            act(window, panels::Taller, cx);
        } else {
            act(window, panels::Wider, cx);
        }
        let after = Some(before + px(32.));
        assert_eq!(width(side, cx), after, "{place:?} {panel}");
        for (size, is_there) in [(None, false), (after, true)] {
            run(side.toggle().unwrap(), window, cx);
            assert_eq!(width(side, cx), size, "{place:?} {panel}");
            assert_eq!(on_screen(cx).contains(&panel), is_there);
        }
    }
    assert_below(place, window, cx);
    for to in [Side::Left, Side::Bottom, Side::Right] {
        go_to("console", window, cx);
        match to {
            Side::Left => act(window, panels::MoveLeft, cx),
            Side::Right => act(window, panels::MoveRight, cx),
            _ => act(window, panels::MoveDown, cx),
        }
        assert_eq!(side("console", cx), Some(to), "{place:?}");
        assert!(on_screen(cx).contains(&"console"));
    }
}

/// The place belongs to the layout: it comes back after a restart, in a layout with a name, and goes with a reset.
#[gpui_kit::test]
fn the_place_of_the_bottom_stays_with_the_layout(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    put(BottomPlace::Everything, window, cx);
    save_as_mine(window, cx);
    act(window, Reset, cx);
    assert_below(BottomPlace::LeftAndMiddle, window, cx);
    act(window, named("Mine"), cx);
    assert_below(BottomPlace::Everything, window, cx);
    wait(cx);
    cx.quit();
    let mut cx = cx.new_app();
    let window = start(around.path(), &mut cx);
    resize_window(window, 1440., 900., &mut cx);
    assert_below(BottomPlace::Everything, window, &mut cx);
}

/// A layout without the place, as somebody saved it before there was a choice, and one with a place that we do not know.
#[gpui_kit::test]
fn a_layout_without_a_place_that_we_know_keeps_every_panel(cx: &mut TestAppContext) {
    for place in ["", r#","bottom_place":"above""#] {
        let around = tempfile::tempdir().unwrap();
        let mut first = cx.new_app();
        let window = start(around.path(), &mut first);
        resize_window(window, 1440., 900., &mut first);
        act(window, toggle("agent"), &mut first);
        act(window, panels::MoveLeft, &mut first);
        act(window, CloseWindow, &mut first);
        first.quit();
        let file = layout_file(around.path());
        let text = fs::read_to_string(&file).unwrap();
        let other = text.replace(r#","bottom_place":"left_and_middle""#, place);
        assert_ne!(other, text, "{text}");
        fs::write(&file, other).unwrap();
        let mut second = cx.new_app();
        start(around.path(), &mut second);
        assert_eq!(side("agent", &second), Some(Side::Left), "{place}");
        let usual = &*BottomPlace::LeftAndMiddle.action();
        assert!(state(usual, &second).checked, "{place}");
        second.quit();
    }
}

/// A panel that fills the window goes back, so that the person sees what they chose.
#[gpui_kit::test]
fn a_panel_that_fills_the_window_goes_back_for_another_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    go_to("view", window, cx);
    act(window, panels::FillWindow, cx);
    assert_eq!(on_screen(cx).len(), 1);
    put(BottomPlace::Everything, window, cx);
    assert_below(BottomPlace::Everything, window, cx);
}

/// The smallest window with the largest text, and everything that the person opens.
#[gpui_kit::test]
fn every_place_fits_in_the_smallest_window_with_large_text(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let look = Look {
        size: InterfaceSize::new(200),
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    resize_window(window, 800., 500., cx);
    if width(Side::Bottom, cx).is_none() {
        act(window, panels::ToggleBottom, cx);
    }
    for side in [Side::Left, Side::Right] {
        if width(side, cx).is_none() {
            run(side.toggle().unwrap(), window, cx);
        }
        for place in BottomPlace::ALL {
            put(place, window, cx);
            let all = places(window, cx);
            assert_no_overlap(&all, 800., 500.);
            assert!(all.contains_key("Game"), "{place:?}: {all:?}");
            assert!(all.contains_key("File"), "{place:?}: {all:?}");
            assert!(width(side, cx).is_some(), "{place:?}");
        }
    }
}
