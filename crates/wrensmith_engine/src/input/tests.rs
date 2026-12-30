// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What Bevy hears, without a graphics card.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetApp as _, AssetPlugin};
use bevy::ecs::message::{Message, Messages};
use bevy::image::Image;
use bevy::input::ButtonInput;
use bevy::input::InputPlugin as BevyInputPlugin;
use bevy::input::keyboard::{Key as Meaning, KeyCode, KeyboardFocusLost, KeyboardInput};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButton};
use bevy::math::Vec2;
use bevy::picking::DefaultPickingPlugins;
use bevy::picking::pointer::{PointerAction, PointerInput};
use bevy::window::{
    CursorEntered, CursorLeft, CursorMoved, Ime, Window, WindowPlugin, WindowResized,
};
use wrensmith_link::message::{
    Button, Input, Key, Modifiers, NamedKey, PixelSize, Point, Scroll, Text, ViewSize,
};

use super::{InputPlugin, give};
use crate::pace::Redraw;
use crate::scene::ShownScene;
use crate::view::{View, ViewPlugin};

/// A view of 800 by 600 on a screen with two pixels for each unit.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        WindowPlugin::default(),
        BevyInputPlugin,
        DefaultPickingPlugins,
        InputPlugin,
        ViewPlugin,
    ))
    .init_asset::<Image>()
    .init_resource::<ShownScene>()
    .init_resource::<Redraw>();
    app.update();
    let size = PixelSize::new(800, 600).and_then(|pixels| ViewSize::new(pixels, 2.0));
    hear(
        &mut app,
        &[Input::View {
            size: size.expect("a size"),
        }],
    );
    app
}

fn hear(app: &mut App, inputs: &[Input]) {
    for input in inputs {
        give(app.world_mut(), input);
    }
    app.update();
}

fn at(x: f32, y: f32) -> Input {
    let to = Point::new(x, y).expect("a place");
    Input::PointerMoved { to }
}

const fn button(button: Button, down: bool) -> Input {
    Input::Button { button, down }
}

const fn key(key: Key, down: bool) -> Input {
    let again = false;
    Input::Key { key, down, again }
}

/// Takes the messages since the last time.
fn taken<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut()
        .resource_mut::<Messages<M>>()
        .drain()
        .collect()
}

fn keys(app: &App) -> &ButtonInput<KeyCode> {
    app.world().resource()
}

fn buttons(app: &App) -> &ButtonInput<MouseButton> {
    app.world().resource()
}

fn window(app: &mut App) -> Window {
    let mut windows = app.world_mut().query::<&Window>();
    windows.single(app.world()).expect("one window").clone()
}

#[test]
fn the_window_has_the_size_and_scale_of_the_view() {
    let mut app = app();
    let resized = taken::<WindowResized>(&mut app);
    assert_eq!(
        resized.last().map(|to| (to.width, to.height)),
        Some((400.0, 300.0))
    );
    let window = window(&mut app);
    assert_eq!(
        (window.physical_width(), window.physical_height()),
        (800, 600)
    );
    assert!((window.scale_factor() - 2.0).abs() < f32::EPSILON);
}

#[test]
fn the_pointer_counts_in_units_of_the_interface() {
    let mut app = app();
    hear(&mut app, &[at(100.0, 50.0)]);
    assert_eq!(
        window(&mut app).cursor_position(),
        Some(Vec2::new(50.0, 25.0))
    );
    assert_eq!(taken::<CursorEntered>(&mut app).len(), 1);
    let motion = |app: &App| app.world().resource::<AccumulatedMouseMotion>().delta;
    assert_eq!(
        motion(&app),
        Vec2::ZERO,
        "it came in, and moved nowhere yet"
    );
    hear(&mut app, &[at(110.0, 50.0), at(110.0, 54.0)]);
    assert_eq!(motion(&app), Vec2::new(10.0, 4.0));
    let moved = taken::<CursorMoved>(&mut app);
    assert_eq!(
        moved.last().map(|to| to.position),
        Some(Vec2::new(55.0, 27.0))
    );
    assert_eq!(
        moved.last().and_then(|to| to.delta),
        Some(Vec2::new(0.0, 2.0))
    );
    hear(&mut app, &[Input::PointerLeft {}]);
    assert_eq!(window(&mut app).cursor_position(), None);
    assert_eq!(taken::<CursorLeft>(&mut app).len(), 1);
}

#[test]
fn picking_happens_on_the_picture() {
    let mut app = app();
    taken::<PointerInput>(&mut app);
    hear(
        &mut app,
        &[
            at(100.0, 50.0),
            button(Button::Left, true),
            button(Button::Left, false),
        ],
    );
    let picture = app.world().resource::<View>().picking_target();
    assert!(picture.is_some());
    let picks = taken::<PointerInput>(&mut app);
    assert_eq!(picks.len(), 3, "each one comes once: {picks:?}");
    for pick in picks {
        assert_eq!(Some(pick.location.target), picture);
        assert_eq!(pick.location.position, Vec2::new(50.0, 25.0));
    }
}

#[test]
fn every_button_goes_down_and_up() {
    let all = [
        (Button::Left, MouseButton::Left),
        (Button::Right, MouseButton::Right),
        (Button::Middle, MouseButton::Middle),
        (Button::Back, MouseButton::Back),
        (Button::Forward, MouseButton::Forward),
    ];
    let mut app = app();
    for (sent, heard) in all {
        hear(&mut app, &[button(sent, true)]);
        assert!(buttons(&app).just_pressed(heard));
        hear(&mut app, &[button(sent, false)]);
        assert!(buttons(&app).just_released(heard));
    }
}

#[test]
fn the_wheel_turns_the_way_of_bevy() {
    let mut app = app();
    let by = Point::new(1.0, 3.0).expect("a distance");
    hear(
        &mut app,
        &[Input::Wheel {
            by: Scroll::Lines { by },
        }],
    );
    let scroll = app.world().resource::<AccumulatedMouseScroll>().delta;
    assert_eq!(
        scroll,
        Vec2::new(-1.0, -3.0),
        "down is less than zero in Bevy"
    );
    hear(
        &mut app,
        &[Input::Wheel {
            by: Scroll::Pixels { by },
        }],
    );
    let scroll = app.world().resource::<AccumulatedMouseScroll>();
    assert_eq!(scroll.unit, bevy::input::mouse::MouseScrollUnit::Pixel);
}

#[test]
fn keys_have_a_place_and_a_meaning() {
    let mut app = app();
    hear(
        &mut app,
        &[key(Key::Sign('w'), true), key(Key::Function(12), true)],
    );
    assert!(keys(&app).pressed(KeyCode::KeyW));
    assert!(keys(&app).pressed(KeyCode::F12));
    let heard = taken::<KeyboardInput>(&mut app);
    let first = heard.first().expect("a key");
    assert_eq!(first.logical_key, Meaning::Character("w".into()));
    assert_eq!(first.text.as_deref(), Some("w"));
    hear(&mut app, &[key(Key::Named(NamedKey::Up), true)]);
    assert!(keys(&app).pressed(KeyCode::ArrowUp));
    // An American keyboard has no place for this one.
    hear(&mut app, &[key(Key::Sign('é'), true)]);
    let meanings = app.world().resource::<ButtonInput<Meaning>>();
    assert!(meanings.pressed(Meaning::Character("é".into())));
}

#[test]
fn a_key_that_changed_its_sign_is_released() {
    let mut app = app();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    hear(
        &mut app,
        &[key(Key::Sign('1'), true), Input::Modifiers { down: shift }],
    );
    assert!(keys(&app).all_pressed([KeyCode::Digit1, KeyCode::ShiftLeft]));
    hear(&mut app, &[key(Key::Sign('!'), false)]);
    assert!(!keys(&app).pressed(KeyCode::Digit1));
    let meanings = app.world().resource::<ButtonInput<Meaning>>();
    assert!(!meanings.pressed(Meaning::Character("1".into())));
    hear(
        &mut app,
        &[Input::Modifiers {
            down: Modifiers::default(),
        }],
    );
    assert_eq!(keys(&app).get_pressed().count(), 0);
}

#[test]
fn a_key_that_stays_down_is_pressed_once() {
    let mut app = app();
    let space = Key::Named(NamedKey::Space);
    hear(&mut app, &[key(space, true)]);
    assert!(keys(&app).just_pressed(KeyCode::Space));
    hear(
        &mut app,
        &[Input::Key {
            key: space,
            down: true,
            again: true,
        }],
    );
    assert!(!keys(&app).just_pressed(KeyCode::Space));
    assert!(
        taken::<KeyboardInput>(&mut app)
            .iter()
            .any(|key| key.repeat)
    );
}

#[test]
fn typed_text_comes_as_from_an_input_method() {
    let mut app = app();
    let text = Text::new("日本").expect("a short text");
    hear(&mut app, &[Input::Text { text }]);
    let heard = taken::<Ime>(&mut app);
    assert!(matches!(heard.as_slice(), [Ime::Commit { value, .. }] if value == "日本"));
}

#[test]
fn a_view_without_the_keyboard_has_no_key_down() {
    let mut app = app();
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    hear(
        &mut app,
        &[key(Key::Sign('a'), true), Input::Modifiers { down: alt }],
    );
    hear(&mut app, &[Input::Focus { has: false }]);
    assert_eq!(keys(&app).get_pressed().count(), 0);
    assert!(!window(&mut app).focused);
    assert_eq!(taken::<KeyboardFocusLost>(&mut app).len(), 1);
    // The modifier may still be down when the keyboard comes back, and then it counts again.
    hear(
        &mut app,
        &[Input::Focus { has: true }, Input::Modifiers { down: alt }],
    );
    assert!(keys(&app).pressed(KeyCode::AltLeft));
}

#[test]
fn everything_is_released_at_once_without_a_click() {
    let mut app = app();
    hear(
        &mut app,
        &[
            at(10.0, 10.0),
            button(Button::Left, true),
            button(Button::Right, true),
            key(Key::Sign('a'), true),
            key(Key::Sign('é'), true),
        ],
    );
    taken::<PointerInput>(&mut app);
    hear(&mut app, &[Input::AllReleased {}]);
    assert_eq!(keys(&app).get_pressed().count(), 0);
    assert_eq!(buttons(&app).get_pressed().count(), 0);
    let meanings = app.world().resource::<ButtonInput<Meaning>>();
    assert_eq!(meanings.get_pressed().count(), 0);
    let picks = taken::<PointerInput>(&mut app);
    assert!(matches!(picks.as_slice(), [pick] if matches!(pick.action, PointerAction::Cancel)));
    // The releases that come later say nothing new.
    hear(
        &mut app,
        &[button(Button::Left, false), key(Key::Sign('a'), false)],
    );
    assert!(!buttons(&app).just_released(MouseButton::Left));
    assert!(!keys(&app).just_released(KeyCode::KeyA));
}

#[test]
fn a_modifier_stays_down_when_the_rest_is_released() {
    let mut app = app();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    hear(
        &mut app,
        &[
            Input::Modifiers { down: shift },
            key(Key::Sign('a'), true),
            Input::AllReleased {},
        ],
    );
    assert!(keys(&app).pressed(KeyCode::ShiftLeft));
    assert_eq!(keys(&app).get_pressed().count(), 1);
    let down = Modifiers::default();
    hear(&mut app, &[Input::Modifiers { down }]);
    assert_eq!(keys(&app).get_pressed().count(), 0);
}

#[test]
fn a_pointer_that_only_moves_asks_for_no_picture() {
    let mut app = app();
    app.insert_resource(Redraw::default());
    let asks = |app: &App| format!("{:?}", app.world().resource::<Redraw>()).contains("true");
    hear(
        &mut app,
        &[at(10.0, 10.0), at(20.0, 10.0), Input::PointerLeft {}],
    );
    assert!(!asks(&app));
    hear(&mut app, &[button(Button::Left, true)]);
    assert!(asks(&app));
}
