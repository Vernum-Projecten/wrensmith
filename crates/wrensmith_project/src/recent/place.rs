// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Component, Path, PathBuf};

/// Whether the folder of a project is there now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectPlace {
    /// It is there and holds a `Cargo.toml`.
    Present,
    /// The folder is there, and it is no Cargo project any more.
    NoProject,
    /// The folder is gone, and the disk is there. It was moved, renamed or deleted.
    Gone,
    /// The disk is not connected, so the project can come back.
    DiskMissing,
    /// The system did not say.
    Unknown,
}

pub(super) fn look(folder: &Path) -> ProjectPlace {
    match folder.metadata() {
        Ok(found) if !found.is_dir() => ProjectPlace::Gone,
        Ok(_) => match folder.join("Cargo.toml").metadata() {
            Ok(found) if found.is_file() => ProjectPlace::Present,
            Ok(_) => ProjectPlace::NoProject,
            Err(error) if is_missing(&error) => ProjectPlace::NoProject,
            Err(_) => ProjectPlace::Unknown,
        },
        Err(error) if is_missing(&error) => {
            let disk = disk(folder);
            if disk.is_some_and(|disk| disk.metadata().is_err()) {
                ProjectPlace::DiskMissing
            } else {
                ProjectPlace::Gone
            }
        }
        // Windows has errors of its own for a drive that is empty and a server that is away.
        Err(error) if cfg!(windows) && is_away(&error) => ProjectPlace::DiskMissing,
        Err(_) => ProjectPlace::Unknown,
    }
}

fn is_missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn is_away(error: &io::Error) -> bool {
    // NOTE: Microsoft, System Error Codes; 21 not ready, 53 and 67 no network path or name, and
    // 1167 a device that is not connected.
    matches!(error.raw_os_error(), Some(21 | 53 | 67 | 1167))
}

/// Returns the folder where the disk of a path appears, when it is not the disk of the system.
fn disk(path: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        // The drive or the share, and the sign for its root.
        let is_full = matches!(path.components().next(), Some(Component::Prefix(_)));
        return is_full.then(|| path.components().take(2).collect());
    }
    let (places, deep): (&[&str], usize) = if cfg!(target_os = "macos") {
        (&["/Volumes"], 1)
    } else {
        // `/run/media/ann/stick` and `/media/ann/stick` come from the desktop, and a person makes
        // the folders in `/mnt`.
        (&["/run/media", "/media"], 2)
    };
    let inside = |place: &str, deep: usize| {
        let rest = path.strip_prefix(place).ok()?;
        let names: PathBuf = rest.components().take(deep).collect();
        (names.components().count() == deep).then(|| Path::new(place).join(names))
    };
    places
        .iter()
        .find_map(|place| inside(place, deep))
        .or_else(|| {
            cfg!(target_os = "linux")
                .then(|| inside("/mnt", 1))
                .flatten()
        })
}
