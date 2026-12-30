// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::HashMap;
use std::ffi::OsStr;

use alacritty_terminal::tty::{Options, Shell};

use crate::environment::Environment;
use crate::launch::Blueprint;
use crate::programs::{StartError, batch_line};

/// Says what `alacritty_terminal` has to start.
///
/// That crate starts the program itself, because it belongs to the pseudo-console. It adds
/// variables to the environment of the app and cannot take one out.
pub(super) fn options(
    blueprint: &Blueprint,
    is_batch: bool,
    of_the_app: &Environment,
) -> Result<Options, StartError> {
    let text = |text: &OsStr| text.to_str().map(str::to_owned).ok_or(StartError::NotText);
    let program = text(blueprint.program.as_os_str())?;
    let arguments = blueprint
        .arguments
        .iter()
        .map(|argument| text(argument))
        .collect::<Result<Vec<_>, _>>()?;
    let (program, arguments, escape_args) =
        line(&program, arguments, &blueprint.environment, is_batch)?;
    Ok(Options {
        shell: Some(Shell::new(program, arguments)),
        working_directory: Some(blueprint.folder.clone()),
        drain_on_exit: true,
        env: difference(of_the_app, &blueprint.environment),
        escape_args,
    })
}

/// Returns what has to change to get from one environment to the other.
///
/// Windows does not tell `Path` from `PATH`, and `alacritty_terminal` keeps only one of the two. So
/// each variable is in the answer once, in the way that [`Environment`] compares names.
fn difference(from: &Environment, to: &Environment) -> HashMap<String, String> {
    let mut set = HashMap::new();
    let mut lost = 0_usize;
    let mut add = |name: &OsStr, value: &OsStr| {
        if let (Some(name), Some(value)) = (name.to_str(), value.to_str()) {
            set.insert(name.to_owned(), value.to_owned());
        } else {
            lost = lost.saturating_add(1);
        }
    };
    for (name, value) in to.iter() {
        if from.get(name) != Some(value) {
            add(name, value);
        }
    }
    for (name, _) in from.iter().filter(|(name, _)| to.get(name).is_none()) {
        // An empty value is the nearest to no value that this crate can say.
        add(name, OsStr::new(""));
    }
    if lost > 0 {
        tracing::warn!(lost, "a terminal cannot change variables that are no text");
    }
    set
}

/// Puts the program between quotes, and a batch file into `cmd.exe`.
///
/// The terminal hands one line to Windows, which would try `C:\Program.exe` first for a
/// program in `C:\Program Files`.
/// <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw>
fn line(
    program: &str,
    arguments: Vec<String>,
    environment: &Environment,
    is_batch: bool,
) -> Result<(String, Vec<String>, bool), StartError> {
    if !is_batch {
        return Ok((format!("\"{program}\""), arguments, true));
    }
    let shell = crate::environment::folder_of_windows(environment).join(r"System32\cmd.exe");
    let line = batch_line(program, &arguments)?;
    let options = ["/e:ON", "/v:OFF", "/d", "/c"].map(str::to_owned);
    Ok((
        format!("\"{}\"", shell.display()),
        options.into_iter().chain([line]).collect(),
        false,
    ))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn environment(list: &[(&str, &str)]) -> Environment {
        list.iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    fn changes(from: &[(&str, &str)], to: &[(&str, &str)]) -> Vec<(String, String)> {
        let difference = difference(&environment(from), &environment(to));
        let mut changes: Vec<_> = difference.into_iter().collect();
        changes.sort();
        changes
    }

    #[test]
    fn a_variable_that_has_to_go_gets_an_empty_value() {
        assert_eq!(
            changes(
                &[("KEPT", "1"), ("GOES", "1"), ("CHANGES", "1")],
                &[("KEPT", "1"), ("CHANGES", "2")]
            ),
            [
                ("CHANGES".into(), "2".into()),
                ("GOES".into(), String::new())
            ]
        );
    }

    /// With both spellings in the answer, half of all programs got an empty `PATH`.
    #[test]
    fn a_name_with_another_spelling_is_the_same_variable() {
        let app = [("Path", r"C:\Windows")];
        let more = [("PATH", r"C:\Windows;C:\tools")];
        let expected = [("PATH".into(), r"C:\Windows;C:\tools".into())];
        assert_eq!(changes(&app, &more), expected);
        assert_eq!(changes(&app, &[("PATH", r"C:\Windows")]), []);
    }
}
