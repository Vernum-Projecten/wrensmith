// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use icu_datetime::DateTimeFormatterPreferences;
use icu_locale_core::Locale;
use icu_locale_core::preferences::extensions::unicode::keywords::{CalendarAlgorithm, HourCycle};
use icu_locale_core::subtags::Region;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, target_os = "macos"))]
mod pattern;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

/// Is what the system knows about how the person writes a day and a time.
///
/// What it does not say stays unknown, and then the usual form of the region or the language counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wishes {
    region: Option<Region>,
    clock: Option<HourCycle>,
    calendar: Option<CalendarAlgorithm>,
}

impl Wishes {
    /// Asks the system, and never waits. On GNOME the clock can be missing in it.
    ///
    /// It is for the start of the app, until [`Wishes::of_the_system`] has an answer.
    #[must_use]
    pub fn at_once() -> Self {
        system::at_once()
    }

    /// Asks the system for everything, and waits up to a second for the desktop on Linux.
    ///
    /// Call it outside the interface thread, and again when a window comes to the front, because the
    /// person can change these at any time.
    #[must_use]
    pub fn of_the_system() -> Self {
        system::everything()
    }

    /// Returns the wishes that a language tag has, such as `en-NL-u-ca-buddhist-hc-h23`.
    ///
    /// It is for tests and pictures, which have to be the same on every computer.
    #[must_use]
    pub fn like(tag: &str) -> Option<Self> {
        let locale = Locale::try_from_str(tag).ok()?;
        let asked = DateTimeFormatterPreferences::from(&locale);
        Some(Self {
            region: locale.id.region,
            clock: asked.hour_cycle,
            calendar: asked.calendar_algorithm,
        })
    }

    /// Joins the wishes with a language of the app. Digits are written as 1234 in every language.
    pub(crate) fn joined_with(self, language: &str) -> DateTimeFormatterPreferences {
        let mut locale = Locale::try_from_str(language).unwrap_or(ENGLISH);
        locale.id.region = self.region.or(locale.id.region);
        let mut asked = DateTimeFormatterPreferences::from(&locale);
        asked.numbering_system = DateTimeFormatterPreferences::from(&DIGITS).numbering_system;
        asked.hour_cycle = self.clock;
        asked.calendar_algorithm = self.calendar;
        asked
    }
}

const ENGLISH: Locale = icu_locale_core::locale!("en");
const DIGITS: Locale = icu_locale_core::locale!("en-u-nu-latn");
