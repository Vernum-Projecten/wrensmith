// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says about a version, a download and a problem.

use std::path::Path;
use std::time::SystemTime;

use gpui_kit::SharedString;
use wrensmith_update::{Amount, Offer, Problem};

use crate::language::Text;

/// The version that runs.
pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");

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

/// Says below the heading which version a person has, and how large the new one is when the app gets it.
pub(super) fn about(offer: &Offer, has_download: bool) -> SharedString {
    match offer.size.filter(|_| has_download) {
        Some(size) => Text::new("updates.new.about_with_size")
            .with(&[("version", VERSION), ("size", &megabytes(size))]),
        None => Text::new("updates.new.about").with(&[("version", VERSION)]),
    }
}

/// Says when the app last looked.
pub(crate) fn checked(then: Option<SystemTime>, now: SystemTime) -> SharedString {
    let Some(then) = then else {
        return Text::new("updates.checked.never").into();
    };
    match passed(then, now) {
        Passed::Moments => Text::new("updates.checked.now").into(),
        Passed::Minutes(count) => Text::new("updates.checked.minutes").count(count, &[]),
        Passed::Hours(count) => Text::new("updates.checked.hours").count(count, &[]),
        Passed::Days(count) => Text::new("updates.checked.days").count(count, &[]),
    }
}

/// Says that there is nothing newer, and when that was found out.
pub(super) fn newest(checked: SystemTime, now: SystemTime) -> SharedString {
    let values = [("version", VERSION)];
    match passed(checked, now) {
        Passed::Moments => Text::new("updates.newest.what").with(&values),
        Passed::Minutes(count) => Text::new("updates.newest.minutes").count(count, &values),
        Passed::Hours(count) => Text::new("updates.newest.hours").count(count, &values),
        Passed::Days(count) => Text::new("updates.newest.days").count(count, &values),
    }
}

enum Passed {
    Moments,
    Minutes(u64),
    Hours(u64),
    Days(u64),
}

/// Returns how long ago something was, in the largest unit.
fn passed(then: SystemTime, now: SystemTime) -> Passed {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    // A clock that was set back gives a moment that did not come yet.
    let seconds = now
        .duration_since(then)
        .map_or(0, |passed| passed.as_secs());
    match seconds {
        ..MINUTE => Passed::Moments,
        MINUTE..HOUR => Passed::Minutes(seconds.div_euclid(MINUTE)),
        HOUR..DAY => Passed::Hours(seconds.div_euclid(HOUR)),
        _ => Passed::Days(seconds.div_euclid(DAY)),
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
        Problem::NothingFits(_) => Text::new("updates.problem.nothing_fits"),
        Problem::WrongDate(_) => Text::new("updates.problem.wrong_date"),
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
    use std::time::{Duration, SystemTime};

    use wrensmith_update::{Amount, Change, Fits, Offer, Version};

    use super::{about, checked, long_amount, megabytes, percent};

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
            fits: Fits::Yes,
            newer: None,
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
    fn the_last_check_is_told_as_a_person_says_it() {
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let after = |seconds| checked(Some(then), then + Duration::from_secs(seconds));
        assert_eq!(checked(None, then), "Never");
        assert_eq!(checked(Some(then), SystemTime::UNIX_EPOCH), "Just now");
        assert_eq!(after(59), "Just now");
        assert_eq!(after(60), "1 minute ago");
        assert_eq!(after(7200), "2 hours ago");
        assert_eq!(after(200_000), "2 days ago");
    }
}
