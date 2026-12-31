// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which of our languages the interface gets.

use std::path::Path;

use gpui_kit::App;
use wrensmith_project::settings::{Language, ValueText};

use super::trouble::{Found, Trouble};
use crate::language::{self, ENGLISH};

/// Changes the language of the app when another one is asked for now.
pub(super) fn show(asked: &Language, cx: &mut App) {
    let language = match asked {
        Language::System => sys_locale::get_locale().and_then(|tag| find(&tag)),
        Language::Tag(tag) => find(tag.as_str()),
    };
    let language = language.as_deref().unwrap_or(ENGLISH);
    if language::current() != language
        && let Err(error) = language::set_language(language, cx)
    {
        // It comes from the list of our own files.
        tracing::error!(%error, "the language did not change");
    }
}

/// Finds the problem that a person asks for a language that we do not have.
pub(super) fn trouble(asked: &Language, file: &Path) -> Option<Found> {
    match asked {
        Language::Tag(tag) if find(tag.as_str()).is_none() => Some(Found {
            file: file.to_owned(),
            trouble: Trouble::NoTexts(tag.as_str().to_owned()),
            text: Some(ValueText::of_a_text("language", tag.as_str())),
        }),
        Language::System | Language::Tag(_) => None,
    }
}

fn find(tag: &str) -> Option<String> {
    nearest(tag, &language::known())
}

/// Finds the language of a tag, or else the same one without its country or script.
fn nearest(tag: &str, known: &[String]) -> Option<String> {
    // Some systems write `pt_BR.UTF-8`.
    let tag = tag.split('.').next().unwrap_or(tag).replace('_', "-");
    let mut rest = Some(tag.as_str());
    while let Some(tag) = rest {
        if let Some(same) = known.iter().find(|known| known.eq_ignore_ascii_case(tag)) {
            return Some(same.clone());
        }
        rest = tag.rsplit_once('-').map(|(general, _)| general);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::nearest;

    #[test]
    fn the_nearest_language_that_we_have_is_found() {
        for (asked, expected) in [
            ("en", Some("en")),
            ("en-US", Some("en")),
            ("EN_us.UTF-8", Some("en")),
            ("pt-BR", Some("pt-BR")),
            ("pt-PT", None),
            ("zh-Hant-TW", Some("zh-Hant")),
            ("zh", None),
            ("eng", None),
            ("", None),
        ] {
            let known = ["en", "pt-BR", "zh-Hant"].map(str::to_owned);
            assert_eq!(nearest(asked, &known).as_deref(), expected, "{asked}");
        }
    }
}
