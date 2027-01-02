// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Choices with values of their own, and values that can be missing.

use std::fs;

use gpui_kit::{InputEvent, ScrollDelta, ScrollEvent, TestAppContext, point, size};

use super::*;

const GARDEN: &str = "#Inn
village::Garden { pond: Some(village::Pond { fish: 3, is_deep: false }), gate: village::Gate::Wooden { width: 1.5 } }
village::Soil::Deep(2.0, 1.0)
village::Weather::Rain(0.5)
";

/// The values of a choice stand below it, and a switch is beside a value that can be missing.
#[gpui_kit::test]
fn a_choice_and_a_missing_value_bring_their_own_values(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("garden.bsn", GARDEN, cx);
    let before = fs::read_to_string(&file).unwrap();
    for (field, typed, part) in [
        ("Width", "2", "gate: village::Gate::Wooden { width: 2.0 }"),
        (
            "Opens",
            "0.25",
            "opens: core::time::Duration { secs: 0, nanos: 250000000 }",
        ),
        ("Seen To", "9", "seen: 2.0..9.0"),
        ("Fish", "4", "fish: 4"),
    ] {
        type_in(field, typed, window, cx);
        press(window, "enter", cx);
        holds_one_step(&file, &before, part, window, cx);
    }
    for (field, part) in [
        ("Fence has a value", "fence: Some(0.0)"),
        ("Pond has a value", "pond: None"),
    ] {
        click_field(field, window, cx);
        holds_one_step(&file, &before, part, window, cx);
    }
    for (field, part) in [
        ("Gate", "gate: village::Gate::Open"),
        ("Kind", "village::Weather::Dry"),
    ] {
        click_field(field, window, cx);
        press(window, "up", cx);
        press(window, "enter", cx);
        holds_one_step(&file, &before, part, window, cx);
    }
}

/// Without a name, a value that the file leaves out is none at all, and the whole component goes with it.
#[gpui_kit::test]
fn a_value_of_a_choice_goes_back_to_what_it_starts_with(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("garden.bsn", GARDEN, cx);
    let before = fs::read_to_string(&file).unwrap();
    click_field("Let Value 1 be as at the start", window, cx);
    holds_one_step(&file, &before, "village::Soil::Deep(0.5, 1.0)", window, cx);
    click("bar-redo", cx);
    wait_words(&not_saved(&file), cx);
    assert!(save(&file, window, cx).contains("village::Soil::Deep(0.5, 1.0)"));
}

/// The scene did not come back with the first end when the second one goes.
#[gpui_kit::test]
fn both_ends_of_a_range_stay_as_typed(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("garden.bsn", GARDEN, cx);
    click_field("Seen From", window, cx);
    cx.update_window(window, |_, window, cx| {
        for (number, key) in [("3", "tab"), ("9", "enter")] {
            window.press(keys("cmd-a", "ctrl-a"), cx);
            window.input(number, cx);
            window.press(key, cx);
            window.render_frame(cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
    wait_words(&not_saved(&file), cx);
    let text = save(&file, window, cx);
    assert!(text.contains("seen: 3.0..9.0"), "{text}");
}

/// The row of the switch changes with it, and the next press has to reach the same switch.
#[gpui_kit::test]
fn the_switch_of_a_missing_value_keeps_the_keyboard(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("garden.bsn", GARDEN, cx);
    let has_field = |is: bool, cx: &mut TestAppContext| {
        wait_so(&format!("the field of the fence: {is}"), cx, move |cx| {
            let all = look(window, cx, |window| {
                let all = window.elements();
                all.iter().any(|it| it.label() == Some("Fence"))
            });
            all == Some(is)
        });
    };
    click_field("Fence has a value", window, cx);
    has_field(true, cx);
    for is in [false, true] {
        press(window, "space", cx);
        has_field(is, cx);
    }
    assert!(save(&file, window, cx).contains("fence: Some(0.0)"));
}

/// The field comes in the row of "Not set", and the switch stays where the pointer is.
#[gpui_kit::test]
fn a_value_that_comes_moves_nothing(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open_with("garden.bsn", GARDEN, cx);
    let corners = |cx: &mut TestAppContext| {
        let all = places(window, cx).into_iter();
        // The name of a changed value is bold, and so a little wider.
        let all = all.map(|(name, place)| (name, place.origin));
        let all = all.filter(|(name, _)| name != "Not set" && !name.starts_with("Close "));
        all.collect::<Vec<_>>()
    };
    let before = corners(cx);
    assert!(before.iter().any(|(name, _)| name == "Fence has a value"));
    click_field("Fence has a value", window, cx);
    wait_without("Not set", cx);
    let now = corners(cx);
    let moved: Vec<_> = before.iter().filter(|it| !now.contains(it)).collect();
    assert!(moved.is_empty(), "{moved:?}");
}

#[gpui_kit::test]
fn every_kind_of_field_works_in_the_smallest_window(cx: &mut TestAppContext) {
    // The tab has no room for these words there, and the bar at the side says them too.
    const CHANGED: &str = "Scene, not saved yet";
    cx.set_global(Menus::new(OperatingSystem::Linux));
    let (desk, file, window) = open_with("garden.bsn", GARDEN, cx);
    act(window, "panel::ToggleLeftSide", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    for _ in 0..3 {
        step(cx);
    }
    for (field, typed, part) in [
        ("Width", "2", "width: 2.0"),
        ("Opens", "0.25", "nanos: 250000000"),
        ("Seen From", "1", "seen: 1.0..8.0"),
        ("Seen To", "9", "seen: 2.0..9.0"),
    ] {
        bring_into_sight(field, window, cx);
        let before = places(window, cx);
        type_in(field, typed, window, cx);
        assert_eq!(value(field, window, cx), typed);
        let mut moved = places(window, cx);
        moved.retain(|it| !before.contains(it) && !it.0.starts_with("Close "));
        assert_eq!(moved, [], "{field}");
        press(window, "enter", cx);
        wait_words(CHANGED, cx);
        act(window, "scene::Save", cx);
        wait_without(CHANGED, cx);
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains(part), "{part}: {text}");
    }
    bring_into_sight("Gate", window, cx);
    click_field("Gate", window, cx);
    press(window, "up", cx);
    press(window, "enter", cx);
    wait_words(CHANGED, cx);
    act(window, "scene::Save", cx);
    wait_without(CHANGED, cx);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("gate: village::Gate::Open"), "{text}");
}

/// Without a mouse, a menu opens where its field is, so the field comes into sight first.
#[gpui_kit::test]
fn the_keyboard_reaches_every_choice_in_the_smallest_window(cx: &mut TestAppContext) {
    cx.set_global(Menus::new(OperatingSystem::Linux));
    let (desk, _file, window) = open_with("garden.bsn", GARDEN, cx);
    act(window, "panel::ToggleLeftSide", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    for _ in 0..3 {
        step(cx);
    }
    let in_sight = |label: &str, cx: &mut TestAppContext| {
        look(window, cx, |window| {
            let height = window.viewport_size().height;
            let all = window.elements();
            let found = all.iter().rfind(|it| it.label() == Some(label));
            found.is_some_and(|it| it.visible() && it.bounds().bottom() <= height)
        })
    };
    assert_eq!(in_sight("Gate", cx), Some(false));
    click_field("Name of the thing", window, cx);
    for _ in 0..30 {
        let has_focus = look(window, cx, |window| {
            let all = window.elements();
            let mut gates = all.iter().filter(|it| it.label() == Some("Gate"));
            gates.any(|it| it.focused() == Some(true))
        });
        if has_focus == Some(true) {
            break;
        }
        press(window, "tab", cx);
    }
    assert_eq!(in_sight("Gate", cx), Some(true));
    press(window, "enter", cx);
    for choice in ["Open", "Wooden"] {
        assert_eq!(in_sight(choice, cx), Some(true), "{choice}");
    }
}

/// The arrows and the name for a screen reader come from GPUI Kit, and the frame around them is ours.
#[gpui_kit::test]
fn a_number_has_its_keys_and_its_name(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open_with("garden.bsn", GARDEN, cx);
    let names = look(window, cx, |window| {
        let all = window.find_all_by_role(Role::SpinButton);
        let names = all
            .iter()
            .filter_map(|it| it.label().map(ToOwned::to_owned));
        names.collect::<Vec<_>>()
    });
    let names = names.unwrap();
    for name in ["Width", "Opens", "Seen From", "Seen To"] {
        assert!(names.iter().any(|it| it == name), "{name}: {names:?}");
    }
    click_field("Width", window, cx);
    for (key, number) in [
        ("up", "2.5"),
        ("down", "1.5"),
        ("pageup", "11.5"),
        ("pagedown", "1.5"),
    ] {
        press(window, key, cx);
        assert_eq!(value("Width", window, cx), number, "{key}");
    }
}

/// Turns the wheel until a field stands in the middle of the panel.
fn bring_into_sight(field: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_id("parts", cx);
    let (panel, at) = look(window, cx, |window| {
        let field = window.find_by_label(field).bounds();
        (window.find("parts").bounds(), field)
    })
    .unwrap();
    let wheel = ScrollEvent {
        position: panel.center(),
        delta: ScrollDelta::Pixels(point(px(0.), panel.center().y - at.center().y)),
        ..ScrollEvent::default()
    };
    cx.update_window(window, |_, window, cx| {
        window.dispatch_event(wheel.to_platform_input(), cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
}
