// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Texts in quotes and names, by the rules of the file reader of Bevy.

use std::borrow::Cow;

/// Whether a text can stand behind `#`, as in `#Door`. Only the editor needs this.
#[must_use]
pub fn is_name(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(starts_name)
        && letters.all(continues_name)
        && !matches!(text, "true" | "false")
}

pub(crate) fn starts_name(letter: char) -> bool {
    letter == '_' || unicode_ident::is_xid_start(letter)
}

pub(crate) fn continues_name(letter: char) -> bool {
    unicode_ident::is_xid_continue(letter)
}

/// Reads what a text in quotes says. Takes the text without its quotes.
///
/// `\u{41}` stays as it is written, because the file reader of Bevy does not know it.
pub(crate) fn unquote(inside: &str) -> Cow<'_, str> {
    if !inside.contains('\\') {
        return Cow::Borrowed(inside);
    }
    let mut out = String::with_capacity(inside.len());
    let mut rest = inside;
    while let Some((before, after)) = rest.split_once('\\') {
        out.push_str(before);
        let mut letters = after.chars();
        match letters.next() {
            None => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some(same @ ('\\' | '"')) => out.push(same),
            Some('x') => {
                let hex = letters.as_str();
                let byte = hex.get(..2).map(|hex| u8::from_str_radix(hex, 16));
                if let Some(Ok(byte)) = byte {
                    out.push(char::from(byte));
                    rest = hex.get(2..).unwrap_or_default();
                    continue;
                }
                out.push_str("\\x");
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
        rest = letters.as_str();
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Writes a text with quotes around it, so that reading it returns the same. Only the editor needs
/// this.
#[must_use]
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for letter in text.chars() {
        match letter {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            '\x01'..='\x1f' | '\x7f' => {
                out.push_str("\\x");
                let number = u32::from(letter);
                for half in [number >> 4, number & 0xf] {
                    out.extend(char::from_digit(half, 16));
                }
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn escapes_mean_what_they_mean_to_bevy() {
        assert_eq!(unquote(r"a\n\t\x41\q\u{41}"), "a\n\tA\\q\\u{41}");
        assert_eq!(unquote(r"\xzz \x4"), r"\xzz \x4");
        assert_eq!(unquote("\\xé"), "\\xé");
    }

    #[test]
    fn a_name_is_one_word() {
        for name in ["Door", "_", "door_2", "Tür", "true_north"] {
            assert!(is_name(name), "{name}");
        }
        for text in ["", "Main Camera", "2nd", "a-b", "true", "a\u{202e}"] {
            assert!(!is_name(text), "{text}");
        }
    }

    proptest! {
        #[test]
        fn what_is_quoted_comes_back(text: String) {
            let quoted = quote(&text);
            let inside = quoted.strip_prefix('"').and_then(|text| text.strip_suffix('"'));
            prop_assert_eq!(inside.map(unquote), Some(text.into()));
        }
    }
}
