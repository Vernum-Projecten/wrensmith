// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// So many rounds in a row without anything to do mean that nothing goes on. What was loaded gets its
/// place in the first of them, and Bevy may need another one to look at it.
const CALM: u8 = 5;

/// Finds out when nothing goes on in the view any more, however long a round or a picture takes.
#[derive(Debug, Default)]
pub(super) struct Still {
    calm: u8,
    told: bool,
}

impl Still {
    /// Notes a round, and says once when the view became still. The app has every picture then.
    pub(super) const fn note(&mut self, is_calm: bool, has_all: bool) -> bool {
        if !is_calm {
            (self.calm, self.told) = (0, false);
            return false;
        }
        self.calm = self.calm.saturating_add(1);
        let is_new = self.calm >= CALM && has_all && !self.told;
        self.told |= is_new;
        is_new
    }
}

#[cfg(test)]
mod tests {
    use super::{CALM, Still};

    #[test]
    fn it_is_told_once_after_enough_rounds() {
        let mut still = Still::default();
        for _ in 0..3 {
            assert!(!still.note(false, true));
            for _ in 1..CALM {
                assert!(!still.note(true, true));
            }
            assert!(still.note(true, true));
            for _ in 0..1000 {
                assert!(!still.note(true, true));
            }
        }
    }

    #[test]
    fn a_picture_on_its_way_is_waited_for() {
        let mut still = Still::default();
        for _ in 0..1000 {
            assert!(!still.note(true, false));
        }
        assert!(still.note(true, true));
    }
}
