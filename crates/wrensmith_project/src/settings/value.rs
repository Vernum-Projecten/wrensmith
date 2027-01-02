// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use icu_locale_core::LanguageIdentifier;
use toml_edit::{InlineTable, Item, Value};

use super::{Kind, ValueProblem};

const THEMES: [&str; 3] = ["system", "light", "dark"];
const CONTRASTS: [&str; 3] = ["system", "normal", "strong"];
const SYSTEM: &str = "system";
const ON: &str = "on";
const CENTIMETRES: &str = "centimetres";
const DEGREES: &str = "degrees";
const PERCENT: &str = "percent";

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

/// How the handles in the 3D view go in steps. All numbers are at least 1.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[expect(clippy::exhaustive_structs, reason = "the app makes changed ones")]
pub struct Snap {
    /// Whether they do.
    pub is_on: bool,
    /// How far a step moves.
    pub centimetres: u16,
    /// How far it turns.
    pub degrees: u16,
    /// How much larger it makes something, of the full size.
    pub percent: u16,
}

impl Default for Snap {
    fn default() -> Self {
        Self {
            is_on: false,
            centimetres: 50,
            degrees: 15,
            percent: 10,
        }
    }
}

impl Snap {
    pub(super) fn write(self) -> Value {
        let numbers = [
            (CENTIMETRES, self.centimetres),
            (DEGREES, self.degrees),
            (PERCENT, self.percent),
        ];
        let mut table = InlineTable::new();
        table.insert(ON, self.is_on.into());
        for (name, number) in numbers {
            table.insert(name, i64::from(number).into());
        }
        table.into()
    }
}

/// Reads what is there. A part that is missing or wrong counts as if nobody chose it.
pub(super) fn read_snap(item: &Item) -> Result<Snap, ValueProblem> {
    let table = item
        .as_table_like()
        .ok_or(ValueProblem::WrongKind(Kind::Table))?;
    let number = |name, usual| {
        let number = table.get(name).and_then(Item::as_integer);
        let number = number.and_then(|number| u16::try_from(number).ok());
        number.filter(|number| *number > 0).unwrap_or(usual)
    };
    let usual = Snap::default();
    Ok(Snap {
        is_on: table.get(ON).and_then(Item::as_bool).unwrap_or(usual.is_on),
        centimetres: number(CENTIMETRES, usual.centimetres),
        degrees: number(DEGREES, usual.degrees),
        percent: number(PERCENT, usual.percent),
    })
}

/// What the 3D view shows to help with the work. None of it is in the scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[expect(clippy::exhaustive_structs, reason = "the app makes changed ones")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is on or off by itself"
)]
pub struct Show {
    /// The grid on the ground.
    pub grid: bool,
    /// The marks of the lights.
    pub lights: bool,
    /// The marks of the cameras.
    pub cameras: bool,
    /// The marks of things without anything to show.
    pub empty: bool,
    /// The sky of the scene.
    pub sky: bool,
    /// The small picture of what the selected camera sees.
    pub camera_picture: bool,
}

impl Default for Show {
    fn default() -> Self {
        Self {
            grid: true,
            lights: true,
            cameras: true,
            empty: true,
            sky: true,
            camera_picture: true,
        }
    }
}

impl Show {
    pub(super) fn write(self) -> Value {
        let mut table = InlineTable::new();
        for (name, is_on) in [
            ("grid", self.grid),
            ("lights", self.lights),
            ("cameras", self.cameras),
            ("empty", self.empty),
            ("sky", self.sky),
            ("camera_picture", self.camera_picture),
        ] {
            table.insert(name, is_on.into());
        }
        table.into()
    }
}

/// Reads what is there. A part that is missing or wrong shows.
pub(super) fn read_show(item: &Item) -> Result<Show, ValueProblem> {
    let table = item
        .as_table_like()
        .ok_or(ValueProblem::WrongKind(Kind::Table))?;
    let is_on = |name| table.get(name).and_then(Item::as_bool).unwrap_or(true);
    Ok(Show {
        grid: is_on("grid"),
        lights: is_on("lights"),
        cameras: is_on("cameras"),
        empty: is_on("empty"),
        sky: is_on("sky"),
        camera_picture: is_on("camera_picture"),
    })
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
