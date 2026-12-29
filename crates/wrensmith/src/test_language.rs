// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Two languages for tests, made from the English texts. A release does not have them.

use std::borrow::Cow;

use gpui_kit::component as gpui_component;
use rust_i18n::Backend;

/// The codes that Unicode keeps for made-up languages. The second reads from right to left.
///
/// <https://www.unicode.org/reports/tr35/tr35.html>
const LANGUAGES: [&str; 2] = ["en-XA", "ar-XB"];

/// Writes each English text twice between square brackets.
///
/// A text without brackets skipped the translation files, and one without its last bracket
/// is cut off.
pub(crate) struct TestLanguage;

impl Backend for TestLanguage {
    fn available_locales(&self) -> Vec<Cow<'_, str>> {
        LANGUAGES.map(Cow::Borrowed).to_vec()
    }

    fn translate(&self, language: &str, key: &str) -> Option<Cow<'_, str>> {
        if !LANGUAGES.contains(&language) {
            return None;
        }
        let ours = crate::_rust_i18n_backend().translate("en", key);
        let english = ours.or_else(|| {
            let key = key.strip_prefix("gpui_component.")?;
            gpui_component::_rust_i18n_backend().translate("en", key)
        })?;
        Some(format!("[{english} {english}]").into())
    }

    fn messages_for_locale(&self, _: &str) -> Option<Vec<(Cow<'_, str>, Cow<'_, str>)>> {
        None
    }
}
