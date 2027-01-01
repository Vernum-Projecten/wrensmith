// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;

use icu_locale_core::Locale;
use icu_locale_core::preferences::extensions::unicode::keywords::{
    CalendarAlgorithm, HijriCalendarAlgorithm,
};
use icu_locale_core::subtags::Region;
use wrensmith_windows::{Regional, regional};

use super::Wishes;
use super::pattern::clock_of;

/// Reads the regional format of the person. It has what they changed in the settings of Windows.
pub(super) fn without_the_desktop() -> Wishes {
    Wishes {
        region: known(regional(Regional::Name)).and_then(|name| region(&name)),
        clock: known(regional(Regional::ShortTime)).and_then(|pattern| clock_of(&pattern)),
        calendar: known(regional(Regional::Calendar)).and_then(|number| calendar(&number)),
    }
}

pub(super) fn everything() -> Wishes {
    without_the_desktop()
}

fn known(answer: io::Result<String>) -> Option<String> {
    answer
        .inspect_err(|error| tracing::warn!(%error, "Windows does not say how to write a day"))
        .ok()
}

/// Finds the region in a name such as `en-NL`. One such as `de-DE_phoneb` also says how to sort.
fn region(name: &str) -> Option<Region> {
    let name = name.split('_').next()?;
    Locale::try_from_str(name).ok()?.id.region
}

/// Reads the number of a calendar.
///
/// The calendar of Korea (5) counts its years from another moment, and nobody else has it.
/// <https://learn.microsoft.com/en-us/windows/win32/intl/calendar-identifiers>
fn calendar(number: &str) -> Option<CalendarAlgorithm> {
    Some(match number.parse::<u32>().ok()? {
        1 | 2 | 9..=12 => CalendarAlgorithm::Gregory,
        3 => CalendarAlgorithm::Japanese,
        4 => CalendarAlgorithm::Roc,
        6 => CalendarAlgorithm::Hijri(Some(HijriCalendarAlgorithm::Civil)),
        7 => CalendarAlgorithm::Buddhist,
        8 => CalendarAlgorithm::Hebrew,
        22 => CalendarAlgorithm::Persian,
        23 => CalendarAlgorithm::Hijri(Some(HijriCalendarAlgorithm::Umalqura)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_says_the_region_the_clock_and_the_calendar() {
        let wishes = without_the_desktop();
        assert!(
            wishes.clock.is_some() && wishes.calendar.is_some(),
            "{wishes:?}"
        );
    }

    #[test]
    fn a_name_of_windows_has_a_region() {
        for (name, known) in [
            ("en-NL", Some("NL")),
            ("de-DE_phoneb", Some("DE")),
            ("zh-Hans-CN", Some("CN")),
            ("en", None),
            ("", None),
        ] {
            let found = region(name).map(|region| region.to_string());
            assert_eq!(found.as_deref(), known, "{name}");
        }
    }

    #[test]
    fn the_numbers_of_calendars_are_known() {
        for (number, known) in [
            ("1", Some(CalendarAlgorithm::Gregory)),
            ("7", Some(CalendarAlgorithm::Buddhist)),
            ("5", None),
            ("99", None),
            ("x", None),
        ] {
            assert_eq!(calendar(number), known, "{number}");
        }
    }
}
