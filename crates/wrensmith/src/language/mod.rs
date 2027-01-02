// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The language of the interface, and the texts from the files in `locales`.

#[cfg(debug_assertions)]
mod test_language;
mod text;

use std::sync::Once;

use gpui_kit::base::LayoutDirection;
use gpui_kit::component as gpui_component;
use gpui_kit::{App, Global};

use crate::menus;

#[cfg(debug_assertions)]
pub(crate) use test_language::TestLanguage;
pub use text::Text;
pub(crate) use text::all_of;

/// The language of the app, and of every text that another language lacks.
pub(crate) const ENGLISH: &str = "en";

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

/// Returns the languages that have texts.
pub(crate) fn known() -> Vec<String> {
    let known = rust_i18n::available_locales!();
    known.into_iter().map(Into::into).collect()
}

/// Returns the language that the app has now.
pub(crate) fn current() -> String {
    gpui_component::locale().to_string()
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
