// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the app writes a folder and a moment.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use gpui_kit::SharedString;
use wrensmith_project::Foreign;

use crate::language::Text;
use crate::moments::Words;

/// The folder in the home folder that new projects go into.
///
/// It is not in "Documents", because the cloud of the system often copies that one, and a build is very large.
pub(crate) const OWN_FOLDER: &str = "WrensmithProjects";

/// Whether a search in small letters finds a project by its name or its folder.
///
/// Most projects are in [`OWN_FOLDER`], so its name counts only in a path that somebody types.
pub(crate) fn finds(query: &str, name: &str, folder: &str) -> bool {
    let separators = ['/', MAIN_SEPARATOR];
    let (folder, own) = (folder.to_lowercase(), OWN_FOLDER.to_lowercase());
    let in_folder = if query.contains(separators) {
        folder.contains(query)
    } else {
        let mut parts = folder.split(separators);
        parts.any(|part| part != own && part.contains(query))
    };
    name.to_lowercase().contains(query) || in_folder
}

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

/// Says when a project was opened.
pub(crate) fn opened(words: Words) -> SharedString {
    match words {
        Words::JustNow => Text::new("projects.opened.now").into(),
        Words::MinutesAgo(count) => Text::new("projects.opened.minutes").count(count, &[]),
        Words::Today(time) => Text::new("projects.opened.today").with(&[("time", &time)]),
        Words::Yesterday(_) => Text::new("projects.opened.yesterday").into(),
        Words::Day(day) => Text::new("projects.opened.on").with(&[("day", &day)]),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{MAIN_SEPARATOR, Path};

    use super::{finds, folder, opened};
    use crate::moments::Words;

    #[test]
    fn a_moment_is_written_as_a_person_says_it() {
        for (when, words) in [
            (Words::JustNow, "Opened just now"),
            (Words::MinutesAgo(1), "Opened 1 minute ago"),
            (Words::MinutesAgo(59), "Opened 59 minutes ago"),
            (Words::Today("14:05".to_owned()), "Opened today at 14:05"),
            (Words::Yesterday("09:12".to_owned()), "Opened yesterday"),
            (Words::Day("12 December".to_owned()), "Opened 12 December"),
        ] {
            assert_eq!(opened(when), words);
        }
    }

    #[test]
    fn the_folder_of_our_own_finds_nothing_by_its_name_alone() {
        let owl =
            format!("~{MAIN_SEPARATOR}WrensmithProjects{MAIN_SEPARATOR}birds{MAIN_SEPARATOR}owl");
        let typed = format!("wrensmithprojects{MAIN_SEPARATOR}birds");
        for (query, is_found) in [
            ("", true),
            ("night", true),
            ("owl", true),
            ("bird", true),
            (&typed, true),
            ("wren", false),
            ("projects", false),
        ] {
            assert_eq!(finds(query, "Night flight", &owl), is_found, "{query}");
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
