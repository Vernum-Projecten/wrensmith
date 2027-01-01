// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use icu_locale_core::preferences::extensions::unicode::keywords::HourCycle;

/// Reads how a pattern of a time counts the hours, such as `HH:mm` or `h:mm tt`.
///
/// Words of a language stand between quotes. macOS and Windows both use these letters.
/// <https://learn.microsoft.com/en-us/windows/win32/intl/hour--minute--and-second-format-pictures>
/// <https://unicode.org/reports/tr35/tr35-dates.html#Date_Field_Symbol_Table>
pub(super) fn clock_of(pattern: &str) -> Option<HourCycle> {
    let outside_quotes = pattern.split('\'').step_by(2);
    outside_quotes
        .flat_map(str::chars)
        .find_map(|sign| match sign {
            'H' | 'k' => Some(HourCycle::H23),
            'h' => Some(HourCycle::H12),
            'K' => Some(HourCycle::H11),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hours_of_a_pattern_are_read() {
        for (pattern, clock) in [
            ("HH:mm", Some(HourCycle::H23)),
            ("H.mm", Some(HourCycle::H23)),
            ("h:mm tt", Some(HourCycle::H12)),
            ("tt h:mm", Some(HourCycle::H12)),
            ("Kaa", Some(HourCycle::H11)),
            ("HH 'h' mm", Some(HourCycle::H23)),
            ("'Heure' h:mm", Some(HourCycle::H12)),
            ("mm", None),
            ("'Hh", None),
            ("", None),
        ] {
            assert_eq!(clock_of(pattern), clock, "{pattern}");
        }
    }
}
