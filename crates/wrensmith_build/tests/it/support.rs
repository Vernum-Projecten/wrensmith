// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app and a project in folders of their own.

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use wrensmith_build::{Build, BuildEvent, BuildMessage, Outcome, Progress};
use wrensmith_process::{Environment, Programs, Setup};
use wrensmith_project::look::{Found, Game, look_at};
use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion, TrustedProject};
use wrensmith_project::{Build as AppBuild, Folders};

pub(crate) type Answer = Result<(), Box<dyn Error>>;

/// Longer than anything here needs. It only runs out when a test fails.
pub(crate) const LONG: Duration = Duration::from_secs(60);

pub(crate) struct App {
    folder: tempfile::TempDir,
    variables: Vec<(OsString, OsString)>,
}

impl App {
    pub(crate) fn new() -> std::io::Result<Self> {
        let mut app = Self {
            folder: tempfile::tempdir()?,
            variables: Vec::new(),
        };
        // The folder of this Cargo also has its compiler, so no other one is used.
        let tools = Path::new(env!("CARGO")).parent().map(Path::to_owned);
        let usual = std::env::var_os("PATH").unwrap_or_default();
        let folders = tools.into_iter().chain(std::env::split_paths(&usual));
        let path = std::env::join_paths(folders).map_err(std::io::Error::other)?;
        app.set("PATH", path);
        app.set("HOME", app.path("home"));
        app.set("CARGO_HOME", app.path("home/.cargo"));
        // The user of this computer may have settings that sign or change things.
        app.set("GIT_CONFIG_GLOBAL", app.path("home/.gitconfig"));
        fs::create_dir_all(app.path("home"))?;
        #[cfg(unix)]
        {
            let shell = app.script("shell", "for command; do :; done\neval \"$command\"")?;
            app.set("SHELL", shell);
        }
        for name in [
            "CARGO_BUILD_JOBS",
            "SystemRoot",
            "PATHEXT",
            "ComSpec",
            "TEMP",
            "TMP",
            "USERPROFILE",
            "SystemDrive",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
        ] {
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

    /// Writes a script that can be started, and that stands for a program of the system.
    #[cfg(unix)]
    pub(crate) fn script(&self, name: &str, text: &str) -> std::io::Result<PathBuf> {
        use std::os::unix::fs::PermissionsExt as _;
        let file = self.path(name);
        self.write(name, &format!("#!/bin/sh\n{text}\n"))?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
        Ok(file)
    }

    pub(crate) fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        let file = self.path(name);
        fs::create_dir_all(file.parent().unwrap_or(&file))?;
        fs::write(file, text)
    }

    /// Opens what starts programs, with what the system knows about the user of this computer.
    pub(crate) fn open(&self) -> Result<Arc<Programs>, Box<dyn Error>> {
        Ok(Arc::new(Programs::open(self.setup())?))
    }

    /// The same, with nothing but the variables of the test. On Windows the `PATH` in the registry
    /// has the tools of the computer, so only this one can be without them.
    pub(crate) fn open_alone(&self) -> Result<Arc<Programs>, Box<dyn Error>> {
        let mut setup = self.setup();
        setup.asks_the_system = false;
        Ok(Arc::new(Programs::open(setup)?))
    }

    /// Opens it, and then the file of the app is gone, as after an update.
    #[cfg(unix)]
    pub(crate) fn open_without_the_app(&self) -> Result<Arc<Programs>, Box<dyn Error>> {
        let mut setup = self.setup();
        setup.app = self.script("app", "exit 0")?;
        let app = setup.app.clone();
        setup.asks_the_system = false;
        let programs = Arc::new(Programs::open(setup)?);
        std::fs::remove_file(app)?;
        Ok(programs)
    }

    /// Opens it on a computer that holds up every start.
    #[cfg(unix)]
    pub(crate) fn open_on_a_full_computer(&self) -> Result<Arc<Programs>, Box<dyn Error>> {
        let mut setup = self.setup();
        // Only a start hangs. The guard of the programs would stay behind after the test.
        let hangs = "[ \"$1\" = --wrensmith-becomes-program ] && exec /bin/sleep 100";
        setup.app = self.script("full", hangs)?;
        setup.start_limit = Duration::from_millis(500);
        setup.asks_the_system = false;
        Ok(Arc::new(Programs::open(setup)?))
    }

    /// Opens it for a person whose shell takes too long to say where the programs are.
    #[cfg(unix)]
    pub(crate) fn open_with_a_slow_shell(&mut self) -> Result<Arc<Programs>, Box<dyn Error>> {
        self.set("PATH", self.path("empty"));
        self.set("SHELL", self.script("slow", "exec /bin/sleep 60")?);
        let mut setup = self.setup();
        setup.shell_limit = Duration::from_millis(300);
        Ok(Arc::new(Programs::open(setup)?))
    }

    fn setup(&self) -> Setup {
        let environment: Environment = self.variables.iter().cloned().collect();
        let helper = env!("CARGO_BIN_EXE_wrensmith_build_helper").into();
        let mut setup = Setup::new(environment, helper, self.path("records"));
        setup.shell_limit = LONG * 2;
        setup
    }

    /// Writes a game that uses a crate called `bevy` in its own folder, so nothing is downloaded.
    pub(crate) fn game(&self, main: &str) -> std::io::Result<PathBuf> {
        self.write(
            "game/Cargo.toml",
            "[package]\nname = \"game\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [dependencies]\nbevy = { path = \"bevy\" }\n[workspace]\n",
        )?;
        self.write("game/src/main.rs", main)?;
        self.write(
            "game/bevy/Cargo.toml",
            "[package]\nname = \"bevy\"\nversion = \"0.20.1\"\nedition = \"2024\"\n",
        )?;
        self.write("game/bevy/src/lib.rs", "pub fn run() {}\n")?;
        Ok(self.path("game"))
    }

    /// Trusts a project, as somebody who pressed the button.
    pub(crate) fn trust(&self, folder: &Path) -> Result<TrustedProject, Box<dyn Error>> {
        self.trust_as(folder, &OwnFolders::default())
    }

    /// The same, for somebody with these folders and settings.
    pub(crate) fn trust_as(
        &self,
        folder: &Path,
        own: &OwnFolders,
    ) -> Result<TrustedProject, Box<dyn Error>> {
        let folders = Folders::inside(&self.path("app"), AppBuild::Release);
        let question = TrustQuestion::about(&look_at(folder)?, own);
        Ok(TrustFile::new(&folders).user_trusts(&question)?.project)
    }
}

/// Returns the one game in a folder.
pub(crate) fn the_game(folder: &Path) -> Result<Game, Box<dyn Error>> {
    match look_at(folder)?.found {
        Found::Game(game) => Ok(*game),
        other => Err(format!("{other:?}").into()),
    }
}

/// Everything that a build told.
#[derive(Debug)]
pub(crate) struct Told {
    pub(crate) progress: Vec<Progress>,
    pub(crate) messages: Vec<BuildMessage>,
    pub(crate) outcome: Outcome,
}

/// Listens to a build until its end.
pub(crate) fn listen(build: &Build, limit: Duration) -> Result<Told, Box<dyn Error>> {
    let (mut progress, mut messages) = (Vec::new(), Vec::new());
    loop {
        match build.wait(limit) {
            None => return Err(format!("nothing happened: {}", build.details()).into()),
            Some(BuildEvent::Progress(one)) => progress.push(one),
            Some(BuildEvent::Message(one)) => messages.push(one),
            Some(BuildEvent::Finished(outcome)) => {
                return Ok(Told {
                    progress,
                    messages,
                    outcome,
                });
            }
        }
    }
}
