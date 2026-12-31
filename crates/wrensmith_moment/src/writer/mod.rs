// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::Duration;

use icu_calendar::Iso;
use icu_datetime::fieldsets::{MD, T, YMD, YMDT};
use icu_datetime::input::{Date, DateTime, Time};
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences, NoCalendarFormatter};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ZonedDateTime, civil};

use crate::when::{When, Words};
use crate::wishes::Wishes;

#[cfg(test)]
mod tests;

const MINUTE: Duration = Duration::from_mins(1);
const HOUR: Duration = Duration::from_hours(1);

/// Writes days and moments in one language, as the person wants them.
///
/// The app has one, and makes a new one when the language or the [`Wishes`] change.
#[derive(Debug)]
pub struct Writer(Option<Forms>);

/// Is how each part is written. The data of every language is in the app.
#[derive(Debug)]
struct Forms {
    day: DateTimeFormatter<YMD>,
    day_of_this_year: DateTimeFormatter<MD>,
    day_and_time: DateTimeFormatter<YMDT>,
    time: NoCalendarFormatter<T>,
}

impl Writer {
    /// Takes the tag of a language of the app, such as `en` or `pt-BR`.
    #[must_use]
    pub fn new(language: &str, wishes: &Wishes) -> Self {
        let forms = Forms::new(wishes.joined_with(language)).inspect_err(
            |error| tracing::error!(%error, language, "days are written as 2027-01-30"),
        );
        Self(forms.ok())
    }

    /// Writes the day of a moment with its year, such as "30 January 2027".
    ///
    /// Use [`TimeZone::system`] for the zone. It follows a change of the system within five minutes.
    #[must_use]
    pub fn day(&self, then: Timestamp, zone: &TimeZone) -> String {
        self.write_day(then.to_zoned_datetime(zone.clone()).date())
    }

    /// Says when something was, as somebody would say it now.
    ///
    /// A moment that did not come yet happens when a clock was wrong. It gets its day and time, because
    /// "in 5 minutes" helps nobody who asks for something of the past.
    #[must_use]
    pub fn when(&self, then: Timestamp, now: Timestamp, zone: &TimeZone) -> When {
        let ago = now.duration_since(then);
        let (then, now) = (
            then.to_zoned_datetime(zone.clone()),
            now.to_zoned_datetime(zone.clone()),
        );
        let full = self.write_day_and_time(then.datetime());
        let (words, ask_again_in) = match Duration::try_from(ago) {
            Ok(ago) if ago >= HOUR => self.by_day(&then, &now),
            Ok(ago) if ago >= MINUTE => {
                let rest = ago.as_secs().rem_euclid(60);
                let next = MINUTE.saturating_sub(Duration::from_secs(rest));
                (Words::MinutesAgo(ago.as_secs().div_euclid(60)), Some(next))
            }
            Ok(ago) => (Words::JustNow, Some(MINUTE.saturating_sub(ago))),
            Err(_) if ago > SignedDuration::from_mins(-1) => (Words::JustNow, Some(MINUTE)),
            Err(_) => self.by_day(&then, &now),
        };
        When {
            words,
            full,
            ask_again_in,
        }
    }

    /// Uses the days of the calendar and not 24 hours, so midnight counts.
    fn by_day(&self, then: &ZonedDateTime, now: &ZonedDateTime) -> (Words, Option<Duration>) {
        let (day, today) = (then.date(), now.date());
        let words = if day == today {
            Words::Today(self.write_time(then.time()))
        } else if today.yesterday().is_ok_and(|yesterday| yesterday == day) {
            Words::Yesterday(self.write_time(then.time()))
        } else if self.is_same_year(day, today) {
            Words::Day(self.write_day_of_this_year(day))
        } else {
            let again = (day > today).then(|| until_midnight(now));
            return (Words::Day(self.write_day(day)), again);
        };
        (words, Some(until_midnight(now)))
    }

    fn write_day(&self, day: civil::Date) -> String {
        self.write(day, |forms| Some(forms.day.format(&date(day)?).to_string()))
    }

    fn write_day_of_this_year(&self, day: civil::Date) -> String {
        self.write(day, |forms| {
            Some(forms.day_of_this_year.format(&date(day)?).to_string())
        })
    }

    fn write_time(&self, at: civil::Time) -> String {
        self.write(at.strftime("%H:%M"), |forms| {
            Some(forms.time.format(&time(at)?).to_string())
        })
    }

    fn write_day_and_time(&self, at: civil::DateTime) -> String {
        self.write(at.strftime("%Y-%m-%d %H:%M"), |forms| {
            let at = DateTime {
                date: date(at.date())?,
                time: time(at.time())?,
            };
            Some(forms.day_and_time.format(&at).to_string())
        })
    }

    /// Writes something in the language, or in the form that every language knows.
    fn write(
        &self,
        plain: impl std::fmt::Display,
        written: impl FnOnce(&Forms) -> Option<String>,
    ) -> String {
        self.0
            .as_ref()
            .and_then(written)
            .unwrap_or_else(|| plain.to_string())
    }

    /// Compares the years of the calendar of the person, which can begin in another month.
    fn is_same_year(&self, one: civil::Date, other: civil::Date) -> bool {
        let year = |day| {
            let calendar = self.0.as_ref()?.day.calendar();
            Some(date(day)?.to_calendar(calendar).year().extended_year())
        };
        match (year(one), year(other)) {
            (Some(one), Some(other)) => one == other,
            _ => false,
        }
    }
}

impl Forms {
    fn new(
        asked: DateTimeFormatterPreferences,
    ) -> Result<Self, icu_datetime::DateTimeFormatterLoadError> {
        Ok(Self {
            day: DateTimeFormatter::try_new(asked, YMD::long())?,
            day_of_this_year: DateTimeFormatter::try_new(asked, MD::long())?,
            day_and_time: DateTimeFormatter::try_new(asked, YMD::long().with_time_hm())?,
            time: NoCalendarFormatter::try_new(asked, T::hm())?,
        })
    }
}

/// Returns the time until the next day, and at most a minute, because the clock can change.
fn until_midnight(now: &ZonedDateTime) -> Duration {
    now.tomorrow()
        .and_then(|tomorrow| tomorrow.start_of_day())
        .ok()
        .and_then(|midnight| Duration::try_from(now.duration_until(&midnight)).ok())
        .map_or(MINUTE, |rest| rest.min(MINUTE))
}

fn date(day: civil::Date) -> Option<Date<Iso>> {
    let (month, number) = (
        u8::try_from(day.month()).ok()?,
        u8::try_from(day.day()).ok()?,
    );
    Date::try_new_iso(day.year().into(), month, number).ok()
}

fn time(at: civil::Time) -> Option<Time> {
    let (hour, minute) = (
        u8::try_from(at.hour()).ok()?,
        u8::try_from(at.minute()).ok()?,
    );
    Time::try_new(hour, minute, 0, 0).ok()
}
