// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};

use alacritty_terminal::tty::{Options, Shell};

use crate::environment::Environment;
use crate::launch::Blueprint;
use crate::programs::{StartError, batch_line};

/// Says what `alacritty_terminal` has to start, and which variables it cannot leave out.
///
/// That crate starts the program itself, because it belongs to the pseudo-console. It adds
/// variables to the environment of the app and cannot take one out.
pub(super) fn options(
    blueprint: &Blueprint,
    is_batch: bool,
    of_the_app: &Environment,
) -> Result<(Options, Vec<OsString>), StartError> {
    let text = |text: &OsStr| text.to_str().map(str::to_owned).ok_or(StartError::NotText);
    let program = text(blueprint.program.as_os_str())?;
    let arguments = blueprint
        .arguments
        .iter()
        .map(|argument| text(argument))
        .collect::<Result<Vec<_>, _>>()?;
    let difference = Difference::between(of_the_app, &blueprint.environment);
    let (program, arguments, escape_args) =
        line(&program, arguments, &blueprint.environment, is_batch)?;
    let options = Options {
        shell: Some(Shell::new(program, arguments)),
        working_directory: Some(blueprint.folder.clone()),
        drain_on_exit: true,
        env: difference.set.into_iter().collect(),
        escape_args,
    };
    Ok((options, difference.left_out))
}

/// Is what has to change to get from one environment to another.
struct Difference {
    set: Vec<(String, String)>,
    left_out: Vec<OsString>,
}

impl Difference {
    fn between(from: &Environment, to: &Environment) -> Self {
        let mut difference = Self {
            set: Vec::new(),
            left_out: Vec::new(),
        };
        let lookup = |environment: &Environment, name: &OsStr| {
            environment
                .iter()
                .find(|(other, _)| *other == name)
                .map(|(_, value)| value.to_os_string())
        };
        for (name, value) in to.iter() {
            if lookup(from, name).as_deref() == Some(value) {
                continue;
            }
            match (name.to_str(), value.to_str()) {
                (Some(name), Some(value)) => difference.set.push((name.into(), value.into())),
                _ => difference.left_out.push(name.into()),
            }
        }
        let gone = from
            .iter()
            .map(|(name, _)| name)
            .filter(|name| lookup(to, name).is_none());
        for name in gone {
            match name.to_str() {
                // An empty value is the nearest to no value that this crate can say.
                Some(text) => difference.set.push((text.into(), String::new())),
                None => difference.left_out.push(name.into()),
            }
        }
        difference
    }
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
    use super::*;

    #[test]
    fn a_variable_that_has_to_go_gets_an_empty_value() {
        let environment = |list: &[(&str, &str)]| -> Environment {
            list.iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value)))
                .collect()
        };
        let app = environment(&[("KEPT", "1"), ("GOES", "1"), ("CHANGES", "1")]);
        let program = environment(&[("KEPT", "1"), ("CHANGES", "2")]);

        let difference = Difference::between(&app, &program);
        assert_eq!(difference.left_out, [""; 0]);
        assert_eq!(
            difference.set,
            [
                ("CHANGES".into(), "2".into()),
                ("GOES".into(), String::new())
            ]
        );
    }
}
