// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the user does in the view, as the events that Bevy gets from a real window.
//!
//! `bevy_winit` writes each event twice, once by itself and once in a list of all events of the
//! window, and so does [`write`]. The pointer of Bevy's picking comes from here too, because
//! Bevy would put it on the window, and the camera draws into a picture.

mod keys;
mod pointer;
#[cfg(test)]
mod tests;

use bevy::app::{App, Plugin};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::input::keyboard::KeyboardFocusLost;
use bevy::input::mouse::MouseButton;
use bevy::math::Vec2;
use bevy::picking::input::PointerInputSettings;
use bevy::window::{Ime, Window, WindowEvent, WindowFocused};
use wrensmith_link::message::Input;

use crate::pace::Redraw;
use crate::view;
use keys::Pressed;

pub(crate) struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Held>()
            .insert_resource(PointerInputSettings {
                is_touch_enabled: false,
                is_mouse_enabled: false,
            });
    }
}

/// What is down now, and where the pointer is.
#[derive(Debug, Default, Resource)]
struct Held {
    keys: Vec<Pressed>,
    buttons: Vec<MouseButton>,
    /// In pixels of the picture. There is none while the pointer is outside.
    pointer: Option<Vec2>,
}

/// Gives Bevy one input, before the systems of this round run.
pub(crate) fn give(world: &mut World, input: &Input) {
    // Whether a move of the pointer shows is up to what it moves over.
    let mut redraw = world.resource_mut::<Redraw>();
    match input {
        Input::PointerMoved { .. } | Input::PointerLeft {} => redraw.keep_message(),
        _ => redraw.ask(),
    }
    match input {
        Input::View { size } => view::resize(world, *size),
        Input::PointerMoved { to } => pointer::moved(world, Vec2::new(to.x(), to.y())),
        Input::PointerLeft {} => pointer::left(world),
        Input::Button { button, down } => pointer::button(world, *button, *down),
        Input::Wheel { by } => pointer::wheel(world, *by),
        Input::Key { key, down, again } => keys::key(world, *key, *down, *again),
        Input::Modifiers { down } => keys::modifiers(world, *down),
        Input::Text { text } => typed(world, text.as_str()),
        Input::Focus { has } => focus(world, *has),
        Input::AllReleased {} => {
            // The app sends the modifiers itself when they changed. Without that they are as they
            // were, and `KeyboardFocusLost` would release them in Bevy too.
            keys::release_typed(world);
            pointer::release_buttons(world);
        }
        // NOTE: our own design; a newer link has an input that this engine cannot know.
        _ => {}
    }
}

/// Writes an event as `bevy_winit` does: by itself, and in the list of the window.
pub(crate) fn write(world: &mut World, event: WindowEvent) {
    match event.clone() {
        WindowEvent::CursorEntered(event) => {
            world.write_message(event);
        }
        WindowEvent::CursorLeft(event) => {
            world.write_message(event);
        }
        WindowEvent::CursorMoved(event) => {
            world.write_message(event);
        }
        WindowEvent::Ime(event) => {
            world.write_message(event);
        }
        WindowEvent::KeyboardFocusLost(event) => {
            world.write_message(event);
        }
        WindowEvent::KeyboardInput(event) => {
            world.write_message(event);
        }
        WindowEvent::MouseButtonInput(event) => {
            world.write_message(event);
        }
        WindowEvent::MouseMotion(event) => {
            world.write_message(event);
        }
        WindowEvent::MouseWheel(event) => {
            world.write_message(event);
        }
        WindowEvent::WindowBackendScaleFactorChanged(event) => {
            world.write_message(event);
        }
        WindowEvent::WindowFocused(event) => {
            world.write_message(event);
        }
        WindowEvent::WindowResized(event) => {
            world.write_message(event);
        }
        WindowEvent::WindowScaleFactorChanged(event) => {
            world.write_message(event);
        }
        // A window without a screen has no other events.
        _ => {}
    }
    world.write_message(event);
}

/// Gives a text that was typed. The keys come beside it, as with an input method.
fn typed(world: &mut World, text: &str) {
    if let Some(window) = view::window(world) {
        let value = text.to_owned();
        write(world, WindowEvent::Ime(Ime::Commit { window, value }));
    }
}

fn focus(world: &mut World, focused: bool) {
    let Some(entity) = view::window(world) else {
        return;
    };
    if let Some(mut window) = world.get_mut::<Window>(entity) {
        window.focused = focused;
    }
    let event = WindowFocused {
        window: entity,
        focused,
    };
    write(world, WindowEvent::WindowFocused(event));
    if !focused {
        release_keys(world);
    }
}

/// Releases every key one by one, and says that the keyboard is gone, as Bevy does for a window
/// that loses it.
fn release_keys(world: &mut World) {
    keys::release_all(world);
    write(world, WindowEvent::KeyboardFocusLost(KeyboardFocusLost));
}
