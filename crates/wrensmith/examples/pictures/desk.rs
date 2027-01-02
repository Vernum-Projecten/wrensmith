// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A computer in a temporary folder, with a home folder, tools and projects of its own, so that
//! nothing touches what the person has. The tests use it too.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, Global};
use jiff::tz::TimeZone;
use wrensmith::{Disk, NewUpdater, Outside, Trash, Writing};
use wrensmith_build::computer::Places;
use wrensmith_moment::Wishes;
use wrensmith_process::{Environment, Setup};
use wrensmith_project::{Build, Folders, Surroundings, System, readable};

/// Longer than the shell of this computer needs. It only runs out when something is wrong.
pub(crate) const LONG: Duration = Duration::from_secs(180);

/// The folder of a desk. It goes away when the desk and the app are both gone.
struct Around(tempfile::TempDir);

impl Drop for Around {
    fn drop(&mut self) {
        // A program that is just ended can still write and remove files, and that disturbs this.
        for _ in 0..200 {
            let _removed = fs::remove_dir_all(self.0.path());
            if !self.0.path().exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// Keeps the folder of the desk as long as the app.
struct Used(#[expect(dead_code, reason = "it only has to live")] Arc<Around>);

impl Global for Used {}

pub(crate) struct Desk {
    real: PathBuf,
    around: Arc<Around>,
    /// A program that begins as the app does, and so can start others.
    helper: PathBuf,
    variables: Vec<(OsString, OsString)>,
    pub(crate) system: System,
    /// Whether the shell or the registry says what programs get.
    pub(crate) asks_the_system: bool,
    /// What looks for new versions of the app.
    pub(crate) updater: Option<NewUpdater>,
    /// How days are written, which is the same on every computer.
    pub(crate) writing: Writing,
}

impl Desk {
    /// Makes a computer with the tools of this one.
    pub(crate) fn new(helper: PathBuf) -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let mut desk = Self {
            // The system names a folder in this way, and macOS has a link here. No variable of
            // Windows has the sign that it puts before it.
            real: readable(&fs::canonicalize(folder.path())?).into_owned(),
            around: Arc::new(Around(folder)),
            helper,
            variables: Vec::new(),
            system: System::current(),
            // On Windows the tools of the real computer are only in the registry.
            asks_the_system: cfg!(windows),
            updater: None,
            writing: Writing {
                wishes: Wishes::like("en-NL").unwrap_or_default(),
                zone: TimeZone::UTC,
            },
        };
        // The folder of this Cargo also has its compiler, so no other one is used.
        let cargo = std::env::var_os("CARGO").map(PathBuf::from);
        let own = cargo.and_then(|cargo| Some(cargo.parent()?.to_owned()));
        let usual = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::iter::once(desk.path("tools")).chain(own);
        let path = std::env::join_paths(folders.chain(std::env::split_paths(&usual)));
        desk.set("PATH", path.map_err(io::Error::other)?);
        desk.set("HOME", desk.home());
        desk.set("CARGO_HOME", desk.home().join(".cargo"));
        desk.set("CARGO_NET_OFFLINE", "true");
        // The user of this computer may have settings that sign or change things.
        desk.set("GIT_CONFIG_GLOBAL", desk.home().join(".gitconfig"));
        desk.set("GIT_CONFIG_NOSYSTEM", "1");
        fs::create_dir_all(desk.home())?;
        #[cfg(unix)]
        {
            desk.script("shell", "for command; do :; done\neval \"$command\"")?;
            desk.set("SHELL", desk.path("shell"));
            if System::current() == System::Linux {
                // A computer that runs the tests does not need the libraries of Bevy.
                desk.script("tools/pkg-config", "exit 0")?;
                desk.script("tools/ldconfig", "echo libxkbcommon-x11.so.0")?;
            }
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
                desk.set(name, value);
            }
        }
        Ok(desk)
    }

    /// Puts an engine beside the app. This computer may have one there already, or none.
    ///
    /// `app` begins as the app does, and a small program is copied faster than the real one.
    pub(crate) fn has_engine(&mut self, app: &Path, engine: &Path) -> io::Result<()> {
        let folder = self.path("programs");
        fs::create_dir_all(&folder)?;
        let put = |program: &Path, name: &str| {
            let to = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            fs::copy(program, &to).map(|_| to)
        };
        self.helper = put(app, "wrensmith")?;
        put(engine, "wrensmith_engine").map(drop)
    }

    /// Keeps the folder until the app is gone too, because the app writes there until then.
    pub(crate) fn is_used_by(&self, cx: &mut App) {
        cx.set_global(Used(Arc::clone(&self.around)));
    }

    pub(crate) fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.variables.retain(|(known, _)| known != name);
        self.variables.push((name.into(), value.into()));
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.real.join(name)
    }

    pub(crate) fn home(&self) -> PathBuf {
        self.path("ann")
    }

    /// Returns a folder of the person, where new projects go too.
    pub(crate) fn games(&self) -> PathBuf {
        self.home().join("WrensmithProjects")
    }

    /// Returns the folders of the app.
    pub(crate) fn folders(&self) -> io::Result<Folders> {
        let surroundings = Surroundings {
            system: System::current(),
            home: Some(self.home()),
            temporary: self.real.clone(),
            variables: std::collections::BTreeMap::new(),
        };
        Folders::find(Build::Release, &surroundings).map_err(io::Error::other)
    }

    /// Makes the app speak this language from its start on.
    pub(crate) fn speak(&self, language: &str) -> io::Result<()> {
        let text = format!("interface.language = \"{language}\"\n");
        write(&self.folders()?.settings().join("settings.toml"), &text)
    }

    pub(crate) fn outside(&self) -> Outside {
        let environment: Environment = self.variables.iter().cloned().collect();
        let mut setup = Setup::new(environment, self.helper.clone(), self.path("records"));
        setup.shell_limit = LONG;
        setup.asks_the_system = self.asks_the_system;
        let is_real = self.system == System::current();
        let mut places = Places::usual(self.path("neutral"));
        if !is_real {
            places.system = self.system;
            places.program_files = Some(self.path("Program Files"));
            places.os_release = vec![self.path("os-release")];
            places.apple = self.path("apple");
        }
        let (silent, held) = (self.path("silent"), self.path("held"));
        // It says nothing while the file `silent` is there, and `held` tells that a look waits.
        let disk = Disk::that_first(move || {
            while silent.exists() {
                drop(fs::write(&held, ""));
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        // No check may fill the trash of the person. It fails while the folder is not there, and with `no-answer` in it, it
        // does not say that it has the file.
        let folder = self.path("trash");
        let trash = Trash::that(move |file| {
            let name = file.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            fs::rename(file, folder.join(name))?;
            if folder.join("no-answer").exists() {
                return Err(io::ErrorKind::Other.into());
            }
            Ok(())
        });
        Outside {
            setup,
            places,
            cargo_home: Some(self.home().join(".cargo")),
            user_behind_sudo: None,
            updater: self.updater.clone(),
            writing: Some(self.writing.clone()),
            disk,
            trash,
        }
    }

    #[cfg(unix)]
    pub(crate) fn write(&self, name: &str, text: &str) -> io::Result<()> {
        write(&self.path(name), text)
    }

    /// Writes a script that can be started, and that stands for a program of the system.
    #[cfg(unix)]
    pub(crate) fn script(&self, name: &str, text: &str) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        self.write(name, &format!("#!/bin/sh\n{text}\n"))?;
        fs::set_permissions(self.path(name), fs::Permissions::from_mode(0o700))
    }

    /// Writes a game that uses a crate called `bevy` in its own folder, so nothing is downloaded.
    pub(crate) fn game(&self, name: &str, main: &str) -> io::Result<PathBuf> {
        let folder = self.games().join(name);
        write(
            &folder.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                 [dependencies]\nbevy = {{ path = \"bevy\" }}\n[workspace]\n"
            ),
        )?;
        write(&folder.join("src/main.rs"), main)?;
        write(
            &folder.join("bevy/Cargo.toml"),
            "[package]\nname = \"bevy\"\nversion = \"0.20.1\"\nedition = \"2024\"\n",
        )?;
        write(&folder.join("bevy/src/lib.rs"), "pub fn run() {}\n")?;
        Ok(folder)
    }

    /// Writes a game that gets Bevy from crates.io. It can be looked at, and not built.
    pub(crate) fn real_game(&self, name: &str, bevy: &str) -> io::Result<PathBuf> {
        let folder = self.games().join(name);
        write(
            &folder.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                 [dependencies]\nbevy = \"{bevy}\"\n"
            ),
        )?;
        write(&folder.join("src/main.rs"), "fn main() {}\n")?;
        Ok(folder)
    }
}

pub(crate) fn write(file: &Path, text: &str) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap_or(file))?;
    fs::write(file, text)
}

/// The time between two questions. In a test each `step` moves the clock of the app by 100 ms, and without
/// this pause the minute that a disk gets for its answer is over before a busy computer asks it.
const PAUSE: Duration = Duration::from_millis(5);

/// Asks `is_there` until it is so, while threads and programs of the computer do their work.
/// `step` lets the app go on, and `limit` is for when something is wrong.
pub(crate) fn wait_until(
    limit: Duration,
    mut step: impl FnMut(),
    mut is_there: impl FnMut() -> bool,
) -> bool {
    let end = std::time::Instant::now() + limit;
    loop {
        step();
        if is_there() {
            return true;
        }
        if std::time::Instant::now() > end {
            return false;
        }
        // NOTE: `TestScheduler` of gpui_scheduler 0.3.0 counts each `VisualTestContext` in a `u16`, so a loop
        // without a pause uses them all up within seconds.
        std::thread::sleep(PAUSE);
    }
}
