// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::world::World;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key as Meaning, KeyCode, KeyboardInput, NativeKeyCode};
use bevy::window::WindowEvent;
use wrensmith_link::message::{Key, Modifiers, NamedKey};

use super::{Held, write};
use crate::view;

/// A key as Bevy knows it: where it is on the keyboard, and what it means.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pressed {
    place: KeyCode,
    meaning: Meaning,
}

impl Pressed {
    const fn is_modifier(&self) -> bool {
        matches!(
            self.meaning,
            Meaning::Control | Meaning::Alt | Meaning::Shift | Meaning::Super
        )
    }

    /// Whether both are the same key. A key can mean something else when Shift came or went.
    fn is_same_key(&self, other: &Self) -> bool {
        match self.place {
            KeyCode::Unidentified(_) => self.meaning == other.meaning,
            place => place == other.place,
        }
    }
}

/// F1 to F35, in their order.
const FUNCTION_KEYS: [Pressed; 35] = {
    macro_rules! keys {
        ($($key:ident)*) => {
            [$(Pressed { place: KeyCode::$key, meaning: Meaning::$key }),*]
        };
    }
    keys! {
        F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 F13 F14 F15 F16 F17 F18
        F19 F20 F21 F22 F23 F24 F25 F26 F27 F28 F29 F30 F31 F32 F33 F34 F35
    }
};

/// Presses or releases a key.
pub(super) fn key(world: &mut World, key: Key, down: bool, again: bool) {
    let Some(key) = find(key) else {
        return;
    };
    let keys = &mut world.resource_mut::<Held>().keys;
    let at = keys.iter().position(|other| other.is_same_key(&key));
    match (at, down) {
        (Some(_), true) => send(world, key, true, again),
        (None, true) => {
            keys.push(key.clone());
            send(world, key, true, again);
        }
        (Some(at), false) => {
            let key = keys.remove(at);
            send(world, key, false, false);
        }
        // It was released already, with everything else.
        (None, false) => {}
    }
}

/// Presses and releases modifier keys until the ones in `down` are down. The app does not know on
/// which side of the keyboard, so it is always the left one.
pub(super) fn modifiers(world: &mut World, down: Modifiers) {
    let all = [
        (KeyCode::ControlLeft, Meaning::Control, down.control),
        (KeyCode::AltLeft, Meaning::Alt, down.alt),
        (KeyCode::ShiftLeft, Meaning::Shift, down.shift),
        (KeyCode::SuperLeft, Meaning::Super, down.platform),
    ];
    for (place, meaning, down) in all {
        let key = Pressed { place, meaning };
        let keys = &mut world.resource_mut::<Held>().keys;
        if keys.contains(&key) == down {
            continue;
        }
        if down {
            keys.push(key.clone());
        } else {
            keys.retain(|other| *other != key);
        }
        send(world, key, down, false);
    }
}

/// Releases every key that is down, except the modifiers.
pub(super) fn release_typed(world: &mut World) {
    let keys = std::mem::take(&mut world.resource_mut::<Held>().keys);
    let (modifiers, typed) = keys.into_iter().partition(Pressed::is_modifier);
    world.resource_mut::<Held>().keys = modifiers;
    let typed: Vec<Pressed> = typed;
    for key in typed {
        send(world, key, false, false);
    }
}

/// Releases every key that is down.
pub(super) fn release_all(world: &mut World) {
    for key in std::mem::take(&mut world.resource_mut::<Held>().keys) {
        send(world, key, false, false);
    }
}

fn send(world: &mut World, key: Pressed, down: bool, repeat: bool) {
    let Some(window) = view::window(world) else {
        return;
    };
    let text = match &key.meaning {
        Meaning::Character(sign) if down => Some(sign.clone()),
        _ => None,
    };
    let state = if down {
        ButtonState::Pressed
    } else {
        ButtonState::Released
    };
    let event = KeyboardInput {
        key_code: key.place,
        logical_key: key.meaning,
        state,
        text,
        repeat,
        window,
    };
    write(world, WindowEvent::KeyboardInput(event));
}

fn find(key: Key) -> Option<Pressed> {
    let (place, meaning) = match key {
        Key::Sign(sign) => {
            let meaning = Meaning::Character(sign.to_string().into());
            (place_of(sign), meaning)
        }
        Key::Function(number) => {
            let index = usize::from(number).checked_sub(1)?;
            return FUNCTION_KEYS.get(index).cloned();
        }
        Key::Named(key) => named(key)?,
        // NOTE: our own design; a newer link has a kind of key that this engine cannot know.
        _ => return None,
    };
    Some(Pressed { place, meaning })
}

fn named(key: NamedKey) -> Option<(KeyCode, Meaning)> {
    Some(match key {
        NamedKey::Space => (KeyCode::Space, Meaning::Space),
        NamedKey::Enter => (KeyCode::Enter, Meaning::Enter),
        NamedKey::Tab => (KeyCode::Tab, Meaning::Tab),
        NamedKey::Backspace => (KeyCode::Backspace, Meaning::Backspace),
        NamedKey::Delete => (KeyCode::Delete, Meaning::Delete),
        NamedKey::Escape => (KeyCode::Escape, Meaning::Escape),
        NamedKey::Insert => (KeyCode::Insert, Meaning::Insert),
        NamedKey::Home => (KeyCode::Home, Meaning::Home),
        NamedKey::End => (KeyCode::End, Meaning::End),
        NamedKey::PageUp => (KeyCode::PageUp, Meaning::PageUp),
        NamedKey::PageDown => (KeyCode::PageDown, Meaning::PageDown),
        NamedKey::Left => (KeyCode::ArrowLeft, Meaning::ArrowLeft),
        NamedKey::Right => (KeyCode::ArrowRight, Meaning::ArrowRight),
        NamedKey::Up => (KeyCode::ArrowUp, Meaning::ArrowUp),
        NamedKey::Down => (KeyCode::ArrowDown, Meaning::ArrowDown),
        NamedKey::Menu => (KeyCode::ContextMenu, Meaning::ContextMenu),
        NamedKey::Back => (KeyCode::BrowserBack, Meaning::BrowserBack),
        NamedKey::Forward => (KeyCode::BrowserForward, Meaning::BrowserForward),
        // NOTE: our own design; a newer link has a key that this engine cannot know.
        _ => return None,
    })
}

/// Finds the place where an American keyboard has this sign, with or without Shift.
///
/// The app knows only what stands on a key. So on a French keyboard, the places of W, A, S and D
/// are not beside each other. A sign that an American keyboard does not have has no known place.
fn place_of(sign: char) -> KeyCode {
    match sign {
        'a' => KeyCode::KeyA,
        'b' => KeyCode::KeyB,
        'c' => KeyCode::KeyC,
        'd' => KeyCode::KeyD,
        'e' => KeyCode::KeyE,
        'f' => KeyCode::KeyF,
        'g' => KeyCode::KeyG,
        'h' => KeyCode::KeyH,
        'i' => KeyCode::KeyI,
        'j' => KeyCode::KeyJ,
        'k' => KeyCode::KeyK,
        'l' => KeyCode::KeyL,
        'm' => KeyCode::KeyM,
        'n' => KeyCode::KeyN,
        'o' => KeyCode::KeyO,
        'p' => KeyCode::KeyP,
        'q' => KeyCode::KeyQ,
        'r' => KeyCode::KeyR,
        's' => KeyCode::KeyS,
        't' => KeyCode::KeyT,
        'u' => KeyCode::KeyU,
        'v' => KeyCode::KeyV,
        'w' => KeyCode::KeyW,
        'x' => KeyCode::KeyX,
        'y' => KeyCode::KeyY,
        'z' => KeyCode::KeyZ,
        '0' | ')' => KeyCode::Digit0,
        '1' | '!' => KeyCode::Digit1,
        '2' | '@' => KeyCode::Digit2,
        '3' | '#' => KeyCode::Digit3,
        '4' | '$' => KeyCode::Digit4,
        '5' | '%' => KeyCode::Digit5,
        '6' | '^' => KeyCode::Digit6,
        '7' | '&' => KeyCode::Digit7,
        '8' | '*' => KeyCode::Digit8,
        '9' | '(' => KeyCode::Digit9,
        '`' | '~' => KeyCode::Backquote,
        '-' | '_' => KeyCode::Minus,
        '=' | '+' => KeyCode::Equal,
        '[' | '{' => KeyCode::BracketLeft,
        ']' | '}' => KeyCode::BracketRight,
        '\\' | '|' => KeyCode::Backslash,
        ';' | ':' => KeyCode::Semicolon,
        '\'' | '"' => KeyCode::Quote,
        ',' | '<' => KeyCode::Comma,
        '.' | '>' => KeyCode::Period,
        '/' | '?' => KeyCode::Slash,
        _ => KeyCode::Unidentified(NativeKeyCode::Unidentified),
    }
}
