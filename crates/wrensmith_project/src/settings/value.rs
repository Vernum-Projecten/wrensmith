// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use icu_locale_core::LanguageIdentifier;
use toml_edit::Item;

use super::{Kind, ValueProblem};

const THEMES: [&str; 3] = ["system", "light", "dark"];
const CONTRASTS: [&str; 3] = ["system", "normal", "strong"];
const SYSTEM: &str = "system";

/// Which of the two looks the app has.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Theme {
    /// Follows the system, also when that changes.
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl Theme {
    /// Returns the name in the settings file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// How far text and edges stand out from what is behind them.
///
/// Version 0.1.0 had no `System`, and wrote `Normal` only for a person who turned the strong one off again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Contrast {
    /// Follows the system, also when that changes.
    System,
    /// The usual colours.
    Normal,
    /// The colours with the strongest contrast.
    Strong,
}

impl Contrast {
    /// Returns the name in the settings file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Normal => "normal",
            Self::Strong => "strong",
        }
    }
}

/// The size of the interface in percent, from 75 to 200.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct TextSize(u16);

impl TextSize {
    /// The size that the interface is designed for.
    pub const NORMAL: Self = Self(100);
    /// The smallest size.
    pub const SMALLEST: Self = Self(75);
    /// The largest size. Every window has to work with it.
    pub const LARGEST: Self = Self(200);

    /// Makes a size, or nothing when it is outside the limits.
    #[must_use]
    pub fn from_percent(percent: u16) -> Option<Self> {
        let size = Self(percent);
        (Self::SMALLEST..=Self::LARGEST)
            .contains(&size)
            .then_some(size)
    }

    /// Returns the size in percent.
    #[must_use]
    pub const fn percent(self) -> u16 {
        self.0
    }
}

/// The language that the interface is asked to have.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Language {
    /// Follows the system, as far as the app has its texts.
    System,
    /// One language. The app may not have its texts.
    Tag(LanguageTag),
}

impl Language {
    /// Returns the name in the settings file.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::System => SYSTEM,
            Self::Tag(tag) => tag.as_str(),
        }
    }
}

/// A well-formed language tag in its usual spelling, such as `pt-BR`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// Reads a tag, or returns nothing when it is not one.
    #[must_use]
    pub fn new(tag: &str) -> Option<Self> {
        // NOTE: an unreadable tag is a normal answer here, and the reason would be no help.
        let language = LanguageIdentifier::try_from_str(tag).ok()?;
        Some(Self(language.to_string()))
    }

    /// Returns the tag.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub(super) fn read_theme(item: &Item) -> Result<Theme, ValueProblem> {
    match read_text(item)? {
        "system" => Ok(Theme::System),
        "light" => Ok(Theme::Light),
        "dark" => Ok(Theme::Dark),
        _ => Err(ValueProblem::NotOneOf(&THEMES)),
    }
}

pub(super) fn read_contrast(item: &Item) -> Result<Contrast, ValueProblem> {
    match read_text(item)? {
        "system" => Ok(Contrast::System),
        "normal" => Ok(Contrast::Normal),
        "strong" => Ok(Contrast::Strong),
        _ => Err(ValueProblem::NotOneOf(&CONTRASTS)),
    }
}

pub(super) fn read_text_size(item: &Item) -> Result<TextSize, ValueProblem> {
    let percent = item
        .as_integer()
        .ok_or(ValueProblem::WrongKind(Kind::WholeNumber))?;
    u16::try_from(percent)
        .ok()
        .and_then(TextSize::from_percent)
        .ok_or(ValueProblem::OutOfRange {
            lowest: TextSize::SMALLEST.percent().into(),
            highest: TextSize::LARGEST.percent().into(),
        })
}

pub(super) fn read_language(item: &Item) -> Result<Language, ValueProblem> {
    match read_text(item)? {
        SYSTEM => Ok(Language::System),
        tag => LanguageTag::new(tag)
            .map(Language::Tag)
            .ok_or(ValueProblem::NotALanguage),
    }
}

pub(super) fn read_switch(item: &Item) -> Result<bool, ValueProblem> {
    item.as_bool().ok_or(ValueProblem::WrongKind(Kind::Switch))
}

fn read_text(item: &Item) -> Result<&str, ValueProblem> {
    item.as_str().ok_or(ValueProblem::WrongKind(Kind::Text))
}
