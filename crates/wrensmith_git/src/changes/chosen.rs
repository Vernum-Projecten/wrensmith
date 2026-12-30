// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use super::{Content, FileChanges, LineEnd, LineOf, Part};
use crate::names::RepoPath;

/// What a person chose of one file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Choice {
    /// All of it, as it is on the disk at that moment.
    Whole(RepoPath),
    /// Some of its lines, as the person saw them.
    Lines(ChosenLines),
}

impl Choice {
    /// Returns the file.
    #[must_use]
    pub const fn path(&self) -> &RepoPath {
        match self {
            Self::Whole(path) => path,
            Self::Lines(lines) => &lines.changes.path,
        }
    }
}

/// The changes of one file, with those lines that a person chose.
///
/// Parts and lines are counted from 0, as they stand in [`Content::Text`]. A line that did not change
/// cannot be chosen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChosenLines {
    changes: FileChanges,
    lines: BTreeSet<(usize, usize)>,
}

impl ChosenLines {
    /// Begins without any line. Nothing comes back when no lines of this file can be chosen, as in
    /// [`FileChanges::has_lines`].
    #[must_use]
    pub fn none_of(changes: FileChanges) -> Option<Self> {
        changes.has_lines().then(|| Self {
            changes,
            lines: BTreeSet::new(),
        })
    }

    /// Returns the changes of the file.
    #[must_use]
    pub const fn changes(&self) -> &FileChanges {
        &self.changes
    }

    fn parts(&self) -> &[Part] {
        match &self.changes.content {
            Content::Text(parts) => parts,
            _ => &[],
        }
    }

    /// Chooses a whole part, or takes it back.
    pub fn choose_part(&mut self, part: usize, chosen: bool) {
        let count = self.parts().get(part).map_or(0, |part| part.lines.len());
        for line in 0..count {
            self.choose_line(part, line, chosen);
        }
    }

    /// Chooses one line, or takes it back.
    pub fn choose_line(&mut self, part: usize, line: usize, chosen: bool) {
        let found = self.parts().get(part).and_then(|part| part.lines.get(line));
        if found.is_none_or(|line| line.of == LineOf::Both) {
            return;
        }
        if chosen {
            self.lines.insert((part, line));
        } else {
            self.lines.remove(&(part, line));
        }
    }

    /// Says whether a line is chosen.
    #[must_use]
    pub fn has(&self, part: usize, line: usize) -> bool {
        self.lines.contains(&(part, line))
    }

    /// Says how much of a part is chosen, for its box.
    #[must_use]
    pub fn part(&self, part: usize) -> HowMuch {
        let lines = self.parts().get(part).map(|part| part.lines.iter());
        let all = lines.map_or(0, |lines| {
            lines.filter(|line| line.of != LineOf::Both).count()
        });
        let chosen = self.lines.range((part, 0)..=(part, usize::MAX)).count();
        match chosen {
            0 => HowMuch::Nothing,
            _ if chosen == all => HowMuch::All,
            _ => HowMuch::Some,
        }
    }

    /// Says how much of the file is chosen.
    #[must_use]
    pub fn all(&self) -> HowMuch {
        let mut parts = (0..self.parts().len()).map(|part| self.part(part));
        let Some(first) = parts.next() else {
            return HowMuch::Nothing;
        };
        if parts.all(|part| part == first) {
            first
        } else {
            HowMuch::Some
        }
    }

    /// Returns the old file with only the chosen changes, or nothing when `old` is not the file that the
    /// changes belong to.
    pub(crate) fn added_to(&self, old: &[u8]) -> Option<Vec<u8>> {
        self.build(old, Side::Old, false)
    }

    /// Returns the file on the disk without the chosen changes, or nothing when `new` is not the file that
    /// the changes belong to.
    ///
    /// Git can store other ends of lines than those on the disk. The file keeps its own.
    pub(crate) fn taken_from(&self, new: &[u8]) -> Option<Vec<u8>> {
        self.build(new, Side::New, self.is_converted(new))
    }

    /// Says whether Git stores `\n` for what is `\r\n` on the disk, as with `core.autocrlf`.
    ///
    /// <https://git-scm.com/docs/gitattributes#_end_of_line_conversion>
    fn is_converted(&self, on_disk: &[u8]) -> bool {
        let on_disk: Vec<&[u8]> = on_disk.split_inclusive(|byte| *byte == b'\n').collect();
        let mut lines = self.parts().iter().flat_map(|part| &part.lines);
        lines.any(|line| {
            let ours = line
                .new
                .and_then(|number| on_disk.get(number.checked_sub(1)?));
            ours.is_some_and(|ours| {
                (split_end(ours).1, split_end(&line.bytes).1) == (LineEnd::CrLf, LineEnd::Lf)
            })
        })
    }

    /// Goes through a file, and takes the chosen lines of the other side in.
    fn build(&self, file: &[u8], side: Side, is_converted: bool) -> Option<Vec<u8>> {
        let is_same = |ours: &[u8], line: &[u8]| {
            ours == line || is_converted && split_end(ours).0 == split_end(line).0
        };
        let mut out = Out::default();
        let mut ours = file.split_inclusive(|byte| *byte == b'\n');
        let mut at = 0_usize;
        for (part_number, part) in self.parts().iter().enumerate() {
            let before = match side {
                Side::Old => part.before,
                Side::New => part.before_new,
            };
            while at < before {
                out.add(ours.next()?);
                at = at.checked_add(1)?;
            }
            for (line_number, line) in part.lines.iter().enumerate() {
                let is_chosen = self.has(part_number, line_number);
                let is_ours = match line.of {
                    LineOf::Both => true,
                    LineOf::Old => side == Side::Old,
                    LineOf::New => side == Side::New,
                };
                if is_ours {
                    let our_line = ours.next().filter(|ours| is_same(ours, &line.bytes))?;
                    at = at.checked_add(1)?;
                    if line.of == LineOf::Both || !is_chosen {
                        out.add(our_line);
                    } else {
                        out.see(our_line);
                    }
                } else if is_chosen {
                    out.add_from_git(&line.bytes, is_converted);
                }
            }
        }
        for rest in ours {
            out.add(rest);
        }
        Some(out.bytes)
    }
}

/// How much of something is chosen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HowMuch {
    /// Nothing of it.
    Nothing,
    /// A part of it.
    Some,
    /// All of it.
    All,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Side {
    Old,
    New,
}

/// A file while it is put together.
#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    /// Whether the last line of the file that we went through ended as on Windows.
    is_crlf: bool,
}

impl Out {
    fn see(&mut self, line: &[u8]) {
        match split_end(line).1 {
            LineEnd::CrLf => self.is_crlf = true,
            LineEnd::Lf => self.is_crlf = false,
            LineEnd::None => {}
        }
    }

    /// Adds a line. One without an end can only be the last one, so it gets an end when one follows.
    fn add(&mut self, line: &[u8]) {
        if self.bytes.last().is_some_and(|last| *last != b'\n') {
            self.bytes
                .extend_from_slice(if self.is_crlf { b"\r\n" } else { b"\n" });
        }
        self.see(line);
        self.bytes.extend_from_slice(line);
    }

    /// Adds a line as Git has it, with the ends that the file has on the disk.
    fn add_from_git(&mut self, line: &[u8], is_converted: bool) {
        let (text, end) = split_end(line);
        if is_converted && end == LineEnd::Lf && self.is_crlf {
            let mut line = text.to_vec();
            line.extend_from_slice(b"\r\n");
            self.add(&line);
        } else {
            self.add(line);
        }
    }
}

/// Splits a line from its end.
pub(super) fn split_end(line: &[u8]) -> (&[u8], LineEnd) {
    if let Some(text) = line.strip_suffix(b"\r\n") {
        (text, LineEnd::CrLf)
    } else if let Some(text) = line.strip_suffix(b"\n") {
        (text, LineEnd::Lf)
    } else {
        (line, LineEnd::None)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::changes::{Line, Version};
    use crate::names::CommitId;
    use crate::state::FileKind;

    /// Compares two texts in one simple way: what is the same at the start and at the end stays. With
    /// `apart`, each part has one line around it, and otherwise there is one part for everything.
    fn compare(old: &[u8], new: &[u8]) -> Vec<Part> {
        let split = |text| -> Vec<Vec<u8>> {
            <[u8]>::split_inclusive(text, |byte: &u8| *byte == b'\n')
                .map(<[u8]>::to_vec)
                .collect()
        };
        let (old, new) = (split(old), split(new));
        // The longest lines in common, the slow and sure way.
        let mut longest = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
        for one in (0..old.len()).rev() {
            for other in (0..new.len()).rev() {
                longest[one][other] = if old[one] == new[other] {
                    longest[one + 1][other + 1] + 1
                } else {
                    longest[one + 1][other].max(longest[one][other + 1])
                };
            }
        }
        let (mut one, mut other, mut parts, mut lines) = (0, 0, Vec::new(), Vec::new());
        let (mut before, mut before_new) = (0, 0);
        while one < old.len() || other < new.len() {
            let is_same = one < old.len() && other < new.len() && old[one] == new[other];
            let (of, bytes) = if is_same {
                (LineOf::Both, old[one].clone())
            } else if one < old.len()
                && (other == new.len() || longest[one + 1][other] >= longest[one][other + 1])
            {
                (LineOf::Old, old[one].clone())
            } else {
                (LineOf::New, new[other].clone())
            };
            if of == LineOf::Both {
                if !lines.is_empty() {
                    parts.push(Part {
                        heading: "".into(),
                        lines: std::mem::take(&mut lines),
                        before,
                        before_new,
                    });
                }
            } else {
                if lines.is_empty() {
                    (before, before_new) = (one, other);
                }
                lines.push(Line {
                    of,
                    old: (of == LineOf::Old).then_some(one + 1),
                    new: (of == LineOf::New).then_some(other + 1),
                    bytes,
                });
            }
            one += usize::from(of != LineOf::New);
            other += usize::from(of != LineOf::Old);
        }
        if !lines.is_empty() {
            parts.push(Part {
                heading: "".into(),
                lines,
                before,
                before_new,
            });
        }
        parts
    }

    fn chosen(old: &[u8], new: &[u8]) -> Option<ChosenLines> {
        let version = || {
            Some(Version {
                kind: FileKind::File,
            })
        };
        ChosenLines::none_of(FileChanges {
            path: RepoPath::from_git(b"x"),
            old: version(),
            new: version(),
            content: Content::Text(compare(old, new)),
            old_content: CommitId::read(&"0".repeat(40)),
        })
    }

    fn choose_all(chosen: &mut ChosenLines) {
        for part in 0..chosen.parts().len() {
            chosen.choose_part(part, true);
        }
    }

    #[test]
    fn some_lines_leave_the_others_as_they_were() {
        let old = b"a\nb\nc\nd\n";
        let new = b"a\nB\nc\nD\ne\n";
        let mut lines = chosen(old, new).expect("a change");
        assert_eq!(lines.all(), HowMuch::Nothing);
        lines.choose_part(0, true);
        assert_eq!((lines.part(0), lines.all()), (HowMuch::All, HowMuch::Some));
        assert_eq!(lines.added_to(old).as_deref(), Some(&b"a\nB\nc\nd\n"[..]));
        assert_eq!(
            lines.taken_from(new).as_deref(),
            Some(&b"a\nb\nc\nD\ne\n"[..])
        );
        lines.choose_part(0, false);
        // Only the line that is quite new.
        let last = lines.parts()[1].lines.len() - 1;
        lines.choose_line(1, last, true);
        assert_eq!(lines.part(1), HowMuch::Some);
        assert_eq!(
            lines.added_to(old).as_deref(),
            Some(&b"a\nb\nc\nd\ne\n"[..])
        );
        // Another file than the one that was compared.
        assert_eq!(lines.added_to(b"a\nx\nc\nd\n"), None);
        assert_eq!(lines.taken_from(old), None);
    }

    #[test]
    fn a_line_without_an_end_gets_one_when_a_line_follows() {
        let mut lines = chosen(b"a", b"a\nb").expect("a change");
        let added = lines.parts()[0]
            .lines
            .iter()
            .position(|line| line.bytes == b"b")
            .expect("the new line");
        lines.choose_line(0, added, true);
        assert_eq!(lines.added_to(b"a").as_deref(), Some(&b"a\nb"[..]));
    }

    #[test]
    fn a_file_with_ends_of_windows_keeps_them() {
        // Git has `\n`, and the disk has `\r\n`.
        let mut lines = chosen(b"a\nb\nc\n", b"a\nB\nc\nd\n").expect("a change");
        lines.choose_part(0, true);
        let disk = b"a\r\nB\r\nc\r\nd\r\n";
        let expected = b"a\r\nb\r\nc\r\nd\r\n";
        assert_eq!(lines.taken_from(disk).as_deref(), Some(&expected[..]));
        // Git has `\r\n`, and the disk does not.
        let lines = chosen(b"a\r\n", b"b\r\n").expect("a change");
        assert_eq!(lines.taken_from(b"b\n"), None);
    }

    fn text() -> impl Strategy<Value = Vec<u8>> {
        let line = prop_oneof![Just("a"), Just("b"), Just("c"), Just(""), Just("\u{e9}\r")];
        (prop::collection::vec(line, 0..9), any::<bool>()).prop_map(|(lines, has_end)| {
            let mut text = lines.join("\n").into_bytes();
            if has_end && !lines.is_empty() {
                text.push(b'\n');
            }
            text
        })
    }

    proptest! {
        #[test]
        fn all_and_nothing_are_the_two_files(old in text(), new in text()) {
            let Some(mut lines) = chosen(&old, &new) else {
                return Ok(());
            };
            prop_assert_eq!(lines.added_to(&old), Some(old.clone()));
            prop_assert_eq!(lines.taken_from(&new), Some(new.clone()));
            choose_all(&mut lines);
            prop_assert_eq!(lines.all(), HowMuch::All);
            prop_assert_eq!(lines.added_to(&old), Some(new.clone()));
            prop_assert_eq!(lines.taken_from(&new), Some(old));
        }

        /// What was not chosen is still there to be committed later, and nothing else.
        #[test]
        fn the_rest_of_a_choice_leads_to_the_new_file(
            old in text(),
            new in text(),
            picks in prop::collection::vec(any::<bool>(), 40),
        ) {
            let Some(mut lines) = chosen(&old, &new) else {
                return Ok(());
            };
            let places: Vec<_> = lines
                .parts()
                .iter()
                .enumerate()
                .flat_map(|(part, found)| (0..found.lines.len()).map(move |line| (part, line)))
                .collect();
            for ((part, line), pick) in places.into_iter().zip(picks) {
                lines.choose_line(part, line, pick);
            }
            let half = lines.added_to(&old).expect("the file that was compared");
            // Each line of the result comes from one of the two files.
            // A `\r` at the end of a file becomes a part of the end of its line when a line follows.
            let text_of = |line: &[u8]| {
                String::from_utf8_lossy(line).trim_end_matches(['\r', '\n']).to_owned()
            };
            let known = |line: &[u8]| {
                let has = |text: &[u8]| {
                    text.split_inclusive(|byte| *byte == b'\n')
                        .any(|other| text_of(other) == text_of(line))
                };
                has(&old) || has(&new)
            };
            prop_assert!(half.split_inclusive(|byte| *byte == b'\n').all(known));
            if let Some(mut rest) = chosen(&half, &new) {
                choose_all(&mut rest);
                prop_assert_eq!(rest.added_to(&half), Some(new));
            } else {
                prop_assert_eq!(half, new);
            }
        }
    }
}
