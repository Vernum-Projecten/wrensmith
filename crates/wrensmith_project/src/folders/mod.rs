// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Wrensmith keeps its files on each system.

mod rules;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The system whose rules for folders apply.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum System {
    /// Windows.
    Windows,
    /// macOS.
    MacOs,
    /// Linux.
    Linux,
}

impl System {
    /// Returns the system that this program was built for.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// Whether this is the app that people install, or one that a developer built.
///
/// The two have their own folders and app id, so they can run beside each other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Build {
    /// The app that people install.
    Release,
    /// A build for working on Wrensmith itself.
    Development,
}

impl Build {
    /// Returns the build that this program is, from how it was compiled.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(debug_assertions) {
            Self::Development
        } else {
            Self::Release
        }
    }

    /// Returns the permanent id of the app on every system.
    #[must_use]
    pub const fn app_id(self) -> &'static str {
        match self {
            Self::Release => "eu.wrensmith.Wrensmith",
            Self::Development => "eu.wrensmith.Wrensmith.Dev",
        }
    }
}

/// What decides where the folders are: the system, the home folder and some variables.
#[derive(Clone, Debug)]
pub struct Surroundings {
    /// The system whose rules apply.
    pub system: System,
    /// The home folder of the user, when it is known.
    pub home: Option<PathBuf>,
    /// The folder of the system for temporary files.
    pub temporary: PathBuf,
    /// The environment variables that name folders.
    pub variables: BTreeMap<String, OsString>,
}

impl Surroundings {
    /// Reads the surroundings of this process.
    #[must_use]
    pub fn current() -> Self {
        let (home, temporary) = (env::home_dir(), env::temp_dir());
        Self::gather(System::current(), home, temporary, |name| env::var_os(name))
    }

    /// Keeps the variables that the rules need, and asks for no other.
    fn gather(
        system: System,
        home: Option<PathBuf>,
        temporary: PathBuf,
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Self {
        Self {
            system,
            home,
            temporary,
            variables: rules::VARIABLES
                .iter()
                .filter_map(|name| Some(((*name).to_owned(), variable(name)?)))
                .collect(),
        }
    }
}

/// The system did not say where the folders of the user are.
#[derive(Debug, thiserror::Error)]
#[error("the home folder of the user is not known")]
pub struct FolderError;

/// The folders of Wrensmith. Finding them does not make them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Folders {
    build: Build,
    home: Option<PathBuf>,
    settings: PathBuf,
    data: PathBuf,
    cache: PathBuf,
    logs: PathBuf,
    runtime: Option<PathBuf>,
    temporary: PathBuf,
}

impl Folders {
    /// Finds the folders by the rules of the system.
    ///
    /// # Errors
    ///
    /// Returns an error when no home folder is known and no variable names the folder.
    pub fn find(build: Build, surroundings: &Surroundings) -> Result<Self, FolderError> {
        rules::find(build, surroundings).ok_or(FolderError)
    }

    /// Puts all folders inside one other folder, for tests and for a portable copy.
    #[must_use]
    pub fn inside(folder: &Path, build: Build) -> Self {
        Self {
            build,
            home: None,
            settings: folder.join("settings"),
            data: folder.join("data"),
            cache: folder.join("cache"),
            logs: folder.join("logs"),
            runtime: None,
            temporary: folder.to_owned(),
        }
    }

    /// Returns the build that these folders belong to.
    #[must_use]
    pub const fn build(&self) -> Build {
        self.build
    }

    /// Returns the home folder of the user, to leave it out of logs and reports.
    #[must_use]
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    /// Returns the folder of the user's own settings.
    #[must_use]
    pub fn settings(&self) -> &Path {
        &self.settings
    }

    /// Returns the folder of what the app remembers, such as window places.
    #[must_use]
    pub fn data(&self) -> &Path {
        &self.data
    }

    /// Returns the folder of files that may be deleted at any time.
    #[must_use]
    pub fn cache(&self) -> &Path {
        &self.cache
    }

    /// Returns the folder of logs and crash reports.
    #[must_use]
    pub fn logs(&self) -> &Path {
        &self.logs
    }

    /// Returns the folder that Linux has for sockets while someone is logged in.
    #[must_use]
    pub fn runtime(&self) -> Option<&Path> {
        self.runtime.as_deref()
    }

    /// Returns the folder of the system for temporary files, which others may use too.
    #[must_use]
    pub fn temporary(&self) -> &Path {
        &self.temporary
    }
}
