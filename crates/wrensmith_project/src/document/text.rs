// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use toml_edit::DocumentMut;

use super::BrokenReason;
use crate::pairs::pairs;

const BYTE_ORDER_MARK: &str = "\u{feff}";

/// How a file writes its text, which the TOML library does not keep.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Text {
    /// Some editors on Windows put a mark at the start.
    marked: bool,
    /// Lines end as on Windows.
    windows_lines: bool,
    /// The whole text, when its lines end in both ways.
    mixed: Option<Box<str>>,
}

pub(crate) fn parse(bytes: &[u8]) -> Result<(DocumentMut, Text), BrokenReason> {
    let whole = str::from_utf8(bytes).map_err(BrokenReason::NotText)?;
    let plain = whole.strip_prefix(BYTE_ORDER_MARK).unwrap_or(whole);
    let text = Text {
        marked: plain.len() != whole.len(),
        windows_lines: plain
            .split_once('\n')
            .is_some_and(|(first, _)| first.ends_with('\r')),
        mixed: is_mixed(plain).then(|| plain.into()),
    };
    let document = plain
        .parse::<DocumentMut>()
        .map_err(|error| BrokenReason::Syntax {
            line: line(plain, error.span().map_or(0, |span| span.start)),
            // `to_string` would repeat the line of the file, which can end up in a log.
            message: error.message().to_owned(),
        })?;
    Ok((document, text))
}

fn is_mixed(text: &str) -> bool {
    let windows = text.matches("\r\n").count();
    windows != 0 && windows != text.matches('\n').count()
}

/// Returns the line of a place in the text, counted from 1.
pub(crate) fn line(text: &str, place: usize) -> usize {
    text.bytes()
        .take(place)
        .filter(|byte| *byte == b'\n')
        .count()
        .saturating_add(1)
}

impl Text {
    /// Writes a document in the way that its file had.
    pub(crate) fn write(&self, document: &DocumentMut) -> Vec<u8> {
        let mut text = document.to_string();
        if let Some(old) = &self.mixed {
            text = with_old_ends(old, &text);
        } else if self.windows_lines {
            text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        if self.marked {
            text.insert_str(0, BYTE_ORDER_MARK);
        }
        text.into_bytes()
    }
}

/// Gives each line the end that it had. A new one ends as the line before it.
fn with_old_ends(old: &str, new: &str) -> String {
    let old: Vec<&str> = old.split_inclusive('\n').collect();
    let without = |line: &str| {
        line.trim_end_matches('\n')
            .trim_end_matches('\r')
            .to_owned()
    };
    let (old_plain, new_plain): (Vec<String>, Vec<String>) = (
        old.iter().copied().map(without).collect(),
        new.split_inclusive('\n').map(without).collect(),
    );
    let old_plain: Vec<&str> = old_plain.iter().map(String::as_str).collect();
    let new_plain: Vec<&str> = new_plain.iter().map(String::as_str).collect();
    let mut stay = pairs(&old_plain, &new_plain).into_iter().peekable();
    let (mut text, mut windows) = (String::new(), false);
    for (at, line) in new.split_inclusive('\n').enumerate() {
        if let Some((was, _)) = stay.next_if(|(_, now)| *now == at) {
            windows = old.get(was).is_some_and(|line| line.ends_with("\r\n"));
        }
        text.push_str(new_plain.get(at).copied().unwrap_or_default());
        if line.ends_with('\n') {
            text.push_str(if windows { "\r\n" } else { "\n" });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn each_line_keeps_its_own_end() {
        for (old, new) in [
            (
                "a = 1\r\nb = 2\nc = 3\r\n",
                "a = 1\r\nb = 2\nc = 3\r\nd = 4\r\n",
            ),
            ("a = 1\nb = 2\r\n# c\n", "a = 1\nb = 2\r\nd = 4\r\n# c\n"),
        ] {
            let (mut document, text) = parse(old.as_bytes()).unwrap();
            assert_eq!(text.write(&document), old.as_bytes());
            document["d"] = toml_edit::value(4);
            assert_eq!(String::from_utf8(text.write(&document)).unwrap(), new);
        }
    }
}
