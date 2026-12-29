// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app in a folder of its own. Nothing here reads the home folder or the shell of the user.

use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use notify::Watcher as _;

use wrensmith_process::{
    Environment, Folder, Kept, Output, Program, Programs, RequestError, Running, Setup, Start,
    StartError, UserChoice, Word,
};

pub(crate) type Answer = Result<(), Box<dyn Error>>;

/// Longer than anything here needs. It only runs out when a test fails.
pub(crate) const LONG: Duration = Duration::from_secs(60);

pub(crate) const HELPER: &str = env!("CARGO_BIN_EXE_wrensmith_process_helper");

pub(crate) struct App {
    pub(crate) folder: tempfile::TempDir,
    pub(crate) variables: Vec<(OsString, OsString)>,
}

impl App {
    /// Makes an app whose user has a shell that answers at once.
    pub(crate) fn new() -> std::io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let mut app = Self {
            variables: Vec::new(),
            folder,
        };
        app.set("HOME", app.path("").as_os_str());
        #[cfg(unix)]
        {
            app.set("PATH", "/usr/bin:/bin");
            app.shell(ANSWERS)?;
        }
        // Without these, Windows itself cannot start a program or an interpreter.
        #[cfg(windows)]
        for name in ["SystemRoot", "PATH", "PATHEXT", "ComSpec", "TEMP"] {
            if let Some(value) = std::env::var_os(name) {
                app.set(name, value);
            }
        }
        Ok(app)
    }

    pub(crate) fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.variables.retain(|(known, _)| known != name);
        self.variables.push((name.into(), value.into()));
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Gives the user a shell that does what the text says.
    #[cfg(unix)]
    pub(crate) fn shell(&mut self, text: &str) -> std::io::Result<()> {
        let shell = self.program("shell", text)?;
        self.set("SHELL", shell);
        Ok(())
    }

    /// Writes a script that can be started.
    #[cfg(unix)]
    pub(crate) fn program(&self, name: &str, text: &str) -> std::io::Result<PathBuf> {
        use std::os::unix::fs::PermissionsExt as _;
        let file = self.path(name);
        std::fs::create_dir_all(file.parent().unwrap_or(&file))?;
        std::fs::write(&file, format!("#!/bin/sh\n{text}\n"))?;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
        Ok(file)
    }

    pub(crate) fn setup(&self) -> Setup {
        let environment: Environment = self.variables.iter().cloned().collect();
        let mut setup = Setup::new(environment, HELPER.into(), self.path("records"));
        // On a busy computer the usual limit can pass before a shell runs at all.
        setup.shell_limit = LONG * 2;
        setup
    }

    pub(crate) fn open(&self) -> Result<Programs, StartError> {
        Programs::open(self.setup())
    }

    /// Describes the start of a program that the user chose.
    pub(crate) fn start(&self, program: impl AsRef<Path>) -> Result<Start, RequestError> {
        let program = program.as_ref().to_string_lossy().into_owned();
        Ok(Start::new(
            Program::chosen(UserChoice::made_by_the_user(program)),
            Folder::elsewhere(self.folder.path())?,
        )
        .output(Output::Keep { bytes: 1_000_000 })
        .errors(Output::Keep { bytes: 1_000_000 }))
    }

    /// Starts the helper that locks `mine`, with a child that locks `child`.
    pub(crate) fn family(
        &self,
        programs: &Programs,
        task: &'static str,
    ) -> Result<Running, Box<dyn Error>> {
        let start = self
            .start(HELPER)?
            .argument(Word::fixed(task))
            .argument(Word::path(&self.path("mine"))?)
            .argument(Word::path(&self.path("child"))?);
        let running = programs.start(start)?;
        assert_eq!(said(running.output()), "held\n");
        Ok(running)
    }
}

/// A shell that sets a `PATH` of its own and then does what it is told.
#[cfg(unix)]
pub(crate) const ANSWERS: &str = r#"
PATH="/from/the/shell:$PATH"; export PATH
for command; do :; done
eval "$command""#;

/// A script that hands over to a new process ten times. The last one locks `file`.
#[cfg(unix)]
pub(crate) fn relay(file: &Path) -> String {
    format!(
        "next() {{ if [ $1 -eq 0 ]; then exec \"{HELPER}\" hold \"{}\"; fi; sleep 0.3; next $(($1 - 1)) & }}\nnext 10 &",
        file.display()
    )
}

/// Returns the next words of a program.
pub(crate) fn said(output: Option<&Kept>) -> String {
    let Some(output) = output else {
        return "no output is kept".to_owned();
    };
    if output.wait(LONG) {
        output.take().text
    } else {
        "nothing".to_owned()
    }
}

/// Returns all that a program says until it ends.
pub(crate) fn all_said(running: &Running) -> String {
    let Some(output) = running.output() else {
        return "no output is kept".to_owned();
    };
    if output.wait_for_the_end(LONG) {
        output.take().text
    } else {
        "it did not end".to_owned()
    }
}

/// Says whether a living process holds this file.
pub(crate) fn is_held(file: &Path) -> std::io::Result<bool> {
    Ok(File::open(file)?.try_lock().is_err())
}

/// Waits until something is true, and asks again when the folder changes.
///
/// A busy macOS can tell of a change much later, so it also asks once a second.
pub(crate) fn becomes_true(
    folder: &Path,
    mut is_true: impl FnMut() -> std::io::Result<bool>,
) -> Result<bool, Box<dyn Error>> {
    let (tell, changed) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(tell)?;
    watcher.watch(folder, notify::RecursiveMode::Recursive)?;
    let begun = Instant::now();
    while !is_true()? {
        if begun.elapsed() > LONG {
            return Ok(false);
        }
        // What changed does not matter, and neither does it when nothing did.
        drop(changed.recv_timeout(Duration::from_secs(1)));
    }
    Ok(true)
}

/// Waits until the process that holds this file is gone.
pub(crate) fn is_freed(file: &Path) -> std::io::Result<bool> {
    let file = File::open(file)?;
    let (tell, freed) = mpsc::channel();
    thread::spawn(move || tell.send(file.lock().is_ok()));
    Ok(freed.recv_timeout(LONG).unwrap_or(false))
}
