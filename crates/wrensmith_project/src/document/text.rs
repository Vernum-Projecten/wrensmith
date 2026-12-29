// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use toml_edit::DocumentMut;

use super::BrokenReason;

const BYTE_ORDER_MARK: &str = "\u{feff}";

/// How a file writes its text, which the TOML library does not keep.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Text {
    /// Some editors on Windows put a mark at the start.
    marked: bool,
    /// Lines end as on Windows.
    windows_lines: bool,
}

pub(super) fn parse(bytes: &[u8]) -> Result<(DocumentMut, Text), BrokenReason> {
    let whole = str::from_utf8(bytes).map_err(BrokenReason::NotText)?;
    let plain = whole.strip_prefix(BYTE_ORDER_MARK).unwrap_or(whole);
    let text = Text {
        marked: plain.len() != whole.len(),
        windows_lines: plain
            .split_once('\n')
            .is_some_and(|(first, _)| first.ends_with('\r')),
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

/// Returns the line of a place in the text, counted from 1.
fn line(text: &str, place: usize) -> usize {
    text.bytes()
        .take(place)
        .filter(|byte| *byte == b'\n')
        .count()
        .saturating_add(1)
}

impl Text {
    /// Writes a document in the way that its file had.
    pub(super) fn write(self, document: &DocumentMut) -> Vec<u8> {
        let mut text = document.to_string();
        if self.windows_lines {
            text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        if self.marked {
            text.insert_str(0, BYTE_ORDER_MARK);
        }
        text.into_bytes()
    }
}
