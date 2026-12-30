// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::iter::Peekable;

use super::{Line, LineOf, Part};
use crate::names::CommitId;
use crate::state::FileKind;

/// What came back about one file.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Answer {
    /// Git found no difference.
    Same,
    Changed(Read),
}

/// What `git diff-index --patch --full-index` says about one file.
///
/// <https://git-scm.com/docs/git-diff-index#generate_patch_text_with_p>
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Read {
    pub(super) sides: Sides,
    pub(super) content: Content,
}

/// What a file was and is. Git leaves out what did not change.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Sides {
    pub(super) is_new: bool,
    pub(super) is_gone: bool,
    pub(super) old: Option<FileKind>,
    pub(super) new: Option<FileKind>,
    pub(super) old_content: Option<CommitId>,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Content {
    Text(Vec<Part>),
    NoText,
    /// There was more than we took.
    Cut,
}

/// Reads the answer, or returns nothing when it has another form.
pub(super) fn read(bytes: &[u8], is_cut: bool) -> Option<Answer> {
    let mut lines = bytes.split_inclusive(|byte| *byte == b'\n').peekable();
    if lines.peek().is_none() {
        return Some(Answer::Same);
    }
    let (sides, content) = section(&mut lines, is_cut)?;
    if is_cut {
        let content = Content::Cut;
        return Some(Answer::Changed(Read { sides, content }));
    }
    let read = if lines.peek().is_some() {
        // When a link became a file, Git says that one is gone and one is new. Lines mean nothing there.
        let (second, _) = section(&mut lines, is_cut)?;
        let sides = Sides {
            is_gone: false,
            new: second.new,
            ..sides
        };
        let content = Content::NoText;
        Read { sides, content }
    } else {
        Read { sides, content }
    };
    lines.next().is_none().then_some(Answer::Changed(read))
}

/// Reads from `diff --git` to the next one.
fn section<'a>(
    lines: &mut Peekable<impl Iterator<Item = &'a [u8]>>,
    is_cut: bool,
) -> Option<(Sides, Content)> {
    lines.next_if(|line| line.starts_with(b"diff --git "))?;
    let mut sides = Sides::default();
    let mut is_text = true;
    // Git puts names with a new line in quotes, so no name can look like the start of a part.
    let is_about = |line: &&[u8]| !line.starts_with(b"@@ ") && !line.starts_with(b"diff --git ");
    while let Some(line) = lines.next_if(is_about) {
        let line = String::from_utf8_lossy(line);
        let line = line.trim_end_matches('\n');
        if let Some(mode) = line.strip_prefix("old mode ") {
            sides.old = FileKind::read(mode);
        } else if let Some(mode) = line.strip_prefix("new mode ") {
            sides.new = FileKind::read(mode);
        } else if let Some(mode) = line.strip_prefix("deleted file mode ") {
            sides.old = FileKind::read(mode);
            sides.is_gone = true;
        } else if let Some(mode) = line.strip_prefix("new file mode ") {
            sides.new = FileKind::read(mode);
            sides.is_new = true;
        } else if let Some(line) = line.strip_prefix("index ") {
            let mut parts = line.split(' ');
            let (old, _new) = parts.next()?.split_once("..")?;
            sides.old_content = CommitId::read(old).filter(|old| !old.is_nothing());
            if let Some(kind) = parts.next().and_then(FileKind::read) {
                (sides.old, sides.new) = (Some(kind), Some(kind));
            }
        } else if line.starts_with("Binary files ") {
            is_text = false;
        }
    }
    if !is_text || is_cut {
        return Some((sides, Content::NoText));
    }
    let mut parts = Vec::new();
    while let Some(heading) = lines.next_if(|line| line.starts_with(b"@@ ")) {
        parts.push(part(heading, lines)?);
    }
    Some((sides, Content::Text(parts)))
}

/// Reads `@@ -start,count +start,count @@ heading` and the lines behind it.
fn part<'a>(heading: &[u8], lines: &mut Peekable<impl Iterator<Item = &'a [u8]>>) -> Option<Part> {
    let heading = String::from_utf8_lossy(heading);
    let (places, heading) = heading.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = places.split_once(" +")?;
    let place = |text: &str| -> Option<(usize, usize)> {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        let (start, count) = (start.parse::<usize>().ok()?, count.parse().ok()?);
        // Without lines, Git names the one before the part.
        let before = if count == 0 {
            start
        } else {
            start.checked_sub(1)?
        };
        Some((before, count))
    };
    let ((before, mut old_left), (before_new, mut new_left)) = (place(old)?, place(new)?);
    let (mut old, mut new) = (before, before_new);
    let mut found: Vec<Line> = Vec::new();
    while old_left > 0 || new_left > 0 {
        let (sign, bytes) = lines.next()?.split_first()?;
        let of = match sign {
            b' ' => LineOf::Both,
            b'-' => LineOf::Old,
            b'+' => LineOf::New,
            _ => return None,
        };
        let (mut old_number, mut new_number) = (None, None);
        if of != LineOf::New {
            old_left = old_left.checked_sub(1)?;
            old = old.checked_add(1)?;
            old_number = Some(old);
        }
        if of != LineOf::Old {
            new_left = new_left.checked_sub(1)?;
            new = new.checked_add(1)?;
            new_number = Some(new);
        }
        // `\ No newline at end of file`, in any language.
        let has_no_end = lines.next_if(|line| line.starts_with(b"\\")).is_some();
        let bytes = if has_no_end {
            bytes.strip_suffix(b"\n")?
        } else {
            bytes
        };
        found.push(Line {
            of,
            old: old_number,
            new: new_number,
            bytes: bytes.to_vec(),
        });
    }
    Some(Part {
        heading: heading.trim().into(),
        lines: found,
        before,
        before_new,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::changes::LineEnd;

    const HEAD: &str = "diff --git a/x b/x\nindex 0123456789012345678901234567890123456789..\
                        1123456789012345678901234567890123456789 100644\n--- a/x\n+++ b/x\n";

    fn one(text: &str) -> Option<Read> {
        match read(text.as_bytes(), false)? {
            Answer::Same => None,
            Answer::Changed(read) => Some(read),
        }
    }

    fn parts(text: &str) -> Option<Vec<Part>> {
        match one(&format!("{HEAD}{text}"))?.content {
            Content::Text(parts) => Some(parts),
            _ => None,
        }
    }

    #[test]
    fn lines_have_their_numbers_and_ends() {
        let text = "@@ -2,3 +2,3 @@ fn start() {\n one\r\n-two\n-@@ -1 +1 @@\n+2\n+diff --git a b\n\
                    \\ No newline at end of file\n";
        let parts = parts(text).expect("a part");
        let [part] = parts.as_slice() else {
            panic!("{parts:?}");
        };
        assert_eq!(part.heading.raw(), "fn start() {");
        let lines: Vec<_> = part
            .lines
            .iter()
            .map(|line| (line.old, line.new, line.text().into_raw(), line.end()))
            .collect();
        let expected = [
            (Some(2), Some(2), "one", LineEnd::CrLf),
            (Some(3), None, "two", LineEnd::Lf),
            (Some(4), None, "@@ -1 +1 @@", LineEnd::Lf),
            (None, Some(3), "2", LineEnd::Lf),
            (None, Some(4), "diff --git a b", LineEnd::None),
        ];
        let expected = expected.map(|(old, new, text, end)| (old, new, text.to_owned(), end));
        assert_eq!(lines, expected);
    }

    #[test]
    fn what_is_no_text_is_known() {
        let picture = one(&format!("{HEAD}Binary files a/x and b/x differ\n")).expect("a file");
        assert_eq!(picture.content, Content::NoText);
        assert_eq!(picture.sides.old, Some(FileKind::File));
        let rights = one("diff --git a/x b/x\nold mode 100644\nnew mode 100755\n").expect("a file");
        assert_eq!(rights.content, Content::Text(Vec::new()));
        assert_eq!(rights.sides.new, Some(FileKind::Program));
        let became_a_link = one(
            "diff --git a/x b/x\ndeleted file mode 100644\n@@ -1 +0,0 @@\n-a\n\
             diff --git a/x b/x\nnew file mode 120000\n@@ -0,0 +1 @@\n+b\n\\ No\n",
        )
        .expect("a file");
        assert_eq!(became_a_link.content, Content::NoText);
        assert_eq!(became_a_link.sides.new, Some(FileKind::Link));
        assert!(!became_a_link.sides.is_gone);
        assert_eq!(read(b"", false), Some(Answer::Same));
        assert_eq!(read(b"rubbish\n", false), None);
    }

    #[test]
    fn a_broken_part_is_no_part() {
        for text in [
            "@@ -1,2 +1,2 @@\n a\n",
            "@@ -1 +1 @@\n a\n b\n",
            "@@ -0 +1 @@\n-a\n+b\n",
            "@@ -1 +1 @@\nxa\n",
            "@@ rubbish @@\n",
        ] {
            assert_eq!(parts(text), None, "{text}");
        }
    }

    proptest! {
        #[test]
        fn no_text_makes_it_fall_over(
            text in "(@@ -[0-9]{1,3}(,[0-9])? \\+[0-9]{1,3}(,[0-9])? @@\n([ +\\-\\\\][a-z]{0,3}\n){0,6}){0,4}",
            cut in 0_usize..200,
        ) {
            let text = format!("{HEAD}{text}");
            let bytes = text.as_bytes();
            let _whole = read(bytes, false);
            let _cut = read(bytes.get(..cut).unwrap_or(bytes), true);
        }
    }
}
