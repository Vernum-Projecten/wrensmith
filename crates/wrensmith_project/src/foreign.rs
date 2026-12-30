// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::{Path, PathBuf};

use icu_properties::CodePointSetData;
use icu_properties::props::{DefaultIgnorableCodePoint, GraphemeExtend};

use crate::readable;

/// A name, a path or a text that comes from a project, so from somebody else.
///
/// Its [`Display`](fmt::Display) form is for the screen. It writes out every sign that cannot be
/// seen, that starts a new line or that turns the direction of the text, such as `\u{202e}`. So a
/// name cannot look like another one. What a program needs is in [`Foreign::raw`].
///
/// ```
/// use wrensmith_project::Foreign;
///
/// let name: Foreign<String> = "harmless\u{202e}exe.lmot".into();
/// assert_eq!(name.to_string(), r"harmless\u{202e}exe.lmot");
/// ```
#[derive(Clone, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Foreign<T>(T);

impl<T> Foreign<T> {
    /// Returns it exactly as the project has it. Never show this.
    pub const fn raw(&self) -> &T {
        &self.0
    }

    /// Takes it out, exactly as the project has it. Never show this.
    pub fn into_raw(self) -> T {
        self.0
    }
}

impl Foreign<String> {
    /// Returns a text of several lines for the screen. Only new lines and tabs stay as they are.
    #[must_use]
    pub fn with_its_lines(&self) -> String {
        let lines = self.0.split('\n').map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let parts: Vec<String> = line.split('\t').map(written_out).collect();
            parts.join("\t")
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

impl<T> From<T> for Foreign<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl From<&str> for Foreign<String> {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<&Path> for Foreign<PathBuf> {
    fn from(value: &Path) -> Self {
        Self(value.to_owned())
    }
}

impl PartialEq<&str> for Foreign<String> {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<&Path> for Foreign<PathBuf> {
    fn eq(&self, other: &&Path) -> bool {
        self.0 == *other
    }
}

impl PartialEq<PathBuf> for Foreign<PathBuf> {
    fn eq(&self, other: &PathBuf) -> bool {
        self.0 == *other
    }
}

impl fmt::Display for Foreign<String> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&written_out(&self.0))
    }
}

impl fmt::Display for Foreign<PathBuf> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&written_out(&readable(&self.0).to_string_lossy()))
    }
}

impl<T> fmt::Debug for Foreign<T>
where
    Self: fmt::Display,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{self}\"")
    }
}

/// Writes out what the standard library does in its `Debug` form, except what belongs to a name.
fn written_out(text: &str) -> String {
    let marks = CodePointSetData::new::<GraphemeExtend>();
    let unseen = CodePointSetData::new::<DefaultIgnorableCodePoint>();
    let mut out = String::new();
    for sign in text.chars() {
        // An accent or a vowel on the letter before it. macOS writes `é` in this way.
        let is_mark = marks.contains(sign) && !unseen.contains(sign);
        if is_mark || matches!(sign, '\\' | '"' | '\'') {
            out.push(sign);
        } else if sign == '\u{2800}' {
            // The empty letter of Braille has a picture to Unicode, and nobody sees it.
            out.extend(sign.escape_unicode());
        } else {
            out.extend(sign.escape_debug());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_that_misleads_is_written_out() {
        // <https://www.unicode.org/reports/tr9/#Directional_Formatting_Characters>
        let turning = ('\u{202a}'..='\u{202e}')
            .chain('\u{2066}'..='\u{2069}')
            .chain(['\u{200e}', '\u{200f}', '\u{61c}']);
        let unseen = [
            '\0',
            '\n',
            '\r',
            '\t',
            '\u{1b}',
            '\u{7f}',
            '\u{85}',
            '\u{ad}',
            '\u{200b}',
            '\u{200d}',
            '\u{2028}',
            '\u{2029}',
            '\u{2060}',
            '\u{3164}',
            '\u{2800}',
            '\u{feff}',
            '\u{e0041}',
        ];
        for sign in turning.chain(unseen) {
            let text = Foreign::from(format!("a{sign}b"));
            assert!(!text.to_string().contains(sign), "{:x}", u32::from(sign));
            assert!(!format!("{text:?}").contains(sign));
            let path = Foreign::from(PathBuf::from(text.raw().as_str()));
            assert!(!path.to_string().contains(sign));
        }
    }

    #[test]
    fn an_ordinary_name_stays_as_it_is() {
        for name in [
            r"C:\games\dünen",
            "Ann's \"game\"",
            "e\u{301}te\u{301}",
            "沙丘",
            "नमस्ते",
            "كثبان",
            "🏜 1.0",
        ] {
            let text: Foreign<String> = name.into();
            assert_eq!(text.to_string(), name);
        }
    }

    #[test]
    fn a_long_text_keeps_its_lines_only() {
        let text = Foreign::from("error:\r\n\tone\u{202e}\n");
        assert_eq!(text.with_its_lines(), "error:\n\tone\\u{202e}\n");
    }
}
