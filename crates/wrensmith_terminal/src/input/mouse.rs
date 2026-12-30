// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::Modifiers;

use crate::screen::{Modes, Place};

/// Is what a program can hear of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Left,
    Middle,
    Right,
    /// The mouse moves without a button.
    None,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

/// Says what happened with a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Movement {
    Pressed,
    Released,
    Moved,
}

/// Is one thing that a person did with the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mouse {
    pub(crate) button: Button,
    pub(crate) movement: Movement,
    pub(crate) place: Place,
    pub(crate) modifiers: Modifiers,
}

/// Returns what the program hears of it, or `None` when it did not ask for that.
///
/// <https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h2-Mouse-Tracking>
pub(crate) fn report(mouse: Mouse, modes: Modes) -> Option<Vec<u8>> {
    let is_wanted = match (mouse.movement, mouse.button) {
        (Movement::Moved, Button::None) => modes.wants_moving(),
        (Movement::Moved, _) => modes.wants_dragging(),
        _ => modes.wants_mouse(),
    };
    if !is_wanted {
        return None;
    }
    let button: u16 = match mouse.button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::None => 3,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
        Button::WheelLeft => 66,
        Button::WheelRight => 67,
    };
    let with = [
        (mouse.modifiers.shift, 4),
        (mouse.modifiers.alt, 8),
        (mouse.modifiers.control, 16),
        (mouse.movement == Movement::Moved, 32),
    ];
    let with: u16 = with
        .into_iter()
        .filter(|(is_on, _)| *is_on)
        .map(|(_, number)| number)
        .sum();
    let column = u16::try_from(mouse.place.column).ok()?.checked_add(1)?;
    let line = u16::try_from(mouse.place.line).ok()?.checked_add(1)?;
    if modes.has_long_mouse_reports() {
        let end = if mouse.movement == Movement::Released {
            'm'
        } else {
            'M'
        };
        let button = button | with;
        return Some(format!("\x1b[<{button};{column};{line}{end}").into_bytes());
    }
    // The old forms do not say which button was released.
    let button = if mouse.movement == Movement::Released {
        3
    } else {
        button
    };
    let mut report = b"\x1b[M".to_vec();
    for number in [button | with, column, line] {
        let number = number.checked_add(32)?;
        if modes.has_wide_mouse_reports() {
            let sign = char::from_u32(number.into()).filter(|_| number < 0x800)?;
            report.extend_from_slice(sign.encode_utf8(&mut [0; 4]).as_bytes());
        } else {
            report.push(u8::try_from(number).ok()?);
        }
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::for_tests;
    use crate::screen::Screen;

    fn hears(asked: &str, button: Button, movement: Movement, column: usize) -> Option<Vec<u8>> {
        let size = wrensmith_process::TerminalSize {
            columns: 9,
            lines: 2,
            width: 0,
            height: 0,
        };
        let mut screen = Screen::new(size, for_tests());
        screen.feed(asked.as_bytes());
        let mouse = Mouse {
            button,
            movement,
            place: Place { line: 1, column },
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
        };
        report(mouse, screen.modes())
    }

    #[test]
    fn a_program_hears_what_it_asked_for() {
        let pressed = |asked| hears(asked, Button::Left, Movement::Pressed, 2);
        assert_eq!(pressed(""), None);
        assert_eq!(
            pressed("\x1b[?1000h").as_deref(),
            Some(&b"\x1b[M\x30#\""[..])
        );
        assert_eq!(
            pressed("\x1b[?1000h\x1b[?1006h").as_deref(),
            Some(&b"\x1b[<16;3;2M"[..])
        );
        let sgr = "\x1b[?1006h";
        let moved = |mode: &str, button| {
            hears(&format!("{mode}{sgr}"), button, Movement::Moved, 0).is_some()
        };
        assert!(!moved("\x1b[?1000h", Button::Left));
        assert!(moved("\x1b[?1002h", Button::Left) && !moved("\x1b[?1002h", Button::None));
        assert!(moved("\x1b[?1003h", Button::None));
        assert_eq!(
            hears(
                "\x1b[?1000h\x1b[?1006h",
                Button::Right,
                Movement::Released,
                0
            )
            .as_deref(),
            Some(&b"\x1b[<18;1;2m"[..])
        );
    }

    #[test]
    fn a_place_that_does_not_fit_is_not_told_wrong() {
        let far = |asked| hears(asked, Button::Left, Movement::Pressed, 300);
        assert_eq!(far("\x1b[?1000h"), None);
        assert!(far("\x1b[?1000h\x1b[?1005h").is_some());
        assert_eq!(
            far("\x1b[?1000h\x1b[?1006h").as_deref(),
            Some(&b"\x1b[<16;301;2M"[..])
        );
    }
}
