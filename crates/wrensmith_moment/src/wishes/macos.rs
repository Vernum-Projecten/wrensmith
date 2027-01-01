// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use icu_locale_core::extensions::unicode::Value;
use icu_locale_core::preferences::extensions::unicode::keywords::CalendarAlgorithm;
use objc2_foundation::{NSDateFormatter, NSLocale, NSString};

use super::Wishes;
use super::pattern::clock_of;

pub(super) fn without_the_desktop() -> Wishes {
    let theirs = NSLocale::currentLocale();
    // The `j` stands for the hour as the person wants it.
    // https://developer.apple.com/documentation/foundation/dateformatter/dateformat(fromtemplate:options:locale:)
    let template = NSString::from_str("j");
    let hours = NSDateFormatter::dateFormatFromTemplate_options_locale(&template, 0, Some(&theirs));
    Wishes {
        region: theirs
            .regionCode()
            .and_then(|region| region.to_string().parse().ok()),
        clock: hours.and_then(|hours| clock_of(&hours.to_string())),
        calendar: calendar(&theirs.calendarIdentifier().to_string()),
    }
}

pub(super) fn everything() -> Wishes {
    without_the_desktop()
}

/// Reads the name of a calendar. macOS uses those of Unicode, but for the usual one.
///
/// <https://developer.apple.com/documentation/foundation/nscalendar/identifier>
fn calendar(name: &str) -> Option<CalendarAlgorithm> {
    let name = match name {
        "gregorian" => "gregory",
        name => name,
    };
    CalendarAlgorithm::try_from(&name.parse::<Value>().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_mac_has_a_clock_and_a_calendar() {
        let wishes = without_the_desktop();
        assert!(
            wishes.clock.is_some() && wishes.calendar.is_some(),
            "{wishes:?}"
        );
    }

    #[test]
    fn the_calendars_of_macos_are_known() {
        for (name, known) in [
            ("gregorian", Some(CalendarAlgorithm::Gregory)),
            ("buddhist", Some(CalendarAlgorithm::Buddhist)),
            ("japanese", Some(CalendarAlgorithm::Japanese)),
            ("persian", Some(CalendarAlgorithm::Persian)),
            ("roc", Some(CalendarAlgorithm::Roc)),
            ("vietnamese", None),
            ("", None),
        ] {
            assert_eq!(calendar(name), known, "{name}");
        }
    }
}
