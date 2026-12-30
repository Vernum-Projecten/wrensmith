// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app in a folder of its own. Nothing here reads the home folder or the shell of the user.

use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use wrensmith_process::{
    Environment, Folder, Kept, Output, Program, Programs, RequestError, Running, Setup, Start,
    StartError, UserChoice, Word,
};
use wrensmith_project::look::look_at;
use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion, TrustedProject};
use wrensmith_project::{Build, Folders};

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

    /// Writes a script that takes the place of the app as the guard.
    ///
    /// macOS also starts programs through the app, and the helper does that part.
    #[cfg(unix)]
    pub(crate) fn guard(&self, name: &str, text: &str) -> std::io::Result<PathBuf> {
        self.program(
            name,
            &format!(
                "[ \"$1\" = --wrensmith-becomes-program ] && exec \"{HELPER}\" \"$@\"\n{text}"
            ),
        )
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

/// Trusts a folder, as somebody who pressed the button.
pub(crate) fn trusted(app: &App, folder: &Path) -> Result<TrustedProject, Box<dyn Error>> {
    let folders = Folders::inside(&app.path("app data"), Build::Release);
    let question = TrustQuestion::about(&look_at(folder)?, &OwnFolders::default());
    Ok(TrustFile::new(&folders).user_trusts(&question)?.project)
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

/// Is a place where the helper calls when it holds its file.
pub(crate) struct Bell(TcpListener);

impl Bell {
    pub(crate) fn new() -> std::io::Result<Self> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map(Self)
    }

    /// Returns the port, as an argument for the helper.
    pub(crate) fn port(&self) -> std::io::Result<Word> {
        Ok(Word::number(self.0.local_addr()?.port().into()))
    }

    /// Waits until the helper has called.
    pub(crate) fn rings(self) -> bool {
        in_time(move || self.0.accept().is_ok()).unwrap_or(false)
    }
}

/// Does something that waits, and gives up after some time.
pub(crate) fn in_time<T: Send + 'static>(wait: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tell, told) = mpsc::channel();
    thread::spawn(move || tell.send(wait()));
    told.recv_timeout(LONG).ok()
}

/// Makes a file that is a pipe, so that reading it waits for whoever writes there.
#[cfg(unix)]
pub(crate) fn named_pipe(
    app: &App,
    programs: &Programs,
    name: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    let pipe = app.path(name);
    let start = app.start("mkfifo")?.argument(Word::path(&pipe)?);
    let ended = programs.start(start)?.wait(LONG);
    assert_eq!(ended, Some(wrensmith_process::Ended::Code(0)));
    Ok(pipe)
}

/// Waits until the process that holds this file is gone.
pub(crate) fn is_freed(file: &Path) -> std::io::Result<bool> {
    let file = File::open(file)?;
    Ok(in_time(move || file.lock().is_ok()).unwrap_or(false))
}

/// Says whether the process that held this file is gone already.
///
/// Windows unlocks the files of a process a moment after its end, so there it may take a while.
/// NOTE: Microsoft, `LockFileEx`, <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-lockfileex>
pub(crate) fn is_gone(file: &Path) -> std::io::Result<bool> {
    if cfg!(windows) {
        is_freed(file)
    } else {
        Ok(!is_held(file)?)
    }
}
