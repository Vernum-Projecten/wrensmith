// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::Arc;

use super::{Programs, TerminalError};
use crate::environment::Environment;
use crate::request::Start;

/// Says what the terminal has to start, in the form that `alacritty_terminal` takes.
///
/// That crate starts the program itself, because it belongs to the pseudo-terminal. It adds
/// variables to the environment of the app and cannot take one out, so this holds the
/// difference with the environment that every other program gets.
///
/// ```text
/// let ready = programs.for_terminal(start)?;
/// let options = tty::Options {
///     shell: Some(tty::Shell::new(ready.program, ready.arguments)),
///     working_directory: Some(ready.folder),
///     env: ready.environment.into_iter().collect(),
///     escape_args: ready.escape_arguments, // only exists on Windows
///     ..tty::Options::default()
/// };
/// let pty = tty::new(&options, size, window)?;
/// let adopted = programs.adopt("claude", pty.child().id())?; // macOS and Linux
/// let adopted = programs.adopt(pty.child_watcher().raw_handle())?; // Windows
/// ```
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ForTerminal {
    /// The program, ready for the start of a command line on Windows.
    pub program: String,
    /// Its arguments.
    pub arguments: Vec<String>,
    /// Whether the terminal has to quote the arguments, on Windows.
    pub escape_arguments: bool,
    /// The variables to add to the environment of the app.
    pub environment: Vec<(String, String)>,
    /// The folder to run in.
    pub folder: PathBuf,
    /// Variables that are not as they should be in the terminal, so tell it when one matters.
    ///
    /// Their value is no text, or it is Windows and they had to go. The terminal gives a
    /// program there every variable of the app, and has no way to leave one out.
    pub left_out: Vec<OsString>,
}

impl std::fmt::Debug for ForTerminal {
    // The environment and the arguments can hold keys.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForTerminal")
            .field("program", &self.program)
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// Is a program that the terminal started and that ends with the app.
#[derive(Debug)]
#[must_use = "dropping it ends the program"]
pub struct Adopted {
    #[cfg(unix)]
    life: Arc<crate::launch::Life>,
    #[cfg(windows)]
    job: Arc<crate::ending::AdoptingJob>,
}

impl Programs {
    /// Finds a program for the terminal and says how to start it there.
    ///
    /// The rules are those of [`Programs::start`]. Input and output of the [`Start`] do not
    /// count, because the terminal is both.
    ///
    /// # Errors
    ///
    /// Returns a [`TerminalError`] that says what was wrong.
    pub fn for_terminal(&self, start: Start) -> Result<ForTerminal, TerminalError> {
        let (_, is_batch, blueprint) = self.prepare(start)?;
        #[cfg(unix)]
        let _: bool = is_batch;
        let text = |text: &OsStr| {
            text.to_str()
                .map(str::to_owned)
                .ok_or(TerminalError::NotText)
        };
        let program = text(blueprint.program.as_os_str())?;
        let arguments = blueprint
            .arguments
            .iter()
            .map(|argument| text(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let difference = Difference::between(
            &self.inner.setup.environment,
            &blueprint.environment,
            cfg!(unix),
        );
        let (program, arguments, escape_arguments) = command(
            &program,
            arguments,
            #[cfg(unix)]
            &difference.removed,
            #[cfg(windows)]
            &blueprint.environment,
            #[cfg(windows)]
            is_batch,
        )?;
        Ok(ForTerminal {
            program,
            arguments,
            escape_arguments,
            environment: difference.set,
            folder: blueprint.folder,
            left_out: difference.left_out,
        })
    }

    /// Makes a program that the terminal started end with the app. Call it right after the start.
    ///
    /// This can wait two seconds for the guard and the disk, so call it in the background.
    ///
    /// The program has to lead a session of its own, as `alacritty_terminal` does it. The
    /// terminal stays the one that collects it.
    ///
    /// # Errors
    ///
    /// Returns [`TerminalError::Follow`] when the system gives no thread. End the program then.
    #[cfg(unix)]
    pub fn adopt(&self, name: &str, id: u32) -> Result<Adopted, TerminalError> {
        self.inner
            .list
            .adopt(name, id)
            .map(|life| Adopted { life })
            .map_err(TerminalError::Follow)
    }

    /// Makes a program that the terminal started end with the app. Call it right after the start.
    ///
    /// # Errors
    ///
    /// Returns [`TerminalError::Follow`] when the program cannot be put into a job. End the
    /// program then.
    #[cfg(windows)]
    pub fn adopt(
        &self,
        process: std::os::windows::io::RawHandle,
    ) -> Result<Adopted, TerminalError> {
        self.inner
            .list
            .adopt(process)
            .map(|job| Adopted { job })
            .map_err(TerminalError::Follow)
    }
}

impl Adopted {
    /// Ends the program and everything that it started.
    ///
    /// It is asked first, and what is left after `limit` is ended by the system.
    ///
    /// # Errors
    ///
    /// Returns an [`EndError`](crate::EndError) when a process stays.
    #[cfg(unix)]
    pub fn end(&self, limit: std::time::Duration) -> Result<(), crate::EndError> {
        self.life.end(limit).map(drop)
    }

    /// Ends the program and everything that it started, at once.
    ///
    /// Close the terminal first to ask the program.
    #[cfg(windows)]
    pub fn end(&self) {
        self.job.end();
    }
}

impl Drop for Adopted {
    fn drop(&mut self) {
        #[cfg(windows)]
        self.job.end();
        #[cfg(unix)]
        super::running::end_in_the_background(&self.life);
    }
}

/// Is what has to change to get from one environment to another.
struct Difference {
    set: Vec<(String, String)>,
    removed: Vec<OsString>,
    left_out: Vec<OsString>,
}

impl Difference {
    /// Without `can_remove`, what has to go is reported as left out.
    fn between(from: &Environment, to: &Environment, can_remove: bool) -> Self {
        let mut difference = Self {
            set: Vec::new(),
            removed: Vec::new(),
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
            .filter(|name| lookup(to, name).is_none())
            .map(OsStr::to_os_string);
        if can_remove {
            difference.removed.extend(gone);
        } else {
            difference.left_out.extend(gone);
        }
        difference
    }
}

/// Puts `env -u NAME` in front when a variable has to go, such as one of an `AppImage`.
///
/// Only names stand in that command, because other users can read the command of a program.
#[cfg(unix)]
fn command(
    program: &str,
    arguments: Vec<String>,
    removed: &[OsString],
) -> Result<(String, Vec<String>, bool), TerminalError> {
    if removed.is_empty() {
        return Ok((program.into(), arguments, false));
    }
    // `env` would read a path with this sign as a variable.
    if program.contains('=') {
        return Err(TerminalError::Start(super::StartError::Argument));
    }
    let mut all = Vec::new();
    for name in removed {
        let name = name.to_str().ok_or(TerminalError::NotText)?;
        all.extend(["-u".to_owned(), name.to_owned()]);
    }
    all.push(program.into());
    all.extend(arguments);
    Ok(("/usr/bin/env".into(), all, false))
}

/// Puts the program between quotes, and a batch file into `cmd.exe`.
///
/// The terminal hands one line to Windows, which would try `C:\Program.exe` first for a
/// program in `C:\Program Files`.
/// <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw>
#[cfg(windows)]
fn command(
    program: &str,
    arguments: Vec<String>,
    environment: &Environment,
    is_batch: bool,
) -> Result<(String, Vec<String>, bool), TerminalError> {
    if !is_batch {
        return Ok((format!("\"{program}\""), arguments, true));
    }
    let shell = crate::environment::folder_of_windows(environment).join(r"System32\cmd.exe");
    let line = super::batch::line(program, &arguments)?;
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
    fn a_variable_that_cannot_go_is_reported() {
        let environment = |list: &[(&str, &str)]| -> Environment {
            list.iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value)))
                .collect()
        };
        let app = environment(&[("KEPT", "1"), ("GOES", "1"), ("CHANGES", "1")]);
        let program = environment(&[("KEPT", "1"), ("CHANGES", "2")]);

        let difference = Difference::between(&app, &program, true);
        assert_eq!(difference.removed, ["GOES"]);
        assert_eq!(difference.left_out, [""; 0]);

        let difference = Difference::between(&app, &program, false);
        assert_eq!(difference.removed, [""; 0]);
        assert_eq!(difference.left_out, ["GOES"]);
        assert_eq!(difference.set, [("CHANGES".into(), "2".into())]);
    }
}
