// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};

use super::Environment;

/// Is one value in the registry of Windows.
#[derive(Clone)]
pub(super) struct Stored {
    pub(super) name: String,
    pub(super) value: String,
    /// The value names other variables between percent signs.
    pub(super) expands: bool,
}

/// Joins what the registry says now with what the app was started with.
///
/// Windows gives a program the values of the moment it started. The registry also has the
/// ones of a tool that was installed since. `PATH` is that of the computer, then that of the
/// user, then what only the app had. For every other variable the app's own value wins, and
/// new ones are added.
///
/// A new one that names a variable that nobody has is left out. As a folder in `TMP` it would
/// not exist, and the linker of Microsoft then fails instead of looking at `TEMP`.
/// <https://learn.microsoft.com/en-us/cpp/error-messages/tool-errors/linker-tools-error-lnk1104>
pub(super) fn joined(
    of_the_app: &Environment,
    computer: &[Stored],
    user: &[Stored],
) -> Environment {
    let mut environment = of_the_app.clone();
    // Windows fills in the values that name others last.
    // https://learn.microsoft.com/en-us/windows/win32/sysinfo/registry-value-types
    for expands in [false, true] {
        for stored in user.iter().chain(computer) {
            let is_path = stored.name.eq_ignore_ascii_case("PATH");
            if stored.expands != expands || is_path || environment.get(&stored.name).is_some() {
                continue;
            }
            match value_of(stored, &environment) {
                Expanded::Whole(value) => environment.set(&stored.name, value),
                Expanded::WithUnknown(_) => {
                    tracing::debug!(name = stored.name, "a variable names an unknown one");
                }
            }
        }
    }
    let mut folders: Vec<String> = Vec::new();
    let mut add = |list: &str| {
        for folder in list.split(';').filter(|folder| !folder.trim().is_empty()) {
            let same = |known: &String| {
                known
                    .trim_end_matches('\\')
                    .eq_ignore_ascii_case(folder.trim_end_matches('\\'))
            };
            if !folders.iter().any(same) {
                folders.push(folder.to_owned());
            }
        }
    };
    for list in [computer, user] {
        for stored in list {
            if stored.name.eq_ignore_ascii_case("PATH") {
                let (Expanded::Whole(list) | Expanded::WithUnknown(list)) =
                    value_of(stored, &environment);
                add(&list);
            }
        }
    }
    if let Some(path) = of_the_app.get("PATH").and_then(OsStr::to_str) {
        add(path);
    }
    if !folders.is_empty() {
        environment.set("PATH", OsString::from(folders.join(";")));
    }
    environment
}

/// Is a text in which the names between percent signs are filled in.
#[derive(Debug, PartialEq, Eq)]
enum Expanded {
    Whole(String),
    /// A name in it is not known.
    WithUnknown(String),
}

fn value_of(stored: &Stored, environment: &Environment) -> Expanded {
    if stored.expands {
        expanded(&stored.value, environment)
    } else {
        Expanded::Whole(stored.value.clone())
    }
}

/// Fills in `%NAME%`. A name that is not known stays as it stands, as Windows does it.
///
/// <https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-expandenvironmentstringsw>
fn expanded(text: &str, environment: &Environment) -> Expanded {
    let mut out = String::new();
    let mut all_known = true;
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let named = after.split_once('%');
        let known = named.and_then(|(name, behind)| {
            Some((environment.get(name).and_then(OsStr::to_str)?, behind))
        });
        if let Some((value, behind)) = known {
            out.push_str(value);
            rest = behind;
        } else {
            // One percent sign alone is only text.
            all_known &= named.is_none();
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    if all_known {
        Expanded::Whole(out)
    } else {
        Expanded::WithUnknown(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(name: &str, value: &str) -> Stored {
        Stored {
            name: name.into(),
            value: value.into(),
            expands: value.contains('%'),
        }
    }

    fn app(variables: &[(&str, &str)]) -> Environment {
        variables
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    #[test]
    fn a_tool_that_was_installed_since_is_in_the_path() {
        let environment = joined(
            &app(&[
                ("PATH", r"C:\Windows;D:\only-here"),
                ("USERPROFILE", r"C:\Users\me"),
            ]),
            &[stored("PATH", r"C:\WINDOWS\;C:\Program Files\Git\cmd")],
            &[stored("PATH", r"%USERPROFILE%\.cargo\bin;;")],
        );
        assert_eq!(
            environment.get("PATH"),
            Some(OsStr::new(
                r"C:\WINDOWS\;C:\Program Files\Git\cmd;C:\Users\me\.cargo\bin;D:\only-here"
            ))
        );
    }

    #[test]
    fn the_own_value_of_the_app_wins_and_new_variables_are_added() {
        let environment = joined(
            &app(&[("MODE", "app")]),
            &[stored("MODE", "computer"), stored("NEW", "computer")],
            &[stored("NEW", "user")],
        );
        assert_eq!(environment.get("MODE"), Some(OsStr::new("app")));
        assert_eq!(environment.get("NEW"), Some(OsStr::new("user")));
    }

    #[test]
    fn an_unknown_name_between_percent_signs_stays() {
        let environment = app(&[("HERE", "x")]);
        assert_eq!(
            expanded("%HERE%-%GONE%-100%", &environment),
            Expanded::WithUnknown("x-%GONE%-100%".into())
        );
        assert_eq!(
            expanded("%HERE% 100%", &environment),
            Expanded::Whole("x 100%".into())
        );
    }

    /// Someone installs a tool that puts `%TOOL%\bin` in the path, while the app runs.
    #[test]
    fn a_value_can_name_a_variable_that_is_new_as_well() {
        let environment = joined(
            &app(&[("PATH", r"C:\Windows")]),
            &[
                stored("PATH", r"%TOOL%\bin"),
                stored("TOOL", r"C:\tool"),
                stored("DATA", r"%TOOL%\data"),
            ],
            &[],
        );
        let path = OsStr::new(r"C:\tool\bin;C:\Windows");
        assert_eq!(environment.get("PATH"), Some(path));
        assert_eq!(environment.get("DATA"), Some(OsStr::new(r"C:\tool\data")));
    }

    #[test]
    fn a_folder_that_names_an_unknown_variable_does_not_replace_a_good_one() {
        let environment = joined(
            &app(&[("TEMP", r"C:\good")]),
            &[],
            &[stored("TMP", r"%USERPROFILE%\AppData\Local\Temp")],
        );
        assert_eq!(environment.get("TMP"), None);
        assert_eq!(environment.get("TEMP"), Some(OsStr::new(r"C:\good")));
    }
}
