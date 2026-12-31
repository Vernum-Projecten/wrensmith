// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::{Foreign, SaveError};

use crate::CheckpointId;

/// Why something with checkpoints did not work. The project is as it was.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// Somebody stopped it.
    #[error("it was stopped")]
    Stopped,
    /// The disk with the checkpoints is full. An unfinished checkpoint is gone again.
    #[error("the disk with the checkpoints is full")]
    DiskFull,
    /// The folder of the project cannot be read, so there is nothing to record.
    #[error("the folder of the project cannot be read")]
    Project(#[source] io::Error),
    /// The folder of the project went away while it was read, or another one took its place.
    #[error("the folder of the project is gone, or another folder has its place")]
    ProjectMoved,
    /// Somebody else uses these checkpoints by now. Look for them again.
    #[error("the checkpoints belong to another project now")]
    Taken,
    /// The system refused something in the folder with the checkpoints.
    #[error("{} cannot be used", .path.display())]
    Store {
        /// The file or folder.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// There is no such checkpoint. It can have been cleaned up.
    #[error("there is no checkpoint {0}")]
    NoCheckpoint(CheckpointId),
    /// A file with the checkpoints is broken or gone. Other checkpoints can still be whole.
    #[error("{} is damaged", .0.display())]
    Damaged(PathBuf),
    /// The note about a restore that stopped, or that waits for a folder, is damaged. Nobody can finish that
    /// one any more. `Checkpoints::recover` puts the note aside and gives back what the restore left.
    #[error("the note {} about a restore is damaged", .0.display())]
    DamagedNote(PathBuf),
    /// The list of the first folder of this checkpoint is damaged. The store can have every content of it,
    /// and nobody knows which file each one was. Other checkpoints can still be whole.
    #[error("the list of checkpoint {0} is damaged, so nobody knows which files it had")]
    NoList(CheckpointId),
    /// A newer version of the app wrote it.
    #[error("{} comes from a newer version of the app", .0.display())]
    TooNew(PathBuf),
    /// Somebody still needs this checkpoint, or an unfinished restore does.
    #[error("the checkpoint {0} is still needed")]
    StillNeeded(CheckpointId),
}

impl StoreError {
    pub(crate) fn at(path: &Path, source: io::Error) -> Self {
        if source.kind() == io::ErrorKind::StorageFull {
            Self::DiskFull
        } else {
            Self::Store {
                path: path.to_owned(),
                source,
            }
        }
    }

    pub(crate) fn saving(path: &Path, error: SaveError) -> Self {
        let source = match error {
            SaveError::Folder { source, .. }
            | SaveError::Lookup { source, .. }
            | SaveError::Write { source, .. }
            | SaveError::Replace { source, .. } => source,
            _ => io::ErrorKind::ReadOnlyFilesystem.into(),
        };
        Self::at(path, source)
    }
}

/// Why a restore did not bring the project back.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RestoreError {
    /// It ended before it changed anything.
    #[error(transparent)]
    Before(#[from] StoreError),
    /// Other programs hold these files open, on Windows. Nothing changed. Close them and try again.
    #[error("other programs hold files of the project open")]
    InUse(Vec<Foreign<PathBuf>>),
    /// The system does not let us change these folders. Nothing changed.
    #[error("some folders of the project may not be changed")]
    NoRights(Vec<Foreign<PathBuf>>),
    /// The store no longer has the earlier contents of these files, or the list of these folders. Nothing
    /// changed. An empty path stands for the list of what was left out: nobody knows then whether a file
    /// is new, so none goes. `Checkpoints::restore_without_damaged` brings back everything else.
    #[error("the checkpoint has lost some files")]
    Damaged(Vec<Foreign<PathBuf>>),
    /// The disk of the project has no room for the earlier files. Nothing changed.
    #[error("the disk of the project is full")]
    ProjectDiskFull,
    /// The earlier files could not be put ready in the folder of the project. Nothing changed.
    #[error("the folder of the project takes no new files")]
    Prepare(#[source] io::Error),
    /// An earlier restore stopped in the middle. Go on with it or go back first.
    #[error("an earlier restore is not finished")]
    Unfinished,
    /// It stopped while it changed the project, so a part is from now and a part from then.
    ///
    /// Nothing is lost. `Checkpoints::unfinished` says how to go on or back.
    #[error("the restore stopped at {path}")]
    Halted {
        /// The checkpoint with the project as it was before the restore.
        before: CheckpointId,
        /// The file or folder where it stopped.
        path: Foreign<PathBuf>,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
}
