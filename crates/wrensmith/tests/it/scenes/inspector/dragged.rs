// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A number that a person drags by its letter or its name.

use super::*;

/// Presses the mouse on the letter of a number, and moves it. The first move begins the drag, and nobody lets go.
fn drag_from(
    at: Point<Pixels>,
    ways: &[f32],
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    go_on(at, ways, Modifiers::default(), window, cx)
}

/// Moves the pointer while the button is down, and returns where it is then.
fn go_on(
    at: Point<Pixels>,
    ways: &[f32],
    held: Modifiers,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    let mut person = VisualTestContext::from_window(window, cx);
    let mut now = at;
    for way in ways {
        now.x += px(*way);
        person.simulate_mouse_move(now, MouseButton::Left, held);
    }
    now
}

fn is_dragged_to(to: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_so(to, cx, |cx| value("Position X", window, cx) == to);
}

fn let_go(at: Point<Pixels>, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
}

/// Returns the place of the letter in a field.
fn letter_of(field: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Point<Pixels> {
    let at = look(window, cx, |window| {
        let all = window.elements();
        let field = all.iter().rfind(|it| it.label() == Some(field))?;
        Some(point(
            field.bounds().left() + px(10.),
            field.bounds().center().y,
        ))
    });
    at.flatten().unwrap()
}

#[gpui_kit::test]
fn a_dragged_number_changes_at_once_and_is_one_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    for (field, ways, part) in [
        ("Position X", [10., 25., 25.], "x: 3.0"),
        ("Rotation Y", [10., 45., 45.], "y: 0.70710677"),
    ] {
        let at = letter_of(field, window, cx);
        let at = drag_from(at, &ways, window, cx);
        // The pointer is still down.
        wait_words(NOT_SAVED, cx);
        let_go(at, window, cx);
        holds_one_step(&file, INN, part, window, cx);
    }
}

#[gpui_kit::test]
fn escape_takes_a_dragged_number_back(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let at = letter_of("Position X", window, cx);
    let at = drag_from(at, &[10., 50.], window, cx);
    wait_words(NOT_SAVED, cx);
    press(window, "escape", cx);
    wait_without(NOT_SAVED, cx);
    let mut person = VisualTestContext::from_window(window, cx);
    let on = point(at.x + px(30.), at.y);
    person.simulate_mouse_move(on, MouseButton::Left, Modifiers::default());
    let_go(on, window, cx);
    wait_so("the value before", cx, |cx| {
        value("Position X", window, cx) == "2"
    });
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
}

/// A save ends the step, so the desk can take back only what came after it.
#[gpui_kit::test]
fn escape_brings_the_first_number_back_after_a_save(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    for goes_on in [true, false] {
        let at = letter_of("Position X", window, cx);
        let at = drag_from(at, &[10., 50.], window, cx);
        wait_words(NOT_SAVED, cx);
        assert!(save(&file, window, cx).contains("x: 3.0"));
        if goes_on {
            go_on(at, &[50.], Modifiers::default(), window, cx);
            wait_words(NOT_SAVED, cx);
        }
        press(window, "escape", cx);
        let_go(at, window, cx);
        is_dragged_to("2", window, cx);
        wait_words(NOT_SAVED, cx);
        assert_eq!(save(&file, window, cx), INN, "goes on: {goes_on}");
    }
}

/// Nothing in the panel hears that the button goes up.
#[gpui_kit::test]
fn a_drag_ends_while_the_panel_is_hidden(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let at = letter_of("Position X", window, cx);
    let at = drag_from(at, &[10., 50.], window, cx);
    wait_words(NOT_SAVED, cx);
    act(window, "panel::ToggleRightSide", cx);
    let_go(at, window, cx);
    act(window, "panel::ToggleRightSide", cx);
    wait_id("parts", cx);
    // With the keys, because a click anywhere ends a drag too.
    act(window, "input::Undo", cx);
    wait_without(NOT_SAVED, cx);
    is_dragged_to("2", window, cx);
    act(window, "input::Redo", cx);
    wait_words(NOT_SAVED, cx);
    assert!(save(&file, window, cx).contains("x: 3.0"));
}

#[gpui_kit::test]
fn the_end_of_the_engine_ends_a_drag(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    let at = letter_of("Position X", window, cx);
    let at = drag_from(at, &[10., 50.], window, cx);
    wait_words(NOT_SAVED, cx);
    File::create(desk.path("programs/dies")).unwrap();
    starts(&desk).last().unwrap().end();
    wait_id("no-engine", cx);
    press(window, "escape", cx);
    let_go(at, window, cx);
    assert!(save(&file, window, cx).contains("x: 3.0"));
}

/// The engine is busy, so the panel does not know yet that the other axis has another number.
#[gpui_kit::test]
fn a_rotation_that_is_on_its_way_stays(cx: &mut TestAppContext) {
    let (desk, file, window) = busy(cx);
    step(cx);
    key_down("z", window, cx);
    step(cx);
    type_in("Rotation X", "30", window, cx);
    let at = letter_of("Rotation Y", window, cx);
    let at = drag_from(at, &[10., 90.], window, cx);
    let_go(at, window, cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    // 30 degrees around X and 90 around Y.
    assert!(text.contains("x: 0.18301"), "{text}");
    File::create(desk.path("programs/goes-on")).unwrap();
}

/// Windows does not always tell that the button went up.
#[gpui_kit::test]
fn a_move_without_the_button_ends_a_drag(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let at = letter_of("Position X", window, cx);
    let at = drag_from(at, &[10., 50.], window, cx);
    is_dragged_to("3", window, cx);
    let mut person = VisualTestContext::from_window(window, cx);
    let on = point(at.x + px(50.), at.y);
    person.simulate_mouse_move(on, None, Modifiers::default());
    go_on(on, &[50.], Modifiers::default(), window, cx);
    holds_one_step(&file, INN, "x: 3.0", window, cx);
}

/// What stands in another field is a step before it.
#[gpui_kit::test]
fn a_number_is_dragged_by_its_name(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    let at = letter_of("Height", window, cx) - point(px(60.), px(0.));
    let at = drag_from(at, &[10., 100.], window, cx);
    let_go(at, window, cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    assert!(
        text.contains("x: 5.0") && text.contains("height: 5.0"),
        "{text}"
    );
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    assert!(
        text.contains("x: 5.0") && text.contains("height: 2.5"),
        "{text}"
    );
}

#[gpui_kit::test]
fn shift_drags_faster_and_alt_slower(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open("valued.bsn", cx);
    let at = letter_of("Position X", window, cx);
    let at = drag_from(at, &[10.], window, cx);
    let shift = Modifiers::shift();
    let at = go_on(at, &[50.], shift, window, cx);
    is_dragged_to("12", window, cx);
    let at = go_on(at, &[-50.], Modifiers::alt(), window, cx);
    is_dragged_to("11.9", window, cx);
    let_go(at, window, cx);
}

#[gpui_kit::test]
fn a_click_on_the_letter_goes_to_the_field(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let at = letter_of("Position X", window, cx);
    click_at(window, at, cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input("7", cx))
        .unwrap();
    press(window, "enter", cx);
    holds_one_step(&file, INN, "x: 7.0", window, cx);
}

/// The number gets much longer on the way, and the button that brings the value back comes.
#[gpui_kit::test]
fn a_drag_moves_no_field(cx: &mut TestAppContext) {
    // The list of scenes says it too, and is hidden here.
    const NOT_IN_FILE: &str = "● valued.bsn";
    let (_desk, file, window) = open("valued.bsn", cx);
    act(window, "panel::ToggleLeftSide", cx);
    for (width, height) in [(1440., 900.), (800., 500.)] {
        cx.simulate_window_resize(window, size(px(width), px(height)));
        for _ in 0..3 {
            step(cx);
        }
        click_field("Let Position be as at the start", window, cx);
        wait_without("Let Position be as at the start", cx);
        click("view", cx);
        press(window, keys("cmd-z", "ctrl-z"), cx);
        wait_words("Let Position be as at the start", cx);
        let at = letter_of("Position X", window, cx);
        click_at(window, at, cx);
        let before = places(window, cx);
        for way in [5001., -5001.] {
            let at = drag_from(at, &[10., way, 0.], window, cx);
            wait_words(NOT_IN_FILE, cx);
            assert!(value("Position X", window, cx).len() > 5);
            assert_eq!(places(window, cx), before, "the button is down, {width}");
            let_go(at, window, cx);
            for _ in 0..10 {
                step(cx);
            }
            assert_eq!(places(window, cx), before, "the button is up, {width}");
            // Both moves are one step.
            click("view", cx);
            press(window, keys("cmd-z", "ctrl-z"), cx);
            wait_without(NOT_IN_FILE, cx);
            click_at(window, letter_of("Position X", window, cx), cx);
            assert_eq!(places(window, cx), before, "taken back, {width}");
        }
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
}

/// The ground of a sky shows R, G and B, and its file has `x`, `y` and `z`.
#[gpui_kit::test]
fn a_colour_of_three_numbers_goes_into_the_file_by_their_own_names(cx: &mut TestAppContext) {
    let sky = "#Sky
bevy_light::atmosphere::Atmosphere { inner_radius: 6360000.0, ground_albedo: glam::Vec3 { x: 0.3, y: 0.3, z: 0.3 } }
";
    let (_desk, file, window) = open_with("sky.bsn", sky, cx);
    let holds = |part: &str, cx: &mut TestAppContext| {
        wait_words("sky.bsn, Not saved yet", cx);
        act(window, "scene::Save", cx);
        wait_in_file(part, &file, cx);
        click("bar-undo", cx);
        wait_words("sky.bsn, Not saved yet", cx);
        act(window, "scene::Save", cx);
        wait_without("sky.bsn, Not saved yet", cx);
        assert_eq!(fs::read_to_string(&file).unwrap(), sky, "{part}");
    };
    type_in("Ground Green", "0.5", window, cx);
    press(window, "enter", cx);
    holds("{ x: 0.3, y: 0.5, z: 0.3 }", cx);
    let at = letter_of("Ground Blue", window, cx);
    let at = drag_from(at, &[10., 20.], window, cx);
    let_go(at, window, cx);
    holds("{ x: 0.3, y: 0.3, z: 0.5 }", cx);
    // The field has kilometres, and the file metres.
    type_in("Planet", "6400", window, cx);
    press(window, "enter", cx);
    holds("inner_radius: 6400000.0", cx);
}

/// 450 degrees are the same rotation as 90. The engine that stands in reads the rotation from the scene itself.
#[gpui_kit::test]
fn typed_degrees_stay_until_the_scene_closes(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("turned.bsn", cx);
    assert_eq!(value("Rotation Y", window, cx), "0");
    type_in("Rotation Y", "450", window, cx);
    press(window, "enter", cx);
    wait_words(&not_saved(&file), cx);
    let text = save(&file, window, cx);
    assert!(
        text.contains("glam::Quat { x: 0.0, y: -0.70710677, z: 0.0, w: -0.70710677 }"),
        "{text}"
    );
    press(window, "tab", cx);
    for _ in 0..20 {
        step(cx);
    }
    assert_eq!(value("Rotation Y", window, cx), "450");
    click("view", cx);
    act(window, "panel::CloseTab", cx);
    wait_words("No scene is open", cx);
    choose("turned.bsn", window, cx);
    wait_for("the picture", cx, draws("turned.bsn"));
    click("view", cx);
    wait_id("parts", cx);
    assert_eq!(value("Rotation Y", window, cx), "90");
}
