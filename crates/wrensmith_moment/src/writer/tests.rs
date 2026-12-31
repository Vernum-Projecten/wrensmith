// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use jiff::SignedDuration;

use super::*;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn zone(name: &str) -> TimeZone {
    TimeZone::get(name).unwrap()
}

/// Takes only the language of a tag for the app, because the rest comes from the system.
fn writer(tag: &str) -> Writer {
    let language = tag.split('-').next().unwrap();
    Writer::new(language, &Wishes::like(tag).unwrap())
}

/// Seen in Amsterdam on Saturday 30 January 2027, at 14:05.
#[test]
fn a_moment_is_said_as_a_person_says_it() {
    let (writer, zone) = (writer("en-NL"), zone("Europe/Amsterdam"));
    let now = at("2027-01-30T13:05:00Z");
    for (then, words, again) in [
        ("2027-01-30T13:05:00Z", Words::JustNow, 60),
        ("2027-01-30T13:04:01Z", Words::JustNow, 1),
        ("2027-01-30T13:04:00Z", Words::MinutesAgo(1), 60),
        ("2027-01-30T12:59:50Z", Words::MinutesAgo(5), 50),
        ("2027-01-30T12:05:01Z", Words::MinutesAgo(59), 1),
        ("2027-01-30T12:05:00Z", Words::Today("13:05".into()), 60),
        ("2027-01-29T23:00:00Z", Words::Today("00:00".into()), 60),
        ("2027-01-29T22:59:00Z", Words::Yesterday("23:59".into()), 60),
        ("2027-01-28T23:00:00Z", Words::Yesterday("00:00".into()), 60),
        ("2027-01-28T22:59:00Z", Words::Day("28 January".into()), 60),
        ("2026-12-31T23:00:00Z", Words::Day("1 January".into()), 60),
        (
            "2026-12-31T22:59:00Z",
            Words::Day("31 December 2026".into()),
            60,
        ),
        (
            "1970-01-01T00:00:00Z",
            Words::Day("1 January 1970".into()),
            60,
        ),
    ] {
        let when = writer.when(at(then), now, &zone);
        assert_eq!(when.words, words, "{then}");
        assert_eq!(when.ask_again_in, Duration::from_secs(again), "{then}");
    }
}

/// The clock was wrong when it was written down, or it is wrong now.
#[test]
fn a_moment_that_did_not_come_yet_has_its_day_and_time() {
    let (writer, zone) = (writer("en-NL"), zone("Europe/Amsterdam"));
    let now = at("2027-01-30T13:05:00Z");
    for (then, words) in [
        ("2027-01-30T13:05:59Z", Words::JustNow),
        ("2027-01-30T13:06:00Z", Words::JustNow),
        ("2027-01-30T13:06:01Z", Words::Today("14:06".into())),
        ("2027-01-31T13:05:00Z", Words::Day("31 January".into())),
        ("2031-01-31T13:05:00Z", Words::Day("31 January 2031".into())),
    ] {
        let when = writer.when(at(then), now, &zone);
        assert_eq!(when.words, words, "{then}");
    }
}

#[test]
fn midnight_changes_the_words() {
    let (writer, zone) = (writer("en-NL"), zone("Europe/Amsterdam"));
    let then = at("2027-01-30T21:30:00Z");
    let before = writer.when(then, at("2027-01-30T22:59:30Z"), &zone);
    assert_eq!(before.words, Words::Today("22:30".into()));
    assert_eq!(before.ask_again_in, Duration::from_secs(30));
    let after = writer.when(then, at("2027-01-30T23:00:00Z"), &zone);
    assert_eq!(after.words, Words::Yesterday("22:30".into()));
    // Two minutes before midnight is no other day for somebody who asks five minutes later.
    let short = writer.when(
        at("2027-01-30T22:58:00Z"),
        at("2027-01-30T23:03:00Z"),
        &zone,
    );
    assert_eq!(short.words, Words::MinutesAgo(5));
}

/// The clock of Amsterdam goes from 02:00 to 03:00 on 28 March 2027, and that day has 23 hours.
#[test]
fn a_day_with_another_length_is_one_day() {
    let (writer, zone) = (writer("en-NL"), zone("Europe/Amsterdam"));
    for (then, now, words) in [
        (
            "2027-03-27T23:10:00Z",
            "2027-03-28T21:50:00Z",
            Words::Today("00:10".into()),
        ),
        (
            "2027-03-27T23:10:00Z",
            "2027-03-28T22:10:00Z",
            Words::Yesterday("00:10".into()),
        ),
    ] {
        assert_eq!(writer.when(at(then), at(now), &zone).words, words, "{now}");
    }
}

#[test]
fn the_day_is_that_of_the_zone() {
    let writer = writer("en-NL");
    let then = at("2027-01-30T23:30:00Z");
    for (name, day) in [
        ("UTC", "30 January 2027"),
        ("Europe/Amsterdam", "31 January 2027"),
        ("America/New_York", "30 January 2027"),
        ("Pacific/Kiritimati", "31 January 2027"),
    ] {
        assert_eq!(writer.day(then, &zone(name)), day, "{name}");
    }
}

/// The language is one of the app, and the rest is what the system says.
#[test]
fn each_language_has_its_own_form() {
    let (then, zone) = (at("2027-01-30T14:05:00Z"), zone("UTC"));
    let next_year = at("2028-01-30T14:05:00Z");
    for (tag, this_year, full) in [
        ("en-NL", "30 January", "30 January 2027 at 14:05"),
        ("en-US", "January 30", "January 30, 2027 at 2:05\u{202f}PM"),
        ("en-US-u-hc-h23", "January 30", "January 30, 2027 at 14:05"),
        (
            "en-NL-u-hc-h12",
            "30 January",
            "30 January 2027 at 2:05\u{202f}pm",
        ),
        ("nl-NL", "30 januari", "30 januari 2027 om 14:05"),
        ("de-DE", "30. Januar", "30. Januar 2027 um 14:05"),
        ("ja-JP", "1月30日", "2027年1月30日 14:05"),
        ("ar-EG", "30 يناير", "30 يناير 2027 في 2:05 م"),
        ("he-IL", "30 בינואר", "30 בינואר 2027 בשעה 14:05"),
        ("th-TH", "30 มกราคม", "30 มกราคม 2570 เวลา 14:05"),
        (
            "en-TH-u-ca-gregory-hc-h23",
            "January 30",
            "January 30, 2027 at 14:05",
        ),
        (
            "en-NL-u-ca-buddhist",
            "30 January",
            "30 January 2570 BE at 14:05",
        ),
        (
            "en-NL-u-ca-japanese",
            "30 January",
            "30 January 9 Reiwa at 14:05",
        ),
        ("en-NL-u-ca-hebrew", "22 Shevat", "22 Shevat 5787 at 14:05"),
    ] {
        let writer = writer(tag);
        let now = at("2027-02-03T08:00:00Z");
        let when = writer.when(then, now, &zone);
        assert_eq!(when.words, Words::Day(this_year.into()), "{tag}");
        assert_eq!(when.full, full, "{tag}");
        // The day with its year is the beginning of the full words in each of these languages.
        let later = writer.when(then, next_year, &zone);
        let Words::Day(with_year) = later.words else {
            panic!("{later:?}");
        };
        assert!(full.starts_with(&with_year), "{tag}: {with_year}");
        assert_eq!(writer.day(then, &zone), with_year, "{tag}");
    }
}

/// The year of Persia began on 21 March 2026.
#[test]
fn the_year_is_that_of_the_calendar() {
    let (writer, zone) = (writer("en-IR-u-ca-persian"), zone("UTC"));
    let now = at("2027-01-30T12:00:00Z");
    for (then, words) in [
        ("2026-03-21T12:00:00Z", "Farvardin 1"),
        ("2026-03-20T12:00:00Z", "Esfand 29, 1404 AP"),
    ] {
        let when = writer.when(at(then), now, &zone);
        assert_eq!(when.words, Words::Day(words.into()), "{then}");
    }
}

/// Hebrew has no letters for the years before its first one, and `icu_datetime` then panics in a debug build.
#[test]
fn every_language_writes_every_calendar_at_both_ends_of_time() {
    let ends =
        [Timestamp::MIN, Timestamp::MAX].map(|end| end.to_zoned_datetime(TimeZone::UTC).date());
    let years = [
        -9998, -3761, -1, 0, 1, 2, 622, 1000, 1582, 1900, 2027, 2240, 9998, 9999,
    ];
    let days = years.map(|year| civil::date(year, 6, 30));
    let days: Vec<_> = ends.into_iter().chain(days).collect();
    for language in [
        "en", "nl", "de", "ja", "ar", "he", "th", "zh", "zh-Hant", "fa", "hi", "am", "ko", "ru",
    ] {
        for calendar in [
            "gregory",
            "buddhist",
            "chinese",
            "coptic",
            "dangi",
            "ethioaa",
            "ethiopic",
            "hebrew",
            "indian",
            "islamic",
            "islamic-civil",
            "islamic-tbla",
            "islamic-umalqura",
            "japanese",
            "persian",
            "roc",
        ] {
            let wishes = Wishes::like(&format!("en-NL-u-ca-{calendar}")).unwrap();
            let writer = Writer::new(language, &wishes);
            assert!(writer.0.is_some(), "{language} {calendar}");
            for day in &days {
                let plain = day.strftime("%Y-%m-%d").to_string();
                let written = writer.write_day(*day);
                let is_far = !(1..=9999).contains(&day.year());
                assert_eq!(written == plain, is_far, "{language} {calendar} {written}");
                assert_ne!(writer.write_day_of_this_year(*day), "");
                assert_ne!(writer.write_day_and_time(day.at(14, 5, 0, 0)), "");
            }
        }
    }
}

/// The day and the full text name a far year in the same way.
#[test]
fn a_far_year_is_the_same_with_and_without_a_time() {
    let writer = writer("en-NL");
    let day = civil::date(-3761, 6, 30);
    assert_eq!(writer.write_day(day), "-3761-06-30");
    assert_eq!(writer.write_day_of_this_year(day), "-3761-06-30");
    let full = writer.write_day_and_time(day.at(14, 5, 0, 0));
    assert_eq!(full, "-3761-06-30 14:05");
}

/// Who asks again in time never shows words that are no longer right.
#[test]
fn the_words_are_right_until_it_is_time_to_ask_again() {
    let (writer, zone) = (writer("en-NL"), zone("Europe/Amsterdam"));
    let nearly = Duration::from_nanos(1);
    for now in [
        "2027-01-30T13:05:00Z",
        "2027-01-30T22:59:20.5Z",
        "2027-03-28T00:59:59Z",
    ] {
        let now = at(now);
        // From an hour and a bit ago to three minutes ahead, never on a whole second.
        for step in 0..5_000 {
            let ago = SignedDuration::from_millis(3_700_123 - step * 777);
            let then = now - ago;
            let first = writer.when(then, now, &zone);
            assert!(!first.ask_again_in.is_zero() && first.ask_again_in <= MINUTE);
            let last = writer.when(then, now + first.ask_again_in.saturating_sub(nearly), &zone);
            assert_eq!(first.words, last.words, "{then} seen {now}");
        }
    }
}

/// Somebody flies to New York with the window open.
#[test]
fn another_zone_is_seen_within_a_minute() {
    let writer = writer("en-NL");
    let (then, now) = (at("2026-12-31T23:30:00Z"), at("2027-06-01T12:00:00Z"));
    for (name, day) in [
        ("Europe/Amsterdam", "1 January"),
        ("America/New_York", "31 December 2026"),
    ] {
        let when = writer.when(then, now, &zone(name));
        assert_eq!(when.words, Words::Day(day.into()), "{name}");
        assert_eq!(when.ask_again_in, MINUTE, "{name}");
    }
}

/// A language without data, and a text that is no language, still give a day.
#[test]
fn an_unknown_language_still_gives_a_day() {
    for language in ["tlh", "x", "", "en_US"] {
        let day = Writer::new(language, &Wishes::default())
            .day(at("2027-01-30T12:00:00Z"), &TimeZone::UTC);
        assert!(
            day.contains("2027") && day.contains("30"),
            "{language}: {day}"
        );
    }
}

/// Portuguese of Brazil is a language of its own, and the person can live anywhere.
#[test]
fn the_region_of_the_person_is_stronger_than_the_one_of_the_language() {
    let clock = |language, person| {
        let wishes = Wishes::like(person).unwrap();
        let writer = Writer::new(language, &wishes);
        let then = at("2027-01-30T14:05:00Z");
        writer.when(then, then, &TimeZone::UTC).full
    };
    assert_eq!(clock("pt-BR", "en-US"), "30 de janeiro de 2027 às 14:05");
    assert_eq!(clock("en-US", "nl-NL"), "30 January 2027 at 14:05");
    assert_eq!(clock("en-US", "nl"), "January 30, 2027 at 2:05\u{202f}PM");
}

#[test]
fn a_writer_without_data_uses_the_form_of_everybody() {
    let writer = Writer(None);
    let when = writer.when(
        at("2027-01-30T14:05:00Z"),
        at("2027-02-03T08:00:00Z"),
        &TimeZone::UTC,
    );
    assert_eq!(when.words, Words::Day("2027-01-30".into()));
    assert_eq!(when.full, "2027-01-30 14:05");
}
