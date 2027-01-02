// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is in the open field of a colour: the square, the numbers, the glow, the pipette and the used colours. And the
//! ready curves, which have pictures in their list.

use std::fs;

use super::*;

fn open_field(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click("value-paint", cx);
    wait_id("colour-parts", cx);
    assert_eq!(wait_id("square", cx), window);
}

fn close_field(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click_at(window, point(px(3.), px(3.)), cx);
}

fn middle_of(
    role: Role,
    name: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    let at = look(window, cx, |window| {
        let all = window.find_all_by_role(role);
        let it = all.iter().find(|it| it.label() == Some(name));
        it.map(|it| it.bounds().center())
    });
    at.flatten()
        .unwrap_or_else(|| panic!("no {name}: {:?}", words(window, cx)))
}

pub(super) fn click_named(
    role: Role,
    name: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    let at = middle_of(role, name, window, cx);
    click_at(window, at, cx);
}

/// A glow is red, green and blue above one, and every other byte of the scene stays.
#[gpui_kit::test]
fn a_glow_is_one_step_and_changes_only_its_value(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    let at = middle_of(Role::Switch, "Brighter than white", window, cx);
    click_at(window, at, cx);
    assert_eq!(
        middle_of(Role::Switch, "Brighter than white", window, cx),
        at,
        "the number has its place already"
    );
    assert_eq!(value("How many times as bright", window, cx), "4");
    type_in("How many times as bright", "2.5", window, cx);
    close_field(window, cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    let (start, rest) = text.split_once(", paint: ").unwrap();
    let (colour, end) = rest.split_once("})").unwrap();
    assert_eq!(
        colour,
        "bevy_color::color::Color::LinearRgba(bevy_color::linear_rgba::LinearRgba { red: 2.5, green: 0.0, \
         blue: 0.0, alpha: 1.0 "
    );
    assert_eq!(format!("{start}{end}"), INN);
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), INN, "one step");
}

#[gpui_kit::test]
fn the_square_takes_the_pointer_and_the_keyboard(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    let now = |cx: &mut TestAppContext| value("Saturation and brightness", window, cx);
    assert_eq!(now(cx), "Saturation 100, brightness 100");
    click_named(Role::Slider, "Saturation and brightness", window, cx);
    assert_eq!(now(cx), "Saturation 50, brightness 50");
    for key in ["shift-right", "up", "up", "left"] {
        press(window, key, cx);
    }
    assert_eq!(now(cx), "Saturation 59, brightness 52");
    // At the bottom everything is black, and the saturation stays all the same.
    for _ in 0..6 {
        press(window, "shift-down", cx);
    }
    assert_eq!(now(cx), "Saturation 59, brightness 0");
    press(window, "shift-up", cx);
    assert_eq!(now(cx), "Saturation 59, brightness 10");
    close_field(window, cx);
    holds_one_step(&file, INN, "Srgba { red: 0.1", window, cx);
}

/// The pointer goes out of the square while the button is down, and the colour stays at its edge.
#[gpui_kit::test]
fn a_drag_in_the_square_is_one_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    let now = |cx: &mut TestAppContext| value("Saturation and brightness", window, cx);
    let place = look(window, cx, |window| window.find("square").bounds()).unwrap();
    let mut person = VisualTestContext::from_window(window, cx);
    let held = Modifiers::default();
    person.simulate_mouse_down(place.center(), MouseButton::Left, held);
    for part in [0.4, 0.3, 0.25] {
        let to = place.origin + point(place.size.width * part, place.size.height * 0.5);
        person.simulate_mouse_move(to, MouseButton::Left, held);
    }
    assert_eq!(now(cx), "Saturation 25, brightness 50");
    let out = place.origin + point(place.size.width * 0.25, -px(20.));
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(out, MouseButton::Left, held);
    person.simulate_mouse_up(out, MouseButton::Left, held);
    assert_eq!(now(cx), "Saturation 25, brightness 100");
    close_field(window, cx);
    holds_one_step(&file, INN, "Srgba { red: 1.0, green: 0.7", window, cx);
}

/// A dark colour needs more light before it is brighter than white. The line has its room already.
#[gpui_kit::test]
fn a_colour_that_is_too_dark_to_glow_says_so(cx: &mut TestAppContext) {
    const DARK: &str = "Too dark to glow. Raise the number.";
    let (_desk, _file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    type_in("Code of the colour", "#200000", window, cx);
    let at = middle_of(Role::Switch, "Brighter than white", window, cx);
    click_at(window, at, cx);
    wait_words(DARK, cx);
    assert_eq!(
        middle_of(Role::Switch, "Brighter than white", window, cx),
        at
    );
    type_in("How many times as bright", "900", window, cx);
    wait_without(DARK, cx);
}

/// Only one of them can have the next click in the view.
#[gpui_kit::test]
fn the_pipette_and_the_click_for_a_thing_end_each_other(cx: &mut TestAppContext) {
    const COLOUR: &str = "Click on a colour in the 3D view.";
    const THING: &str = "Click the thing for “Leader”. Escape ends it.";
    let house = INN.split_once('\n').unwrap().1;
    let scene =
        format!("#Inn\nvillage::Follows {{ leader: #Oak }}\n{house}--\n#Oak village::Tree\n");
    let (_desk, file, window) = open_with("follows_painted.bsn", &scene, cx);
    let point_at = "Leader, point at it in the 3D view";
    click_field(point_at, window, cx);
    wait_words(THING, cx);
    open_field(window, cx);
    click("pipette", cx);
    wait_words(COLOUR, cx);
    wait_without(THING, cx);
    click_field(point_at, window, cx);
    wait_words(THING, cx);
    wait_without(COLOUR, cx);
    press(window, "escape", cx);
    wait_without(THING, cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), scene);
}

#[gpui_kit::test]
fn numbers_change_one_part_of_a_colour(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    assert_eq!(value("Red", window, cx), "255");
    type_in("Green", "51", window, cx);
    press(window, "up", cx);
    assert_eq!(value("Green", window, cx), "52");
    press(window, "down", cx);
    // No colour has so much. What the person typed stays, and nothing moves for the reason.
    let before = middle_of(Role::Switch, "Brighter than white", window, cx);
    type_in("Blue", "999", window, cx);
    press(window, "enter", cx);
    let why = "This has to be a number from 0 to 255.";
    wait_words(why, cx);
    assert_eq!(value("Blue", window, cx), "999");
    assert_eq!(
        middle_of(Role::Switch, "Brighter than white", window, cx),
        before
    );
    type_in("Blue", "0", window, cx);
    wait_without(why, cx);
    click_at(window, before, cx);
    type_in("How many times as bright", "0", window, cx);
    press(window, "enter", cx);
    wait_words("This has to be a number from 1 to 1000000.", cx);
    click_at(window, before, cx);
    click_named(Role::Button, "Numbers as RGB", window, cx);
    // The slider above has the same name.
    let hue = look(window, cx, |window| {
        let all = window.elements();
        let hue = all.iter().rfind(|it| it.label() == Some("Hue"))?;
        let number = hue.numeric_value().map(|number| number.to_string());
        number.or_else(|| hue.value().map(ToOwned::to_owned))
    });
    assert_eq!(hue.flatten().as_deref(), Some("12"));
    type_in("Opacity", "50", window, cx);
    close_field(window, cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    assert!(text.contains("alpha: 0.5"), "{text}");
    assert!(text.contains("red: 1.0, green: 0.2"), "{text}");
}

/// The engine that stands in draws everything grey.
#[gpui_kit::test]
fn the_pipette_takes_a_colour_of_the_view(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    click("pipette", cx);
    wait_words("Click on a colour in the 3D view.", cx);
    // The first Escape only puts the pipette away, and its own button and another tab too.
    for end in ["escape", "pipette", "tab"] {
        match end {
            "escape" => press(window, end, cx),
            "pipette" => drop(click("pipette", cx)),
            _ => {
                click_named(Role::Tab, "Sliders", window, cx);
                click_named(Role::Tab, "Field", window, cx);
            }
        }
        wait_without("Click on a colour in the 3D view.", cx);
        wait_words("Paint, #FF0000", cx);
        wait_id("colour-parts", cx);
        click("pipette", cx);
        wait_words("Click on a colour in the 3D view.", cx);
    }
    // The tools are over the view, and a click there is for them.
    click_named(Role::Button, "Move", window, cx);
    wait_without("Click on a colour in the 3D view.", cx);
    wait_words("Paint, #FF0000", cx);
    open_field_again(window, cx);
    // What the pipette takes is the whole colour, without the glow from before.
    click_named(Role::Switch, "Brighter than white", window, cx);
    wait_words("Paint, #FF0000 x4", cx);
    click("pipette", cx);
    click("view", cx);
    wait_words("Paint, #7F7F7F", cx);
    wait_id("colour-parts", cx);
    close_field(window, cx);
    holds_one_step(&file, INN, "Srgba { red: 0.498", window, cx);
}

/// The colours of the scenes come first, and then those that the person chose last.
#[gpui_kit::test]
fn used_colours_are_one_click_away(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_field(window, cx);
    let has = |id: &'static str, cx: &mut TestAppContext| {
        look(window, cx, |window| window.find_all(id).len()).unwrap() > 0
    };
    assert!(!has("here", cx) && !has("lately", cx), "no colours yet");
    click_named(Role::Tab, "Colours", window, cx);
    wait_words("#FAFAF9", cx);
    // The first of the ready colours.
    let choices = look(window, cx, |window| window.find("way").bounds());
    click_at(window, choices.unwrap().origin + point(px(8.), px(8.)), cx);
    wait_words("Paint, #FAFAF9", cx);
    close_field(window, cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    assert!(text.contains("red: 0.98"), "{text}");
    open_field_again(window, cx);
    wait_id("here", cx);
    wait_id("lately", cx);
}

fn open_field_again(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click("value-paint", cx);
    assert_eq!(wait_id("colour-parts", cx), window);
}

/// The usual curves stand first, whatever their order in Bevy is.
#[gpui_kit::test]
fn a_ready_curve_comes_from_its_list(cx: &mut TestAppContext) {
    const DOOR: &str =
        "#Inn\nvillage::Door { opens: bevy_curve::easing::EaseFunction::CubicInOut }\n";
    let (_desk, file, window) = open_with("door.bsn", DOOR, cx);
    click_field("Opens", window, cx);
    for key in ["down", "enter"] {
        press(window, key, cx);
    }
    let part = "opens: bevy_curve::easing::EaseFunction::BounceOut";
    holds_one_step(&file, DOOR, part, window, cx);
    // This one has values of its own. A test of the engine reads the same text with Bevy.
    click_field("Opens", window, cx);
    for key in ["down", "down", "down", "down", "enter"] {
        press(window, key, cx);
    }
    let part = "EaseFunction::Steps(4, bevy_curve::easing::JumpAt::End)";
    holds_one_step(&file, DOOR, part, window, cx);
}
