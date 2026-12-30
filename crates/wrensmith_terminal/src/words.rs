// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::SharedString;
use rust_i18n::{replace_patterns, t};

/// Is one text of the terminal, named by its key in the files in `locales`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Words(&'static str);

impl Words {
    pub(crate) const fn new(key: &'static str) -> Self {
        Self(key)
    }

    /// Returns the text with each `%{name}` replaced by its value.
    pub(crate) fn with(self, values: &[(&str, &str)]) -> SharedString {
        let names: Vec<_> = values.iter().map(|(name, _)| *name).collect();
        let values: Vec<_> = values
            .iter()
            .map(|(_, value)| (*value).to_owned())
            .collect();
        replace_patterns(&t!(self.0), &names, &values).into()
    }
}

impl From<Words> for SharedString {
    fn from(words: Words) -> Self {
        t!(words.0).into_owned().into()
    }
}

/// Makes text of a program or a web page safe to show in a question.
///
/// Signs that nobody can see, or that turn the order of the text around, appear as their number.
pub(crate) fn shown(text: &str) -> String {
    let mut shown = String::new();
    for sign in text.chars() {
        let is_hidden = matches!(
            sign,
            '\u{ad}'
                | '\u{61c}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e007f}'
        );
        if is_hidden || (sign.is_control() && sign != '\n') {
            shown.extend(sign.escape_unicode());
        } else {
            shown.push(sign);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    #[test]
    fn nothing_can_hide_in_a_question() {
        assert_eq!(
            shown("a\u{202e}b\u{200b}\tc\nd"),
            "a\\u{202e}b\\u{200b}\\u{9}c\nd"
        );
        assert_eq!(shown("日本 é"), "日本 é");
    }

    fn keys_in(folder: &Path, keys: &mut BTreeSet<String>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                keys_in(&path, keys)?;
                continue;
            }
            let source = std::fs::read_to_string(path)?;
            for part in source.split("Words::new(").skip(1) {
                let key = part.trim_start().strip_prefix('"');
                keys.extend(key.and_then(|key| key.split('"').next()).map(str::to_owned));
            }
        }
        Ok(())
    }

    #[test]
    fn every_text_in_the_source_is_in_the_file() {
        let mut used = BTreeSet::new();
        keys_in(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut used,
        )
        .unwrap();
        // This very file holds some that are no keys.
        used.retain(|key| key.starts_with("terminal."));
        for key in &used {
            assert_ne!(t!(key.as_str()), key.as_str(), "{key} has no words");
        }
        let english = include_str!("../locales/en.yml");
        let count = english
            .lines()
            .filter(|line| line.starts_with("    ") && line.contains(": \""))
            .count();
        assert_eq!(used.len(), count, "a text in the file has no use");
    }
}
