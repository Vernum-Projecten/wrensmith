// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::entity::Entity;
use bevy::ecs::world::World;
use bevy::input::ButtonState;
use bevy::input::mouse::{MouseButton, MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::math::Vec2;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::window::{CursorEntered, CursorLeft, CursorMoved, Window, WindowEvent};
use wrensmith_link::message::{Button, Scroll};

use super::{Held, write};
use crate::tools;
use crate::view::{self, View};

/// Moves the pointer. `to` is in pixels of the picture, and Bevy counts in units of the interface.
pub(super) fn moved(world: &mut World, to: Vec2) {
    let Some((entity, scale)) = window_and_scale(world) else {
        return;
    };
    let before = world.resource_mut::<Held>().pointer.replace(to);
    if let Some(mut window) = world.get_mut::<Window>(entity) {
        window.set_physical_cursor_position(Some(to.as_dvec2()));
    }
    if before.is_none() {
        let entered = CursorEntered { window: entity };
        write(world, WindowEvent::CursorEntered(entered));
    }
    let moved = CursorMoved {
        window: entity,
        position: to / scale,
        delta: before.map(|before| (to - before) / scale),
    };
    write(world, WindowEvent::CursorMoved(moved));
    // A pointer that comes in somewhere else did not travel there.
    let delta = to - before.unwrap_or(to);
    if delta != Vec2::ZERO {
        write(world, WindowEvent::MouseMotion(MouseMotion { delta }));
    }
    let delta = delta / scale;
    pick(world, PointerAction::Move { delta });
}

pub(super) fn left(world: &mut World) {
    let Some((window, _)) = window_and_scale(world) else {
        return;
    };
    // Something that hovers would stay so, and one with a button down is still being dragged.
    if world.resource::<Held>().buttons.is_empty() {
        pick(world, PointerAction::Cancel);
    }
    world.resource_mut::<Held>().pointer = None;
    if let Some(mut window) = world.get_mut::<Window>(window) {
        window.set_physical_cursor_position(None);
    }
    write(world, WindowEvent::CursorLeft(CursorLeft { window }));
}

pub(super) fn button(world: &mut World, button: Button, down: bool) {
    let button = match button {
        Button::Left => MouseButton::Left,
        Button::Right => MouseButton::Right,
        Button::Middle => MouseButton::Middle,
        Button::Back => MouseButton::Back,
        Button::Forward => MouseButton::Forward,
        // NOTE: our own design; a newer link has a button that Bevy has no name for.
        _ => return,
    };
    let held = &mut world.resource_mut::<Held>().buttons;
    let was_down = held.contains(&button);
    held.retain(|other| *other != button);
    if down {
        held.push(button);
    } else if !was_down {
        // It was released already, with everything else.
        return;
    }
    write_button(world, button, down);
    let picking = match button {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back | MouseButton::Forward | MouseButton::Other(_) => return,
    };
    let action = if down {
        PointerAction::Press(picking)
    } else {
        PointerAction::Release(picking)
    };
    pick(world, action);
}

/// Releases every button without a click, because nobody knows where it happened.
pub(super) fn release_buttons(world: &mut World) {
    let held = std::mem::take(&mut world.resource_mut::<Held>().buttons);
    if held.is_empty() {
        return;
    }
    tools::let_go(world);
    for button in held {
        write_button(world, button, false);
    }
    pick(world, PointerAction::Cancel);
}

fn write_button(world: &mut World, button: MouseButton, down: bool) {
    let Some(window) = view::window(world) else {
        return;
    };
    let state = if down {
        ButtonState::Pressed
    } else {
        ButtonState::Released
    };
    let event = MouseButtonInput {
        button,
        state,
        window,
    };
    write(world, WindowEvent::MouseButtonInput(event));
}

/// Turns the wheel. The app counts to the right and down, and Bevy the way the content moves.
pub(super) fn wheel(world: &mut World, by: Scroll) {
    let (unit, by) = match by {
        Scroll::Lines { by } => (MouseScrollUnit::Line, by),
        Scroll::Pixels { by } => (MouseScrollUnit::Pixel, by),
        // NOTE: our own design; a newer link has a way to scroll that Bevy has no unit for.
        _ => return,
    };
    let Some(window) = view::window(world) else {
        return;
    };
    let (x, y) = (-by.x(), -by.y());
    // The app does not say when a touchpad starts and stops. Bevy takes this from a wheel too.
    let phase = TouchPhase::Moved;
    let event = MouseWheel {
        unit,
        x,
        y,
        window,
        phase,
    };
    write(world, WindowEvent::MouseWheel(event));
    pick(world, PointerAction::Scroll { unit, x, y, phase });
}

/// Tells Bevy's picking what the pointer did, on the picture that the camera draws.
fn pick(world: &mut World, action: PointerAction) {
    let Some(position) = world.resource::<Held>().pointer else {
        return;
    };
    let Some((_, scale)) = window_and_scale(world) else {
        return;
    };
    if let Some(target) = world.resource::<View>().picking_target() {
        let location = Location {
            target,
            position: position / scale,
        };
        world.write_message(PointerInput::new(PointerId::Mouse, location, action));
    }
}

fn window_and_scale(world: &mut World) -> Option<(Entity, f32)> {
    let entity = view::window(world)?;
    let window = world.get::<Window>(entity)?;
    Some((entity, window.scale_factor()))
}
