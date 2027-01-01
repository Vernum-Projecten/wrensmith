// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lays a new version beside the app, and puts it in its place.
//!
//! - `beside`: macOS and Linux. A whole copy waits beside the app, and both change places in one step
//! - `bundle`: unpacks the app of macOS, and checks its seal
//! - `installer`: Windows, where the installer owns the files
//! - `linux`, `macos` and `windows`: each finds out whether the program that runs came in a form of ours

#[cfg(unix)]
mod beside;
#[cfg(target_os = "macos")]
mod bundle;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod find;
#[cfg(windows)]
mod installer;

use std::fs;
use std::path::{Path, PathBuf};

use wrensmith_project::Stamp;

#[cfg(unix)]
pub(crate) use beside::{Prepared, check, clean, may_begin};
#[cfg(windows)]
pub(crate) use installer::{Prepared, check, clean, may_begin};

use crate::keeper::Keeper;
use crate::{Problem, Setup};

/// The kind of package that updates the app here.
pub(crate) const PACKAGE: &str = if cfg!(target_os = "macos") {
    "tar.gz"
} else if cfg!(windows) {
    "msi"
} else {
    "appimage"
};

/// Finds out who looks after this copy, and where the app stands that an update replaces.
pub(crate) fn installation(setup: &Setup) -> (Keeper, Option<PathBuf>) {
    let found = match &setup.installed {
        Some(app) => Ok(Found::Ours(app.clone())),
        None => find::find(setup),
    };
    let app = match found {
        Ok(Found::Ours(app)) => real(app),
        #[cfg(target_os = "linux")]
        Ok(Found::Deb) => return (Keeper::DebPackage, None),
        Ok(Found::Other) => return (Keeper::Elsewhere, None),
        Err(problem) => {
            tracing::warn!(
                problem = problem.whole(),
                "nobody knows how the app came here"
            );
            return (Keeper::Elsewhere, None);
        }
    };
    match check(&app) {
        // On macOS that is its disk image, and a person only has to move the app.
        Err(Problem::WrongPlace(_)) if cfg!(target_os = "macos") => (Keeper::Unmoved, None),
        // Who put it there has to update it.
        Err(Problem::NotAllowed(_) | Problem::WrongPlace(_)) => (Keeper::Elsewhere, None),
        _ => (Keeper::App, Some(app)),
    }
}

/// What the program that runs belongs to.
enum Found {
    /// A form of ours that replaces itself.
    Ours(PathBuf),
    /// Our `.deb`.
    #[cfg(target_os = "linux")]
    Deb,
    /// Anything else.
    Other,
}

/// Knows the program of the app again on the disk. It is nothing when there is none.
pub(crate) fn stamp(app: &Path) -> Option<Stamp> {
    let program = if cfg!(target_os = "macos") {
        app.join("Contents/MacOS/wrensmith")
    } else {
        app.to_owned()
    };
    let found = program.metadata().ok()?;
    Some(Stamp::at(&program, &found))
}

/// Follows links to the app itself. Tools of Windows do not know the long form of a path.
pub(crate) fn real(app: PathBuf) -> PathBuf {
    if cfg!(windows) {
        return app;
    }
    fs::canonicalize(&app).unwrap_or(app)
}
