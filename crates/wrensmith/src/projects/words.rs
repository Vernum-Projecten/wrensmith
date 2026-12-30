// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the app writes a folder and a moment.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use gpui_kit::SharedString;
use jiff::Timestamp;
use wrensmith_project::Foreign;

use crate::language::Text;

/// Writes a folder for the screen, with `~` for the home folder on macOS and Linux.
///
/// On Windows it is the whole path, as other editors show it there.
pub(crate) fn folder(path: &Path, home: Option<&Path>) -> SharedString {
    if cfg!(unix)
        && let Some(inside) = home.and_then(|home| path.strip_prefix(home).ok())
    {
        let inside = Foreign::<PathBuf>::from(inside).to_string();
        return if inside.is_empty() {
            "~".into()
        } else {
            format!("~{MAIN_SEPARATOR}{inside}").into()
        };
    }
    Foreign::<PathBuf>::from(path).to_string().into()
}

/// Reads a folder that a person typed, also with `~` at its start.
pub(crate) fn typed(text: &str, home: Option<&Path>) -> PathBuf {
    let text = text.trim();
    let inside = text
        .strip_prefix('~')
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', MAIN_SEPARATOR]));
    match (inside, home) {
        (Some(inside), Some(home)) => {
            let inside = inside.trim_start_matches(['/', MAIN_SEPARATOR]);
            if inside.is_empty() {
                home.to_owned()
            } else {
                home.join(inside)
            }
        }
        _ => text.into(),
    }
}

/// Says how long ago something was. After a month it is the day, as every language writes it.
pub(crate) fn ago(then: Timestamp, now: Timestamp) -> SharedString {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let seconds = now.as_second().saturating_sub(then.as_second());
    let count = |unit: i64| u64::try_from(seconds.div_euclid(unit)).unwrap_or(0);
    match seconds {
        // A clock that was set back gives a moment that did not come yet.
        ..MINUTE => Text::new("projects.opened.now").into(),
        MINUTE..HOUR => Text::new("projects.opened.minutes").count(count(MINUTE), &[]),
        HOUR..DAY => Text::new("projects.opened.hours").count(count(HOUR), &[]),
        _ if seconds < 30 * DAY => Text::new("projects.opened.days").count(count(DAY), &[]),
        _ => {
            let day = then.to_string();
            let day = day.split_once('T').map_or(day.as_str(), |(day, _)| day);
            Text::new("projects.opened.on").with(&[("day", day)])
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use jiff::Timestamp;

    use super::{ago, folder};

    #[test]
    fn a_moment_is_written_as_a_person_says_it() {
        let then: Timestamp = "2026-12-01T10:00:00Z".parse().unwrap();
        for (now, words) in [
            ("2026-12-01T09:00:00Z", "Opened just now"),
            ("2026-12-01T10:00:59Z", "Opened just now"),
            ("2026-12-01T10:01:00Z", "Opened 1 minute ago"),
            ("2026-12-01T10:59:59Z", "Opened 59 minutes ago"),
            ("2026-12-01T12:10:00Z", "Opened 2 hours ago"),
            ("2026-12-02T10:00:00Z", "Opened 1 day ago"),
            ("2026-12-30T10:00:00Z", "Opened 29 days ago"),
            ("2027-02-01T10:00:00Z", "Opened on 2026-12-01"),
        ] {
            assert_eq!(ago(then, now.parse().unwrap()), words, "{now}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_home_folder_is_short_and_can_be_typed() {
        use std::path::PathBuf;

        use super::typed;

        let home = Path::new("/home/ann");
        for (path, words) in [
            ("/home/ann/games", "~/games"),
            ("/home/ann", "~"),
            ("/home/anna/games", "/home/anna/games"),
            ("/srv", "/srv"),
        ] {
            assert_eq!(folder(Path::new(path), Some(home)), words);
            assert_eq!(typed(words, Some(home)), PathBuf::from(path));
        }
        // The home folder of another user is no folder of this one.
        assert_eq!(typed("~bob/x", Some(home)), PathBuf::from("~bob/x"));
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_on_windows_shows_its_whole_path() {
        let home = Path::new(r"C:\Users\Ann");
        for path in [r"C:\Users\Ann\games", r"\\?\C:\Users\Ann\games"] {
            assert_eq!(folder(Path::new(path), Some(home)), r"C:\Users\Ann\games");
        }
    }

    #[test]
    fn a_folder_cannot_show_signs_that_mislead() {
        let shown = folder(Path::new("/x/a\u{202e}b"), None);
        assert!(!shown.contains('\u{202e}'), "{shown}");
    }
}
