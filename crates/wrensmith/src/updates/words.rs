// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says about a version, a download and a problem.

use std::path::Path;

use gpui_kit::SharedString;
use wrensmith_update::{Amount, Offer, Problem, Version, is_test};

use crate::language::Text;
use crate::moments::Words;

/// The version that runs.
pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Returns the version that runs, as a person reads it.
pub(crate) fn this_version() -> SharedString {
    named(VERSION)
}

/// Says of a test version which finished one it belongs to.
pub(crate) fn named(version: &str) -> SharedString {
    match version.parse().ok().filter(is_test) {
        Some(test) => {
            let finished = finished(&test);
            Text::new("updates.test_version").with(&[("version", version), ("finished", &finished)])
        }
        None => version.to_owned().into(),
    }
}

/// Returns the version that people test with this one.
fn finished(version: &Version) -> String {
    Version::new(version.major, version.minor, version.patch).to_string()
}

/// Returns a size as the systems and browsers show a download, never as zero.
fn megabytes(bytes: u64) -> String {
    const MEGABYTE: u64 = 1_000_000;
    let rounded = bytes.saturating_add(500_000).div_euclid(MEGABYTE);
    rounded.max(u64::from(bytes > 0)).to_string()
}

/// Returns how far a download is in hundredths, when somebody said how large it is.
pub(super) fn percent(amount: Amount) -> Option<u8> {
    let total = amount.total.filter(|total| *total > 0)?;
    let part = (u128::from(amount.done.min(total)) * 100).div_euclid(u128::from(total));
    u8::try_from(part).ok()
}

pub(super) fn short_amount(amount: Amount) -> SharedString {
    if let Some(percent) = percent(amount) {
        let percent = percent.to_string();
        return Text::new("updates.button.percent").with(&[("percent", &percent)]);
    }
    let done = megabytes(amount.done);
    Text::new("updates.button.megabytes").with(&[("done", &done)])
}

pub(super) fn long_amount(amount: Amount) -> SharedString {
    let done = megabytes(amount.done);
    match amount.total {
        Some(total) => {
            let total = megabytes(total);
            Text::new("updates.loading.of").with(&[("done", &done), ("total", &total)])
        }
        None => Text::new("updates.loading.so_far").with(&[("done", &done)]),
    }
}

/// Says how much of a download is there, in the list of background work.
pub(super) fn done_of(amount: Amount) -> SharedString {
    let done = megabytes(amount.done);
    match amount.total {
        Some(total) => {
            let total = megabytes(total);
            Text::new("work.update.of").with(&[("done", &done), ("total", &total)])
        }
        None => Text::new("work.update.so_far").with(&[("done", &done)]),
    }
}

/// Says below the heading whether the new one is a test version, which version a person has, and how large the new one
/// is when the app gets it.
pub(super) fn about(offer: &Offer, has_download: bool) -> SharedString {
    let version = this_version();
    let words = match offer.size.filter(|_| has_download) {
        Some(size) => Text::new("updates.new.about_with_size")
            .with(&[("version", &version), ("size", &megabytes(size))]),
        None => Text::new("updates.new.about").with(&[("version", &version)]),
    };
    if !is_test(&offer.version) {
        return words;
    }
    let finished = finished(&offer.version);
    let test = Text::new("updates.new.test").with(&[("finished", &finished)]);
    format!("{test} {words}").into()
}

/// Says when the app last looked.
pub(crate) fn checked(words: Words) -> SharedString {
    match words {
        Words::JustNow => Text::new("updates.checked.now").into(),
        Words::MinutesAgo(count) => Text::new("updates.checked.minutes").count(count, &[]),
        Words::Today(time) => Text::new("updates.checked.today").with(&[("time", &time)]),
        Words::Yesterday(time) => Text::new("updates.checked.yesterday").with(&[("time", &time)]),
        Words::Day(day) => day.into(),
    }
}

/// Says that there is nothing newer, and when that was found out.
pub(super) fn newest(words: Words) -> SharedString {
    let version = this_version();
    let version = ("version", version.as_str());
    match words {
        Words::JustNow => Text::new("updates.newest.what").with(&[version]),
        Words::MinutesAgo(count) => Text::new("updates.newest.minutes").count(count, &[version]),
        Words::Today(time) => Text::new("updates.newest.today").with(&[version, ("time", &time)]),
        Words::Yesterday(time) => {
            Text::new("updates.newest.yesterday").with(&[version, ("time", &time)])
        }
        Words::Day(day) => Text::new("updates.newest.on").with(&[version, ("day", &day)]),
    }
}

/// Whether the words about a problem send the person to the log.
pub(super) const fn says_more_in_the_log(problem: &Problem) -> bool {
    matches!(problem, Problem::Other(_))
}

/// What the window says about a problem with a folder: what is wrong, the folder, and what helps.
pub(super) fn about_a_folder(problem: &Problem) -> Option<(Text, &Path, Text)> {
    Some(match problem {
        Problem::NoFolder { folder, .. } => (
            Text::new("updates.problem.no_folder.what"),
            folder,
            Text::new("updates.problem.no_folder.way"),
        ),
        Problem::NotAFolder(folder) => (
            Text::new("updates.problem.not_a_folder.what"),
            folder,
            Text::new("updates.problem.not_a_folder.way"),
        ),
        Problem::OutsideOfTheProfile(folder) => (
            Text::new("updates.problem.outside_of_the_profile.what"),
            folder,
            Text::new("updates.problem.outside_of_the_profile.way"),
        ),
        _ => return None,
    })
}

/// Says what went wrong and what helps.
pub(super) fn problem(problem: &Problem, offer: Option<&Offer>) -> SharedString {
    let text = match problem {
        Problem::NoAnswer(_) => Text::new("updates.problem.no_answer"),
        Problem::NotReadable(_) => Text::new("updates.problem.not_readable"),
        Problem::TooManyQuestions => Text::new("updates.problem.too_many_questions"),
        Problem::DiskFull(_) => Text::new("updates.problem.disk_full"),
        Problem::NotAllowed(_) => Text::new("updates.problem.not_allowed"),
        Problem::WrongPlace(_) if cfg!(target_os = "macos") => {
            Text::new("updates.problem.not_in_applications")
        }
        Problem::WrongPlace(_) => Text::new("updates.problem.wrong_place"),
        Problem::NotWhole(_) => Text::new("updates.problem.not_whole"),
        Problem::DoesNotStart(_) => {
            let version = offer.map_or_else(String::new, |offer| offer.version.to_string());
            return Text::new("updates.problem.does_not_start").with(&[("version", &version)]);
        }
        Problem::AnotherInstallation(_) => Text::new("updates.problem.another_installation"),
        Problem::TooSlow(_) => Text::new("updates.problem.too_slow"),
        Problem::NotInPlace(version) => {
            let version = version.to_string();
            return Text::new("updates.problem.not_in_place").with(&[("version", &version)]);
        }
        _ => Text::new("updates.problem.not_known"),
    };
    text.into()
}

#[cfg(test)]
pub(super) mod tests {
    use wrensmith_update::{Amount, Change, Offer, Version};

    use super::{about, checked, long_amount, megabytes, named, newest, percent, this_version};
    use crate::moments::Words;

    pub(crate) fn offer() -> Offer {
        Offer {
            version: Version::new(0, 3, 0),
            released: None,
            size: Some(48_200_000),
            changes: vec![Change {
                version: Version::new(0, 3, 0),
                heading: "30 January 2027".to_owned(),
                text: "## New\n- One".to_owned(),
            }],
            page: None,
            deb: None,
        }
    }

    #[test]
    fn a_size_is_never_nothing_while_something_came() {
        for (bytes, expected) in [
            (0, "0"),
            (1, "1"),
            (1_499_999, "1"),
            (1_500_000, "2"),
            (u64::MAX, "18446744073709"),
        ] {
            assert_eq!(megabytes(bytes), expected, "{bytes}");
        }
    }

    #[test]
    fn a_download_says_how_far_it_is() {
        for (done, total, part, words) in [
            (0, Some(48_000_000), Some(0), "Downloading, 0 of 48 MB."),
            (
                48_000_000,
                Some(48_000_000),
                Some(100),
                "Downloading, 48 of 48 MB.",
            ),
            (9, Some(3), Some(100), "Downloading, 1 of 1 MB."),
            (9, Some(0), None, "Downloading, 1 of 0 MB."),
            (31_000_000, None, None, "Downloading, 31 MB so far."),
        ] {
            let amount = Amount { done, total };
            assert_eq!(percent(amount), part, "{amount:?}");
            let expected = format!("{words} You can go on working.");
            assert_eq!(long_amount(amount), expected);
        }
    }

    #[test]
    fn the_size_is_told_only_to_who_downloads_it_here() {
        assert!(about(&offer(), true).contains("The download is 48 MB."));
        assert!(!about(&offer(), false).contains("MB"));
        let unknown = Offer {
            size: None,
            ..offer()
        };
        assert!(!about(&unknown, true).contains("MB"));
    }

    #[test]
    fn a_test_version_names_the_finished_one() {
        assert_eq!(named("0.3.0"), "0.3.0");
        assert_eq!(named("0.3.0-rc.1"), "0.3.0-rc.1, a test version of 0.3.0");
        let test = Offer {
            version: "0.4.0-beta.2".parse().unwrap(),
            ..offer()
        };
        let words = about(&test, true);
        let first = "It is a test version of 0.4.0 and can have more faults. You have ";
        assert!(words.starts_with(first), "{words}");
        // The app that runs this can be a test version itself.
        let words = about(&offer(), true);
        let first = format!("You have {}.", this_version());
        assert!(words.starts_with(&first), "{words}");
    }

    #[test]
    fn the_last_check_is_told_as_a_person_says_it() {
        for (when, words) in [
            (Words::JustNow, "Just now"),
            (Words::MinutesAgo(1), "1 minute ago"),
            (Words::Today("14:05".to_owned()), "Today at 14:05"),
            (Words::Yesterday("09:12".to_owned()), "Yesterday at 09:12"),
            (Words::Day("12 December".to_owned()), "12 December"),
        ] {
            assert_eq!(checked(when), words);
        }
        let on = newest(Words::Day("12 December".to_owned()));
        assert!(on.ends_with("Checked on 12 December."), "{on}");
    }
}
