// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lays a new version beside the app, and puts it in its place.
//!
//! - `beside`: macOS and Linux. A whole copy waits beside the app, and both change places in one step
//! - `bundle`: unpacks the app of macOS, and checks its seal
//! - `installer`: Windows, where the installer owns the files

#[cfg(unix)]
mod beside;
#[cfg(target_os = "macos")]
mod bundle;
#[cfg(windows)]
mod installer;

use std::path::{Path, PathBuf};
use std::{env, fs, io};

#[cfg(unix)]
pub(crate) use beside::{Prepared, check, clean};
#[cfg(windows)]
pub(crate) use installer::{Prepared, check, clean};

use wrensmith_project::Folders;

/// The kind of package that updates the app here.
pub(crate) const PACKAGE: &str = if cfg!(target_os = "macos") {
    "tar.gz"
} else if cfg!(windows) {
    "msi"
} else {
    "appimage"
};

/// Finds the app that runs, when it came from one of our packages.
pub(crate) fn installed() -> io::Result<Option<PathBuf>> {
    let program = env::current_exe()?;
    let root = gpui_updater_core::current_install_root().map_err(io::Error::other)?;
    let is_ours = if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
            .is_some_and(|data| program.starts_with(Path::new(&data).join("Programs")))
    } else {
        // Without a bundle or an AppImage around it, the library gives the program itself.
        root != program
    };
    Ok(is_ours.then_some(root))
}

/// Follows links to the app itself. Tools of Windows do not know the long form of a path.
pub(crate) fn real(app: PathBuf) -> PathBuf {
    if cfg!(windows) {
        return app;
    }
    fs::canonicalize(&app).unwrap_or(app)
}

/// The folder in the cache that only holds packages.
pub(crate) fn downloads(folders: &Folders) -> PathBuf {
    folders.cache().join("update")
}
