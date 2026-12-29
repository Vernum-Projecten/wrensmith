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
pub(super) fn joined(
    of_the_app: &Environment,
    computer: &[Stored],
    user: &[Stored],
) -> Environment {
    let mut environment = of_the_app.clone();
    for stored in user.iter().chain(computer) {
        if environment.get(&stored.name).is_none() {
            environment.set(&stored.name, value_of(stored, of_the_app));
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
                add(&value_of(stored, of_the_app));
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

fn value_of(stored: &Stored, environment: &Environment) -> String {
    if stored.expands {
        expanded(&stored.value, environment)
    } else {
        stored.value.clone()
    }
}

/// Fills in `%NAME%`. A name that is not known stays as it stands, as Windows does it.
///
/// <https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-expandenvironmentstringsw>
fn expanded(text: &str, environment: &Environment) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let known = after.split_once('%').and_then(|(name, behind)| {
            Some((environment.get(name).and_then(OsStr::to_str)?, behind))
        });
        if let Some((value, behind)) = known {
            out.push_str(value);
            rest = behind;
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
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
            "x-%GONE%-100%"
        );
        assert_eq!(expanded("50% %HERE%", &environment), "50% x");
    }
}
