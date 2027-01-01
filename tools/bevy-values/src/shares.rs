// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cuts the list of parts into shares, so that a few computers can try it side by side.

/// One of the shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    /// Its number, from 1.
    number: usize,
    of: usize,
}

impl Share {
    /// All of it.
    pub const WHOLE: Self = Self { number: 1, of: 1 };

    /// Reads the number of the share and how many there are.
    pub fn read(words: &[&str]) -> Option<Self> {
        let [number, of] = words else {
            return None;
        };
        let (number, of) = (number.parse().ok()?, of.parse().ok()?);
        (1..=of).contains(&number).then_some(Self { number, of })
    }

    /// Says whether this is the share that also tries the planted mistakes.
    pub fn is_first(self) -> bool {
        self.number == 1
    }

    /// Returns what is in this share. They go round, so that heavy neighbours do not stand in the same one.
    pub fn take<T>(self, all: impl IntoIterator<Item = T>) -> Vec<T> {
        all.into_iter()
            .skip(self.number - 1)
            .step_by(self.of)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_that_is_not_there_is_refused() {
        for words in [
            ["0", "3"],
            ["4", "3"],
            ["1", "0"],
            ["one", "3"],
            ["-1", "3"],
        ] {
            assert_eq!(Share::read(&words), None, "{words:?}");
        }
        assert_eq!(Share::read(&["1"]), None);
        assert_eq!(Share::read(&["1", "1"]), Some(Share::WHOLE));
    }

    /// The shares together are the whole list, however long it is, and nothing is in two of them.
    #[test]
    fn everything_is_in_exactly_one_share() {
        for (long, of) in (0..300).flat_map(|long| (1..=7).map(move |of| (long, of))) {
            let shares = (1..=of).map(|number: usize| {
                let words = [number.to_string(), of.to_string()];
                let share = Share::read(&words.each_ref().map(String::as_str));
                share.expect("it is there")
            });
            let shares: Vec<Share> = shares.collect();
            assert_eq!(shares.iter().filter(|it| it.is_first()).count(), 1);
            let mut together: Vec<usize> = shares.iter().flat_map(|it| it.take(0..long)).collect();
            together.sort_unstable();
            assert!(together.into_iter().eq(0..long), "{long} in {of} shares");
        }
    }
}
