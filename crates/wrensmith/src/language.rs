// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The language of the interface, and the texts from the files in `locales`.

use std::borrow::Cow;
use std::sync::Once;

use gpui_kit::base::LayoutDirection;
use gpui_kit::component as gpui_component;
use gpui_kit::{App, Global, SharedString};
use icu_locale_core::Locale;
use icu_plurals::{PluralCategory, PluralRules};
use rust_i18n::{replace_patterns, t};

use crate::menus;

/// The language of the app, and of every text that another language lacks.
const ENGLISH: &str = "en";

/// One text of the interface, named by its key in the translation files.
///
/// It turns into the words of the current language when it becomes a [`SharedString`], so
/// keep the `Text` and make the words when they are drawn. A test reads the source for the
/// keys, so [`Text::new`] always gets a literal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Text(&'static str);

impl Text {
    /// Names a text by its key, such as `about.copy`.
    #[must_use]
    pub const fn new(key: &'static str) -> Self {
        Self(key)
    }

    /// Returns the text with each `%{name}` replaced by its value.
    #[must_use]
    pub fn with(self, values: &[(&str, &str)]) -> SharedString {
        fill(&t!(self.0), values)
    }

    /// Returns the form of the text that belongs to a number, with `%{count}` and the other
    /// values replaced.
    ///
    /// The key holds one text for each form that the language has, such as `one` and
    /// `other` in English. The digits are written as `1234` in every language.
    #[must_use]
    pub fn count(self, count: u64, values: &[(&str, &str)]) -> SharedString {
        let find = |language: &str, key: &str| crate::_rust_i18n_backend_translate(language, key);
        let text = form(&rust_i18n::locale(), self.0, count, find);
        let count = count.to_string();
        let values = [&[("count", count.as_str())], values].concat();
        fill(&text.unwrap_or(Cow::Borrowed(self.0)), &values)
    }
}

impl From<Text> for SharedString {
    fn from(text: Text) -> Self {
        t!(text.0).into_owned().into()
    }
}

fn fill(text: &str, values: &[(&str, &str)]) -> SharedString {
    let names: Vec<_> = values.iter().map(|(name, _)| *name).collect();
    let values: Vec<_> = values
        .iter()
        .map(|(_, value)| (*value).to_owned())
        .collect();
    replace_patterns(text, &names, &values).into()
}

/// Finds the form for a number, by the rules of the language that has the text.
///
/// The rules are those of <https://cldr.unicode.org/index/cldr-spec/plural-rules>.
fn form(
    current: &str,
    key: &str,
    count: u64,
    find: impl Fn(&str, &str) -> Option<Cow<'static, str>>,
) -> Option<Cow<'static, str>> {
    let general = current.split('-').next().unwrap_or(current);
    [current, general, ENGLISH]
        .into_iter()
        .find_map(|language| {
            let locale = Locale::try_from_str(language).ok()?;
            let rules = PluralRules::try_new_cardinal((&locale).into()).ok()?;
            let name = match rules.category_for(count) {
                PluralCategory::Zero => "zero",
                PluralCategory::One => "one",
                PluralCategory::Two => "two",
                PluralCategory::Few => "few",
                PluralCategory::Many => "many",
                PluralCategory::Other => "other",
            };
            find(language, &format!("{key}.{name}"))
                .or_else(|| find(language, &format!("{key}.other")))
        })
}

/// Tells who observes it that the language changed.
pub(crate) struct LanguageChanged;

impl Global for LanguageChanged {}

/// The app has no texts in the language.
#[derive(Debug, thiserror::Error)]
#[error("there are no texts in the language {0:?}")]
pub struct UnknownLanguage(String);

/// Lets GPUI Kit use our texts, and starts in English. Call it before `gpui_kit::init`.
pub(crate) fn connect(cx: &mut App) {
    static EXTENDED: Once = Once::new();
    EXTENDED.call_once(|| rust_i18n::extend!(gpui_component));
    gpui_component::set_locale(ENGLISH);
    // GPUI Kit would follow the language of the system, which our texts may not have.
    LayoutDirection::from_locale(ENGLISH).set_global(cx);
}

/// Changes the language of the whole app at once: our texts and those of GPUI Kit, the
/// reading direction, the open windows with their titles, and the menus.
///
/// # Errors
///
/// Returns [`UnknownLanguage`] and changes nothing when no file has the language.
pub fn set_language(language: &str, cx: &mut App) -> Result<(), UnknownLanguage> {
    if !rust_i18n::available_locales!()
        .iter()
        .any(|known| known == language)
    {
        return Err(UnknownLanguage(language.to_owned()));
    }
    gpui_component::set_locale(language);
    LayoutDirection::from_locale(language).set_global(cx);
    // Adding nothing makes the menus again, with their new names.
    menus::add(cx, |_| {});
    cx.set_global(LanguageChanged);
    cx.refresh_windows();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{fill, form};

    /// Has `files` in four languages, and `folders` in English only.
    fn find(language: &str, key: &str) -> Option<Cow<'static, str>> {
        let text = match (language, key) {
            ("en", "files.one") => "%{count} file in %{place}",
            ("en", "files.other") => "%{count} files in %{place}",
            ("en", "folders.one") => "%{count} folder",
            ("en", "folders.other") => "%{count} folders",
            ("pl", "files.one") => "%{count} plik",
            ("pl", "files.few") => "%{count} pliki",
            ("pl", "files.many") => "%{count} plików",
            ("fr", "files.one") => "%{count} fichier",
            ("fr", "files.other") => "%{count} fichiers",
            ("ja", "files.other") => "%{place}に%{count}個",
            _ => return None,
        };
        Some(text.into())
    }

    fn shown(language: &str, key: &str, count: u64) -> String {
        let text = form(language, key, count, find).unwrap();
        fill(&text, &[("count", &count.to_string()), ("place", "Game")]).to_string()
    }

    #[test]
    fn each_language_has_its_own_forms_for_a_number() {
        for (language, count, expected) in [
            ("en", 0, "0 files in Game"),
            ("en", 1, "1 file in Game"),
            ("en", 21, "21 files in Game"),
            ("fr", 0, "0 fichier"),
            ("fr", 2, "2 fichiers"),
            ("pl", 1, "1 plik"),
            ("pl", 3, "3 pliki"),
            ("pl", 5, "5 plików"),
            ("pl", 12, "12 plików"),
            ("pl", 22, "22 pliki"),
            ("ja", 1, "Gameに1個"),
            ("fr-CA", 0, "0 fichier"),
        ] {
            assert_eq!(shown(language, "files", count), expected, "{language}");
        }
    }

    #[test]
    fn a_text_that_a_language_lacks_follows_the_rules_of_english() {
        // Japanese has one form for every number.
        assert_eq!(shown("ja", "folders", 1), "1 folder");
        assert_eq!(shown("ja", "folders", 2), "2 folders");
        assert_eq!(form("ja", "nothing", 1, find), None);
    }
}
