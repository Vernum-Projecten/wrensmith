// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;

/// The endings that Windows itself can start. `PATHEXT` can also name scripts, which need
/// another program.
const STARTABLE: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

/// Returns the endings of a program in the order of the user, or none outside Windows.
pub(super) fn endings(pathext: Option<&OsStr>) -> Vec<String> {
    if cfg!(windows) {
        in_pathext(pathext.and_then(OsStr::to_str))
    } else {
        Vec::new()
    }
}

fn in_pathext(pathext: Option<&str>) -> Vec<String> {
    let listed: Vec<String> = pathext
        .unwrap_or_default()
        .split(';')
        .map(|ending| ending.trim().to_ascii_lowercase())
        .filter(|ending| STARTABLE.contains(&ending.as_str()))
        .collect();
    if listed.is_empty() {
        STARTABLE.map(str::to_owned).to_vec()
    } else {
        listed
    }
}

/// Returns the names of files that a name can stand for, and whether each is a batch file.
///
/// Without endings, as on macOS and Linux, a name only stands for itself. On Windows a name
/// with a known ending is looked for as it is first.
pub(super) fn candidates(name: &str, endings: &[String]) -> Vec<(String, bool)> {
    if endings.is_empty() {
        return vec![(name.to_owned(), false)];
    }
    let lower = name.to_ascii_lowercase();
    let is_batch = |ending: &str| matches!(ending, ".bat" | ".cmd");
    let own = STARTABLE
        .iter()
        .find(|ending| lower.len() > ending.len() && lower.ends_with(*ending))
        .map(|ending| (name.to_owned(), is_batch(ending)));
    own.into_iter()
        .chain(
            endings
                .iter()
                .map(|ending| (format!("{name}{ending}"), is_batch(ending))),
        )
        .collect()
}

/// Says whether a text is only a name, without a folder or a drive.
pub(super) fn is_plain(name: &str) -> bool {
    // Windows cuts dots and spaces off the end, and then the name is another one.
    let ends_well = !name.ends_with(['.', ' ']);
    !name.is_empty() && ends_well && !name.contains(['/', '\\', ':', '\0', '"', '\r', '\n'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(name: &str, endings: &[String]) -> Vec<String> {
        candidates(name, endings)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn the_order_of_the_user_counts_and_scripts_are_left_out() {
        let endings = in_pathext(Some(".CMD;.VBS;.EXE; .bat ;;.PY"));
        assert_eq!(endings, [".cmd", ".exe", ".bat"]);
        assert_eq!(
            names("claude", &endings),
            ["claude.cmd", "claude.exe", "claude.bat"]
        );
    }

    #[test]
    fn a_missing_list_means_the_usual_endings() {
        assert_eq!(in_pathext(None), STARTABLE);
        assert_eq!(in_pathext(Some(".VBS")), STARTABLE);
    }

    #[test]
    fn a_name_with_an_ending_is_looked_for_first() {
        let endings = in_pathext(Some(".EXE;.CMD"));
        assert_eq!(
            candidates("Tool.CMD", &endings),
            [
                ("Tool.CMD".to_owned(), true),
                ("Tool.CMD.exe".to_owned(), false),
                ("Tool.CMD.cmd".to_owned(), true),
            ]
        );
        assert_eq!(
            names("python3.12", &endings),
            ["python3.12.exe", "python3.12.cmd"]
        );
    }

    #[test]
    fn a_file_without_an_ending_does_not_count_on_windows() {
        assert!(!names("claude", &in_pathext(None)).contains(&"claude".to_owned()));
        assert_eq!(names("claude", &[]), ["claude"]);
    }

    #[test]
    fn a_name_that_windows_would_change_is_refused() {
        for name in ["git.", "git ", "c:git", "a\\b", "a/b", "a\"b", ""] {
            assert!(!is_plain(name), "{name}");
        }
        assert!(is_plain("rust-analyzer") && is_plain("python3.12"));
    }
}
