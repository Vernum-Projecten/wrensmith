// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::str;

/// Turns bytes into text, also when a character arrives in two parts.
///
/// Bytes that are no text become the sign U+FFFD, the same way as in
/// [`String::from_utf8_lossy`].
#[derive(Debug, Default)]
pub(super) struct Joiner {
    /// The first bytes of a character whose rest has not arrived.
    waiting: Vec<u8>,
}

impl Joiner {
    /// Returns the text of all complete characters so far.
    pub(super) fn add(&mut self, bytes: &[u8]) -> String {
        self.waiting.extend_from_slice(bytes);
        let whole = complete_length(&self.waiting);
        let rest = self.waiting.split_off(whole);
        let text = String::from_utf8_lossy(&self.waiting).into_owned();
        self.waiting = rest;
        text
    }

    /// Returns what is left when no more bytes come.
    pub(super) fn finish(&mut self) -> String {
        let text = String::from_utf8_lossy(&self.waiting).into_owned();
        self.waiting.clear();
        text
    }

    pub(super) fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Forgets the start of a character, because the bytes behind it were lost.
    pub(super) fn forget(&mut self) {
        self.waiting.clear();
    }
}

/// Returns how many bytes come before a character that is not complete yet.
fn complete_length(bytes: &[u8]) -> usize {
    let mut begin = 0;
    while let Some(part) = bytes.get(begin..) {
        let Err(error) = str::from_utf8(part) else {
            break;
        };
        let good = begin + error.valid_up_to();
        match error.error_len() {
            Some(wrong) => begin = good + wrong,
            None => return good,
        }
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_character_in_two_parts_is_put_together() {
        let mut joiner = Joiner::default();
        let bytes = "né€🎮".as_bytes();
        let mut text = String::new();
        for byte in bytes {
            text.push_str(&joiner.add(&[*byte]));
        }
        assert_eq!(text, "né€🎮");
        assert_eq!(joiner.finish(), "");
    }

    #[test]
    fn half_a_character_at_the_end_shows_as_unknown() {
        let mut joiner = Joiner::default();
        assert_eq!(joiner.add(b"ok\xe2\x82"), "ok");
        assert_eq!(joiner.finish(), "\u{fffd}");
    }

    proptest! {
        #[test]
        fn where_the_bytes_are_cut_makes_no_difference(
            bytes in prop_oneof![
                prop::collection::vec(any::<u8>(), 0..60),
                ".{0,20}".prop_map(String::into_bytes),
            ],
            size in 1_usize..7,
        ) {
            let mut joiner = Joiner::default();
            let mut text: String = bytes.chunks(size).map(|part| joiner.add(part)).collect();
            text.push_str(&joiner.finish());
            prop_assert_eq!(text, String::from_utf8_lossy(&bytes));
        }
    }
}
