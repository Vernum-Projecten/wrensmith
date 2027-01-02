// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which lines of a text are in its new one too.

/// The most lines between the first and the last change that are compared one by one.
const MOST: usize = 2000;

/// Returns the places of the lines that stay, in the old text and in the new one. They go up in both.
pub(crate) fn pairs(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let first = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (rest, new_rest) = (old.get(first..), new.get(first..));
    let (rest, new_rest) = (rest.unwrap_or_default(), new_rest.unwrap_or_default());
    let from_the_end = rest.iter().rev().zip(new_rest.iter().rev());
    let last = from_the_end.take_while(|(a, b)| a == b).count();
    let end = |lines: &[&str]| lines.len().saturating_sub(last);
    let middle = rest.get(..end(rest)).unwrap_or_default();
    let new_middle = new_rest.get(..end(new_rest)).unwrap_or_default();

    let mut all: Vec<(usize, usize)> = (0..first).map(|at| (at, at)).collect();
    let inside = longest(middle, new_middle).into_iter();
    all.extend(inside.map(|(a, b)| (a.saturating_add(first), b.saturating_add(first))));
    let behind = (old.len().saturating_sub(last)..).zip(new.len().saturating_sub(last)..new.len());
    all.extend(behind);
    all
}

/// Returns the longest row of lines that is in both.
fn longest(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    if old.len() > MOST || new.len() > MOST {
        return Vec::new();
    }
    // How many lines stay from each place in the old one and the new one on.
    let width = new.len().saturating_add(1);
    let mut counts = vec![vec![0_u16; width]; old.len().saturating_add(1)];
    let count = |counts: &[Vec<u16>], a: usize, b: usize| {
        let row = counts.get(a);
        row.and_then(|row| row.get(b)).copied().unwrap_or(0)
    };
    for (a, line) in old.iter().enumerate().rev() {
        for (b, other) in new.iter().enumerate().rev() {
            let best = if line == other {
                count(&counts, a.saturating_add(1), b.saturating_add(1)).saturating_add(1)
            } else {
                count(&counts, a.saturating_add(1), b).max(count(&counts, a, b.saturating_add(1)))
            };
            if let Some(place) = counts.get_mut(a).and_then(|row| row.get_mut(b)) {
                *place = best;
            }
        }
    }
    let (mut a, mut b, mut found) = (0, 0, Vec::new());
    while let (Some(line), Some(other)) = (old.get(a), new.get(b)) {
        if line == other {
            found.push((a, b));
            (a, b) = (a.saturating_add(1), b.saturating_add(1));
        } else if count(&counts, a.saturating_add(1), b) >= count(&counts, a, b.saturating_add(1)) {
            a = a.saturating_add(1);
        } else {
            b = b.saturating_add(1);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::pairs;

    #[test]
    fn the_lines_that_stay_keep_their_places() {
        let old = ["a", "b", "c", "d", "e"];
        assert_eq!(pairs(&old, &old).len(), 5);
        assert_eq!(
            pairs(&old, &["a", "B", "c", "D", "e"]),
            [(0, 0), (2, 2), (4, 4)]
        );
        assert_eq!(pairs(&["x", "x"], &["x", "y", "x"]), [(0, 0), (1, 2)]);
        assert_eq!(pairs(&[], &["a"]), []);
    }
}
