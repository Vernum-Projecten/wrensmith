// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::ProjectName;

/// Why a project cannot be made in a folder.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PlaceProblem {
    /// The folder is not a full path, so it depends on where the app was started.
    #[error("{} is not a full path", .0.display())]
    NotAbsolute(PathBuf),
    /// Something with the name of the project is there already, and it is not an empty folder.
    #[error("{} is there already", .0.display())]
    Taken(PathBuf),
    /// A file stands where a folder has to be.
    #[error("{} is not a folder", .0.display())]
    NotAFolder(PathBuf),
    /// The system does not let the user write there.
    #[error("nothing can be written in {}", .folder.display())]
    NoRights {
        /// The folder.
        folder: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// The disk has no room left, or the user has used all that they may.
    #[error("the disk of {} is full", .folder.display())]
    DiskFull {
        /// The folder.
        folder: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// The system refused for another reason.
    #[error("{} cannot be used", .folder.display())]
    System {
        /// The folder.
        folder: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
}

impl PlaceProblem {
    /// Sorts what the system answered into what a person can do about it.
    pub(super) fn from_system(folder: &Path, source: io::Error) -> Self {
        let folder = folder.to_owned();
        match source.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                Self::NoRights { folder, source }
            }
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                Self::DiskFull { folder, source }
            }
            io::ErrorKind::NotADirectory => Self::NotAFolder(folder),
            _ => Self::System { folder, source },
        }
    }
}

/// Finds the folder of a new project, and says what is in the way.
///
/// It writes nothing, so a missing right shows only when the project is made.
pub(super) fn check(parent: &Path, name: &ProjectName) -> Result<PathBuf, PlaceProblem> {
    if !parent.is_absolute() {
        return Err(PlaceProblem::NotAbsolute(parent.to_owned()));
    }
    // The folders above may be missing, and are made. A file in their place is in the way.
    for above in parent.ancestors() {
        match above.metadata() {
            Ok(found) if found.is_dir() => break,
            Ok(_) => return Err(PlaceProblem::NotAFolder(above.to_owned())),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                // A link to nothing is there itself.
                if above.symlink_metadata().is_ok() {
                    return Err(PlaceProblem::NotAFolder(above.to_owned()));
                }
            }
            Err(error) => return Err(PlaceProblem::from_system(above, error)),
        }
    }
    let folder = parent.join(name.as_str());
    match folder.symlink_metadata() {
        Ok(found) if found.is_dir() => match is_empty(&folder) {
            Ok(true) => Ok(folder),
            Ok(false) => Err(PlaceProblem::Taken(folder)),
            Err(error) => Err(PlaceProblem::from_system(&folder, error)),
        },
        Ok(_) => Err(PlaceProblem::Taken(folder)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(folder)
        }
        Err(error) => Err(PlaceProblem::from_system(&folder, error)),
    }
}

fn is_empty(folder: &Path) -> io::Result<bool> {
    Ok(fs::read_dir(folder)?.next().transpose()?.is_none())
}
