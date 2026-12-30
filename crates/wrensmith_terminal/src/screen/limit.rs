// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// The longest text that a sequence for the system (OSC) may have. All 256 colors of a palette in
/// one sequence take less than half of it.
const LONGEST: usize = 16 * 1024;

const ESCAPE: u8 = 0x1b;
const CANCEL: u8 = 0x18;
const SUBSTITUTE: u8 = 0x1a;
const BELL: u8 = 0x07;

#[derive(Clone, Copy, Default)]
enum Place {
    #[default]
    Outside,
    AfterEscape,
    /// In a sequence that has this many bytes so far.
    Inside(usize),
}

/// Cuts a sequence for the system that has no end, before the parser keeps all of it.
///
/// The parser waits for the end, and has no limit of its own. The other kinds of sequences have
/// one, or their text is not kept.
#[derive(Default)]
pub(super) struct Limiter {
    place: Place,
}

impl Limiter {
    /// Gives the parts that may go on to `pass`.
    pub(super) fn feed(&mut self, bytes: &[u8], mut pass: impl FnMut(&[u8])) {
        let mut rest = bytes;
        while !rest.is_empty() {
            rest = match self.place {
                Place::Outside => self.outside(rest, &mut pass),
                Place::AfterEscape => {
                    let (first, after) = rest.split_at(1);
                    self.place = match first {
                        [b']'] => Place::Inside(0),
                        [ESCAPE] => Place::AfterEscape,
                        _ => Place::Outside,
                    };
                    pass(first);
                    after
                }
                Place::Inside(so_far) => self.inside(rest, so_far, &mut pass),
            };
        }
    }

    fn outside<'a>(&mut self, bytes: &'a [u8], pass: &mut impl FnMut(&[u8])) -> &'a [u8] {
        let end = bytes
            .iter()
            .position(|byte| *byte == ESCAPE)
            .map_or(bytes.len(), |at| {
                self.place = Place::AfterEscape;
                at.saturating_add(1)
            });
        let (now, after) = bytes.split_at(end);
        pass(now);
        after
    }

    fn inside<'a>(
        &mut self,
        bytes: &'a [u8],
        so_far: usize,
        pass: &mut impl FnMut(&[u8]),
    ) -> &'a [u8] {
        let is_end = |byte: &u8| matches!(*byte, ESCAPE | CANCEL | SUBSTITUTE | BELL);
        let end = bytes.iter().position(is_end);
        let (text, after) = bytes.split_at(end.unwrap_or(bytes.len()));
        let room = LONGEST.saturating_sub(so_far).min(text.len());
        pass(text.get(..room).unwrap_or_default());
        self.place = Place::Inside(so_far.saturating_add(room));
        let Some((last, after)) = after.split_first() else {
            return after;
        };
        self.place = if *last == ESCAPE {
            Place::AfterEscape
        } else {
            Place::Outside
        };
        pass(&[*last]);
        after
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passed(parts: &[&[u8]]) -> Vec<u8> {
        let mut limiter = Limiter::default();
        let mut passed = Vec::new();
        for part in parts {
            limiter.feed(part, |bytes| passed.extend_from_slice(bytes));
        }
        passed
    }

    #[test]
    fn a_sequence_without_an_end_is_cut_and_the_rest_goes_on() {
        let long = vec![b'a'; LONGEST * 3];
        let after = passed(&[b"one\x1b", b"]2;", &long, &long, b"\x07two\x1b[0m"]);
        assert_eq!(after.len(), "one\x1b]\x07two\x1b[0m".len() + LONGEST);
        assert!(after.ends_with(b"aaa\x07two\x1b[0m"));
    }

    #[test]
    fn everything_else_stays_as_it_is() {
        let text =
            b"\x1b]8;;https://a.example\x1b\\link\x1b]8;;\x1b\\ \x1b\x1b]2;t\x18 \xf0\x9f\x98\x80";
        assert_eq!(passed(&[text]), text);
        let single: Vec<&[u8]> = text.chunks(1).collect();
        assert_eq!(passed(&single), text);
    }
}
