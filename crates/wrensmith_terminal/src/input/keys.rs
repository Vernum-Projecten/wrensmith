// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::{Keystroke, Modifiers};

use crate::screen::Modes;

/// Says who gets a key while the terminal has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Belongs {
    /// The commands of the app come first. The program gets the key when there is none.
    App,
    /// The program gets it, also when the app has a command for it.
    Program,
    /// It becomes text, maybe with the next key or a window of the system.
    Text,
}

/// Decides who gets a key.
///
/// `option_types` says that Option writes signs, as everywhere on macOS.
pub(crate) fn belongs(key: &Keystroke, option_types: bool) -> Belongs {
    let Modifiers {
        control,
        alt,
        shift,
        platform,
        ..
    } = key.modifiers;
    if platform || key.is_modifier_key() {
        return Belongs::App;
    }
    match key.key.as_str() {
        // These two always lead out of the terminal.
        "f6" | "escape" if shift && !control && !alt => return Belongs::App,
        "pageup" | "pagedown" | "home" | "end" if shift && !control && !alt => {
            return Belongs::App;
        }
        "pageup" | "pagedown" | "tab" if control && !alt => return Belongs::App,
        "insert" if shift != control && !alt => return Belongs::App,
        _ => {}
    }
    // No program of a terminal can tell these from the same key without Shift, so every terminal
    // on Windows and Linux uses them for itself.
    if control && shift && !alt && !cfg!(target_os = "macos") {
        return Belongs::App;
    }
    let types = key.key_char.is_some() || key.key.chars().count() == 1 || key.key == "space";
    let is_text = types && !matches!(key.key.as_str(), "enter" | "tab" | "escape" | "backspace");
    // AltGr of Windows looks like Ctrl and Alt together.
    let writes = match (control, alt) {
        (false, false) => true,
        (true, false) => false,
        (false, true) => option_types || is_dead(key),
        (true, true) => key.key_char.is_some(),
    };
    if is_text && writes {
        Belongs::Text
    } else {
        Belongs::Program
    }
}

/// Says whether a key with Alt writes a sign that is not on the key, such as `@` on some keyboards.
fn is_dead(key: &Keystroke) -> bool {
    cfg!(not(target_os = "macos"))
        && key
            .key_char
            .as_ref()
            .is_some_and(|sign| !sign.eq_ignore_ascii_case(&key.key) && !key.modifiers.shift)
}

/// Returns what a terminal sends for a key, or `None` for a key that means nothing there.
///
/// The forms are those of `xterm`. A program that asks for it can also tell keys apart that look
/// the same there, such as Tab and Ctrl+I.
/// <https://invisible-island.net/xterm/ctlseqs/ctlseqs.html>
/// <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>
pub(crate) fn bytes_of(key: &Keystroke, modes: Modes) -> Option<Vec<u8>> {
    let pressed = pressed(key.modifiers);
    if let Some(sequence) = moving(&key.key, pressed, modes) {
        return Some(sequence.into_bytes());
    }
    let (number, plain): (u32, &[u8]) = match key.key.as_str() {
        "enter" => (13, b"\r"),
        "tab" if key.modifiers.shift => (9, b"\x1b[Z"),
        "tab" => (9, b"\t"),
        "backspace" if key.modifiers.control => (127, b"\x08"),
        "backspace" => (127, b"\x7f"),
        "escape" => (27, b"\x1b"),
        _ => return sign(key, pressed, modes),
    };
    let is_clear = pressed == 1 && number != 27;
    if modes.tells_keys_apart() && !is_clear {
        return Some(apart(number, pressed));
    }
    Some(with_alt(key.modifiers.alt, plain))
}

/// Returns the number that stands for the modifiers. It begins at 1.
fn pressed(modifiers: Modifiers) -> u8 {
    [
        (modifiers.shift, 1),
        (modifiers.alt, 2),
        (modifiers.control, 4),
    ]
    .into_iter()
    .filter(|(is_down, _)| *is_down)
    .map(|(_, number)| number)
    .sum::<u8>()
    .saturating_add(1)
}

fn apart(number: u32, pressed: u8) -> Vec<u8> {
    if pressed == 1 {
        format!("\x1b[{number}u").into_bytes()
    } else {
        format!("\x1b[{number};{pressed}u").into_bytes()
    }
}

fn with_alt(alt: bool, bytes: &[u8]) -> Vec<u8> {
    let escape: &[u8] = if alt { b"\x1b" } else { b"" };
    [escape, bytes].concat()
}

/// Returns the sequence of an arrow, of a key around them or of a function key.
fn moving(key: &str, pressed: u8, modes: Modes) -> Option<String> {
    let letter = match key {
        "up" => 'A',
        "down" => 'B',
        "right" => 'C',
        "left" => 'D',
        "end" => 'F',
        "home" => 'H',
        "f1" => 'P',
        "f2" => 'Q',
        "f3" => 'R',
        "f4" => 'S',
        _ => return numbered(key, pressed),
    };
    // A program that tells keys apart takes the R of F3 for the place of the cursor.
    if key == "f3" && modes.tells_keys_apart() {
        return Some(tilde(13, pressed));
    }
    Some(match (pressed, key.starts_with('f')) {
        (1, true) => format!("\x1bO{letter}"),
        (1, false) if modes.has_program_arrows() => format!("\x1bO{letter}"),
        (1, false) => format!("\x1b[{letter}"),
        _ => format!("\x1b[1;{pressed}{letter}"),
    })
}

fn numbered(key: &str, pressed: u8) -> Option<String> {
    let number = match key {
        "insert" => 2,
        "delete" => 3,
        "pageup" => 5,
        "pagedown" => 6,
        "f5" => 15,
        "f6" => 17,
        "f7" => 18,
        "f8" => 19,
        "f9" => 20,
        "f10" => 21,
        "f11" => 23,
        "f12" => 24,
        "f13" => 25,
        "f14" => 26,
        "f15" => 28,
        "f16" => 29,
        "f17" => 31,
        "f18" => 32,
        "f19" => 33,
        "f20" => 34,
        _ => return None,
    };
    Some(tilde(number, pressed))
}

fn tilde(number: u8, pressed: u8) -> String {
    if pressed == 1 {
        format!("\x1b[{number}~")
    } else {
        format!("\x1b[{number};{pressed}~")
    }
}

/// Returns what a sign sends together with Ctrl or Alt.
fn sign(key: &Keystroke, pressed: u8, modes: Modes) -> Option<Vec<u8>> {
    let mut signs = key.key.chars();
    let sign = match (signs.next(), signs.next()) {
        (Some(sign), None) => sign,
        _ if key.key == "space" => ' ',
        _ => return None,
    };
    let Modifiers {
        control,
        alt,
        shift,
        ..
    } = key.modifiers;
    if modes.tells_keys_apart() && (control || alt) {
        return Some(apart(sign.into(), pressed));
    }
    if control {
        return Some(with_alt(alt, &[with_control(sign)?]));
    }
    let typed = key
        .key_char
        .as_ref()
        .filter(|_| !alt || cfg!(not(target_os = "macos")))
        .cloned()
        .unwrap_or_else(|| {
            if shift {
                sign.to_uppercase().collect()
            } else {
                sign.to_string()
            }
        });
    Some(with_alt(alt, typed.as_bytes()))
}

/// Returns the control character of a key, as a keyboard of a VT220 has them.
///
/// <https://vt100.net/docs/vt220-rm/chapter3.html#T3-5>
fn with_control(sign: char) -> Option<u8> {
    let sign = u8::try_from(sign).ok()?;
    match sign.to_ascii_lowercase() {
        letter @ b'a'..=b'z' => Some(letter & 0x1f),
        b' ' | b'@' | b'2' => Some(0),
        b'[' | b'3' => Some(0x1b),
        b'\\' | b'4' => Some(0x1c),
        b']' | b'5' => Some(0x1d),
        b'^' | b'6' => Some(0x1e),
        b'_' | b'-' | b'/' | b'7' => Some(0x1f),
        b'8' | b'?' => Some(0x7f),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::for_tests;
    use crate::screen::Screen;

    fn modes(asked: &str) -> Modes {
        let size = wrensmith_process::TerminalSize {
            columns: 9,
            lines: 2,
            width: 0,
            height: 0,
        };
        let mut screen = Screen::new(size, for_tests());
        screen.feed(asked.as_bytes());
        screen.modes()
    }

    fn sends(key: &'static str, asked: &str) -> String {
        let key = Keystroke::parse(key).unwrap();
        String::from_utf8(bytes_of(&key, modes(asked)).unwrap_or_default()).unwrap()
    }

    #[test]
    fn keys_send_what_xterm_sends() {
        for (key, wanted) in [
            ("up", "\x1b[A"),
            ("shift-up", "\x1b[1;2A"),
            ("ctrl-left", "\x1b[1;5D"),
            ("alt-right", "\x1b[1;3C"),
            ("home", "\x1b[H"),
            ("end", "\x1b[F"),
            ("delete", "\x1b[3~"),
            ("ctrl-delete", "\x1b[3;5~"),
            ("pageup", "\x1b[5~"),
            ("f1", "\x1bOP"),
            ("shift-f1", "\x1b[1;2P"),
            ("f5", "\x1b[15~"),
            ("f12", "\x1b[24~"),
            ("enter", "\r"),
            ("shift-enter", "\r"),
            ("alt-enter", "\x1b\r"),
            ("tab", "\t"),
            ("shift-tab", "\x1b[Z"),
            ("backspace", "\x7f"),
            ("ctrl-backspace", "\x08"),
            ("alt-backspace", "\x1b\x7f"),
            ("escape", "\x1b"),
            ("ctrl-c", "\x03"),
            ("ctrl-space", "\0"),
            ("ctrl-[", "\x1b"),
            ("ctrl-/", "\x1f"),
            ("ctrl-alt-c", "\x1b\x03"),
            ("alt-b", "\x1bb"),
            ("alt-shift-b", "\x1bB"),
            ("ctrl-é", ""),
        ] {
            assert_eq!(sends(key, ""), wanted, "{key}");
        }
    }

    #[test]
    fn a_program_that_fills_the_screen_can_ask_for_other_arrows() {
        assert_eq!(sends("up", "\x1b[?1h"), "\x1bOA");
        assert_eq!(sends("home", "\x1b[?1h"), "\x1bOH");
        assert_eq!(sends("ctrl-up", "\x1b[?1h"), "\x1b[1;5A");
    }

    #[test]
    fn a_program_can_ask_to_tell_every_key_apart() {
        for (key, wanted) in [
            ("escape", "\x1b[27u"),
            ("enter", "\r"),
            ("shift-enter", "\x1b[13;2u"),
            ("tab", "\t"),
            ("shift-tab", "\x1b[9;2u"),
            ("ctrl-i", "\x1b[105;5u"),
            ("alt-b", "\x1b[98;3u"),
            ("ctrl-space", "\x1b[32;5u"),
            ("backspace", "\x7f"),
            ("up", "\x1b[A"),
            ("f3", "\x1b[13~"),
        ] {
            assert_eq!(sends(key, "\x1b[>1u"), wanted, "{key}");
        }
    }

    #[test]
    fn the_program_gets_what_it_needs_and_the_app_keeps_the_way_out() {
        let who = |key: &'static str| belongs(&Keystroke::parse(key).unwrap(), true);
        for key in [
            "ctrl-c",
            "ctrl-p",
            "tab",
            "escape",
            "f6",
            "up",
            "ctrl-left",
            "shift-tab",
        ] {
            assert_eq!(who(key), Belongs::Program, "{key}");
        }
        for key in [
            "shift-f6",
            "shift-escape",
            "ctrl-pagedown",
            "shift-pageup",
            "ctrl-tab",
            "shift-insert",
        ] {
            assert_eq!(who(key), Belongs::App, "{key}");
        }
        for key in ["a", "shift-a", "space", "alt-s"] {
            assert_eq!(who(key), Belongs::Text, "{key}");
        }
        let alt = Keystroke::parse("alt-s").unwrap();
        assert_eq!(belongs(&alt, false), Belongs::Program);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(who("ctrl-shift-p"), Belongs::App);
        #[cfg(target_os = "macos")]
        assert_eq!(who("cmd-c"), Belongs::App);
    }

    #[test]
    fn the_key_that_writes_an_at_sign_writes_it() {
        let mut key = Keystroke::parse("ctrl-alt-q").unwrap();
        assert_eq!(belongs(&key, false), Belongs::Program);
        key.key_char = Some("@".into());
        assert_eq!(belongs(&key, false), Belongs::Text);
    }
}
