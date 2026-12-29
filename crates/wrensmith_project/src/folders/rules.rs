// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use super::{Build, Folders, Surroundings, System};

/// Every variable that a rule below reads.
pub(super) const VARIABLES: [&str; 7] = [
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
    "XDG_STATE_HOME",
];

pub(super) fn find(build: Build, surroundings: &Surroundings) -> Option<Folders> {
    match surroundings.system {
        System::Windows => windows(build, surroundings),
        System::MacOs => macos(build, surroundings),
        System::Linux => linux(build, surroundings),
    }
}

fn windows(build: Build, surroundings: &Surroundings) -> Option<Folders> {
    let name = match build {
        Build::Release => "Wrensmith",
        Build::Development => "Wrensmith Dev",
    };
    let app_data = |variable, folder| {
        surroundings
            .folder(variable)
            .or_else(|| Some(surroundings.home()?.join("AppData").join(folder)))
    };
    let local = app_data("LOCALAPPDATA", "Local")?.join(name);
    Some(Folders {
        build,
        home: surroundings.home().map(Path::to_owned),
        settings: app_data("APPDATA", "Roaming")?.join(name),
        data: local.join("data"),
        cache: local.join("cache"),
        logs: local.join("logs"),
        runtime: None,
        temporary: surroundings.temporary.clone(),
    })
}

fn macos(build: Build, surroundings: &Surroundings) -> Option<Folders> {
    let home = surroundings.home()?;
    let library = home.join("Library");
    let settings = library.join("Application Support").join(build.app_id());
    Some(Folders {
        build,
        home: Some(home.to_owned()),
        data: settings.join("data"),
        settings,
        cache: library.join("Caches").join(build.app_id()),
        logs: library.join("Logs").join(match build {
            Build::Release => "Wrensmith",
            Build::Development => "Wrensmith Dev",
        }),
        runtime: None,
        temporary: surroundings.temporary.clone(),
    })
}

/// Follows <https://specifications.freedesktop.org/basedir/latest/>.
fn linux(build: Build, surroundings: &Surroundings) -> Option<Folders> {
    let name = match build {
        Build::Release => "wrensmith",
        Build::Development => "wrensmith-dev",
    };
    let base = |variable, default| {
        surroundings
            .folder(variable)
            .or_else(|| Some(surroundings.home()?.join(default)))
            .map(|folder| folder.join(name))
    };
    Some(Folders {
        build,
        home: surroundings.home().map(Path::to_owned),
        settings: base("XDG_CONFIG_HOME", ".config")?,
        data: base("XDG_DATA_HOME", ".local/share")?,
        cache: base("XDG_CACHE_HOME", ".cache")?,
        logs: base("XDG_STATE_HOME", ".local/state")?.join("logs"),
        runtime: surroundings.folder("XDG_RUNTIME_DIR"),
        temporary: surroundings.temporary.clone(),
    })
}

impl Surroundings {
    fn home(&self) -> Option<&Path> {
        let home = self.home.as_deref()?;
        is_absolute(self.system, home).then_some(home)
    }

    /// Reads a variable. An empty one or a relative path counts as not set.
    fn folder(&self, variable: &str) -> Option<PathBuf> {
        let folder = PathBuf::from(self.variables.get(variable)?);
        is_absolute(self.system, &folder).then_some(folder)
    }
}

/// Whether a path is absolute by the rules of `system`, which may be another one than ours.
fn is_absolute(system: System, path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    match system {
        System::MacOs | System::Linux => bytes.starts_with(b"/"),
        System::Windows => {
            bytes.starts_with(br"\\")
                || matches!(bytes, [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic())
        }
    }
}
