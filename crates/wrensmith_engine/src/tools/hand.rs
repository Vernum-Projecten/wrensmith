// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a button that is down does.
//!
//! - Left: a click selects, or answers a question of the app for a thing. A drag draws a box around
//!   more. On a handle it moves what is selected, and with Shift a copy of it. With Alt it turns the
//!   camera.
//! - Middle: the camera slides. In a flat scene the right button does that too.
//! - Right: the camera looks around, and flies with W, A, S, D, Q and E. With Alt it comes nearer.
//! - The wheel comes nearer, slides with Shift, and sets the speed of a flight.

use bevy::app::{App, PreUpdate};
use bevy::ecs::message::{MessageCursor, Messages};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{In, Local};
use bevy::ecs::world::World;
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::{MouseButton, MouseScrollUnit, MouseWheel};
use bevy::input::{ButtonInput, ButtonState};
use bevy::math::{Vec2, Vec3, ops};
use bevy::window::WindowEvent;
use wrensmith_link::message::{Picked, SelectHow, ThingNumber};

use super::handles;
use crate::gaze::{BeforeMoving, Drag, Eye, Flight, Journey, has_no_nearer, now};
use crate::pace::Redraw;
use crate::questions::{end_picking, is_picking};
use crate::select::{self, Picker};
use crate::view::ViewCamera;

/// How far the pointer goes with a button down before that is a drag, in units of the interface.
const DRAG: f32 = 4.0;

/// How much nearer one line of the wheel comes.
const LINE: f32 = 1.15;

/// The units of a touchpad that are one line of a wheel.
const LINE_IN_PIXELS: f32 = 40.0;

/// How far one line of the wheel slides, in units of the interface.
const SLIDE: f32 = 40.0;

/// What the pointer does now. Places are in units of the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
pub(super) enum Hand {
    /// Nothing.
    #[default]
    Idle,
    /// The left button is down, and nobody knows yet what for.
    Pressed(Vec2),
    /// It draws a box.
    Around(Vec2, Vec2),
    /// It drags the camera with a button.
    Drags(MouseButton),
    /// The camera comes nearer to a place in the scene with each step to the right or up. The pointer is here now.
    Nears(Vec3, Vec2),
    /// The right button is down here. A click opens a menu, so the camera stays until the pointer or a key moves it.
    Waits(Vec2),
    /// The camera flies.
    Flies,
    /// It holds a handle, and is here now. Bevy does the rest.
    Handles(Vec2),
}

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Hand>()
        .add_systems(PreUpdate, follow.in_set(BeforeMoving));
}

/// Ends what the pointer does, where it is now. Nobody knows where the buttons went up, or another
/// scene comes into the view.
pub(crate) fn let_go(world: &mut World) {
    let Some(hand) = world.get_resource::<Hand>().copied() else {
        return;
    };
    end(world, hand);
}

fn end(world: &mut World, hand: Hand) {
    match hand {
        Hand::Drags(_) => with_camera(world, |mut camera| camera.control.end_move()),
        Hand::Waits(_) | Hand::Flies => world.insert_resource(Flight::Rests),
        Hand::Handles(_) => handles::end(world),
        Hand::Idle => return,
        Hand::Pressed(_) | Hand::Around(..) | Hand::Nears(..) => {}
    }
    world.insert_resource(Hand::Idle);
    world.resource_mut::<Redraw>().ask();
}

fn with_camera(world: &mut World, work: impl FnOnce(crate::gaze::EyeItem<'_, '_>)) {
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    if let Ok(camera) = cameras.single_mut(world) {
        work(camera);
    }
}

/// Does what the pointer asks for, in the order in which it happened.
fn follow(world: &mut World, mut read: Local<MessageCursor<WindowEvent>>, mut last: Local<Vec2>) {
    let events = world.resource::<Messages<WindowEvent>>();
    let wanted = |event: &&WindowEvent| {
        matches!(
            event,
            WindowEvent::CursorMoved(_)
                | WindowEvent::MouseButtonInput(_)
                | WindowEvent::MouseWheel(_)
                | WindowEvent::KeyboardInput(_)
        )
    };
    let events: Vec<WindowEvent> = read.read(events).filter(wanted).cloned().collect();
    let mut dragged = Vec2::ZERO;
    for event in events {
        match event {
            WindowEvent::CursorMoved(moved) => {
                dragged += moved.position - *last;
                *last = moved.position;
                moves(world, *last);
            }
            WindowEvent::MouseButtonInput(input) => match input.state {
                ButtonState::Pressed => {
                    dragged = Vec2::ZERO;
                    press(world, input.button, *last);
                }
                ButtonState::Released => release(world, input.button, *last),
            },
            WindowEvent::MouseWheel(wheel) => roll(world, &wheel, *last),
            WindowEvent::KeyboardInput(key) if key.key_code == KeyCode::Escape => {
                if key.state.is_pressed() {
                    end_picking(world, Picked::Ended {});
                }
                let hand = *world.resource::<Hand>();
                match hand {
                    Hand::Handles(_) => handles::cancel(world),
                    Hand::Pressed(_) | Hand::Around(..) => {}
                    _ => continue,
                }
                end(world, hand);
            }
            WindowEvent::KeyboardInput(key)
                if matches!(world.resource::<Hand>(), Hand::Waits(_))
                    && FLYING.contains(&key.key_code)
                    && key.state.is_pressed() =>
            {
                take_off(world);
            }
            _ => {}
        }
    }
    if matches!(world.resource::<Hand>(), Hand::Drags(_)) {
        // Bevy goes the last way again in each round, so it wants to know of one without a move too.
        with_camera(world, |mut camera| {
            camera.control.send_screenspace_input(dragged);
        });
    }
}

fn has_key<const N: usize>(world: &World, keys: [KeyCode; N]) -> bool {
    world.resource::<ButtonInput<KeyCode>>().any_pressed(keys)
}

const ALT: [KeyCode; 2] = [KeyCode::AltLeft, KeyCode::AltRight];
const SHIFT: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
const FLYING: [KeyCode; 6] = [
    KeyCode::KeyW,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::KeyQ,
    KeyCode::KeyE,
];

/// Lets the camera fly until the right button goes up.
fn take_off(world: &mut World) {
    world.resource_mut::<Journey>().stop();
    with_camera(world, |mut camera| camera.leave_side());
    world.insert_resource(Flight::Flies);
    world.insert_resource(Hand::Flies);
}

/// How a click selects: with Shift or the key for shortcuts, one thing after the other.
fn how(world: &World) -> SelectHow {
    let shortcut = if cfg!(target_os = "macos") {
        [KeyCode::SuperLeft, KeyCode::SuperRight]
    } else {
        [KeyCode::ControlLeft, KeyCode::ControlRight]
    };
    if has_key(world, SHIFT) || has_key(world, shortcut) {
        SelectHow::Switch
    } else {
        SelectHow::Only
    }
}

fn press(world: &mut World, button: MouseButton, at: Vec2) {
    // One button after the other: the first one that went down counts.
    if *world.resource::<Hand>() != Hand::Idle {
        return;
    }
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    let Ok(is_flat) = cameras.single_mut(world).map(|camera| camera.is_flat) else {
        return;
    };
    let drag = match button {
        MouseButton::Left if has_key(world, ALT) && !is_flat => Some(Drag::Orbit),
        MouseButton::Middle => Some(Drag::Slide),
        MouseButton::Right if is_flat => Some(Drag::Slide),
        _ => None,
    };
    let hand = match (button, drag) {
        (_, Some(drag)) => {
            world.resource_mut::<Journey>().stop();
            let place = place_at(world, at);
            with_camera(world, |mut camera| camera.begin(drag, Some(place)));
            Hand::Drags(button)
        }
        (MouseButton::Left, None) if handles::is_at_handle(world) => Hand::Handles(at),
        (MouseButton::Left, None) => Hand::Pressed(at),
        (MouseButton::Right, None) if has_key(world, ALT) => Hand::Nears(place_at(world, at), at),
        (MouseButton::Right, None) if has_key(world, FLYING) => return take_off(world),
        (MouseButton::Right, None) => {
            world.insert_resource(Flight::Waits);
            Hand::Waits(at)
        }
        _ => return,
    };
    world.insert_resource(hand);
}

fn moves(world: &mut World, to: Vec2) {
    let hand = match *world.resource::<Hand>() {
        // A drag is no answer to a question, and it selects nothing while one waits.
        Hand::Pressed(from) if from.distance(to) > DRAG && is_picking(world) => Hand::Idle,
        Hand::Pressed(from) if from.distance(to) > DRAG => Hand::Around(from, to),
        Hand::Around(from, _) => Hand::Around(from, to),
        Hand::Handles(_) => Hand::Handles(to),
        Hand::Nears(place, from) => {
            let way = (to.x - from.x) + (from.y - to.y);
            zoom(world, place, ops::powf(LINE, way / LINE_IN_PIXELS));
            Hand::Nears(place, to)
        }
        // The app tells of no move that can still be a click.
        Hand::Waits(from) if from != to => return take_off(world),
        _ => return,
    };
    world.insert_resource(hand);
    world.resource_mut::<Redraw>().ask();
}

fn release(world: &mut World, button: MouseButton, at: Vec2) {
    let hand = *world.resource::<Hand>();
    match (hand, button) {
        (Hand::Pressed(from), MouseButton::Left) => {
            if is_picking(world) {
                if let Some(thing) = select::thing_at(world, from) {
                    end_picking(world, Picked::Thing(ThingNumber(thing.number())));
                }
            } else {
                let how = how(world);
                select::select_at(world, from, how);
            }
        }
        (Hand::Around(from, _), MouseButton::Left) => {
            // A box adds to what is there, because switching many things at once helps nobody.
            let how = match how(world) {
                SelectHow::Switch => SelectHow::Add,
                how => how,
            };
            select::select_between(world, (from, at), how);
        }
        (Hand::Drags(held), _) if held == button => {}
        (Hand::Flies | Hand::Nears(..) | Hand::Waits(_), MouseButton::Right)
        | (Hand::Handles(_), MouseButton::Left) => {}
        _ => return,
    }
    end(world, hand);
}

fn roll(world: &mut World, wheel: &MouseWheel, at: Vec2) {
    if matches!(world.resource::<Hand>(), Hand::Waits(_)) {
        take_off(world);
    }
    // The flight takes its speed from the wheel by itself.
    if matches!(
        world.resource::<Hand>(),
        Hand::Flies | Hand::Drags(_) | Hand::Handles(_)
    ) {
        return;
    }
    let lines = Vec2::new(wheel.x, wheel.y);
    let lines = match wheel.unit {
        MouseScrollUnit::Line => lines,
        MouseScrollUnit::Pixel => lines / LINE_IN_PIXELS,
    };
    if has_key(world, SHIFT) {
        // Some systems turn the wheel to the side themselves while Shift is down.
        slide(world, lines * SLIDE);
        return;
    }
    if lines.y != 0.0 {
        let place = place_at(world, at);
        zoom(world, place, ops::powf(LINE, lines.y.clamp(-20.0, 20.0)));
    }
}

/// Moves the camera sideways, by units of the interface that the scene goes to the right and down.
pub(crate) fn slide(world: &mut World, by: Vec2) {
    world.resource_mut::<Journey>().stop();
    with_camera(world, |mut camera| {
        let mut look = camera.look();
        let height = camera.camera.logical_viewport_size().map(|size| size.y);
        let unit = look.height / height.filter(|height| *height > 0.0).unwrap_or(1.0);
        look.target += look.turn * (Vec3::new(-by.x, by.y, 0.0) * unit);
        let has_depth = camera.has_depth();
        camera.set_look(look, has_depth);
    });
}

/// Comes nearer to a place, which stays where it is in the view.
pub(crate) fn zoom(world: &mut World, place: Vec3, factor: f32) {
    if has_no_nearer(world) {
        return;
    }
    world.resource_mut::<Journey>().stop();
    with_camera(world, |mut camera| {
        let look = camera.look().nearer(place, factor);
        let has_depth = camera.has_depth();
        camera.set_look(look, has_depth);
    });
}

/// Returns the place in the scene below a place in the view: of the nearest thing there, or else
/// as far away as what the camera looks at.
fn place_at(world: &mut World, at: Vec2) -> Vec3 {
    let found = world.run_system_cached_with(find_place, at).ok().flatten();
    found
        .or_else(|| now(world).map(|(look, _)| look.target))
        .unwrap_or_default()
}

fn find_place(
    In(at): In<Vec2>,
    mut picker: Picker,
    mut cameras: bevy::ecs::system::Query<Eye, With<ViewCamera>>,
) -> Option<Vec3> {
    if let Some(place) = picker.place_at(at) {
        return Some(place);
    }
    let camera = cameras.single_mut().ok()?;
    let look = camera.look();
    let ray = picker.ray(at)?;
    let forward = look.turn * Vec3::NEG_Z;
    let along = ray.direction.dot(forward);
    let distance = (look.target - ray.origin).dot(forward) / along;
    distance.is_finite().then(|| ray.get_point(distance))
}
