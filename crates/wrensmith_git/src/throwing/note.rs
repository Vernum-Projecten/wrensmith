// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, TryLockError};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_project::create_private_folder;

use super::LeftState;
use super::aside::{COMING, FILES, IGNORE, PREFIX, ROOM, THROWN};
use crate::names::RepoPath;
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};

/// A file in the data of the app that has the name of one of our folders in a project.
///
/// Without one nobody knows whose folder it is, whatever its name is. The note is locked as long as somebody
/// works with the folder, and the lock goes away with the program that has it, however it ended. A look
/// shares the lock with others.
///
/// The folder can be somewhere else for a while, as in a project that got another name or on a disk that is
/// not there. So a note goes only together with its folder, in the project that it was made for.
#[derive(Debug)]
pub(super) struct Note {
    /// Keeps the lock.
    _file: File,
    is_of_this_project: bool,
    place: PathBuf,
    folder: PathBuf,
}

/// What the note of a folder says. It keeps others from working there until it is dropped.
#[derive(Debug)]
pub(super) struct Look {
    pub(super) state: LeftState,
    _file: Option<File>,
}

impl Note {
    /// Makes a note and then its folder in the project.
    pub(super) fn make(notes: &Path, top: &Path) -> Result<Self, GitError> {
        create_private_folder(notes)?;
        let note = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .tempfile_in(notes)?;
        let (mut file, place) = note.keep().map_err(|error| error.error)?;
        let name = place.file_name().unwrap_or_default();
        let folder = top.join(name);
        let made = file
            .lock()
            .map_err(|_error| Problem::NoLock(notes.to_owned()).into())
            .and_then(|()| {
                file.write_all(top.as_os_str().as_encoded_bytes())?;
                file.sync_all()?;
                Ok(fs::DirBuilder::new().create(&folder)?)
            });
        if let Err(error) = made {
            drop(fs::remove_file(place));
            return Err(error);
        }
        let note = Self {
            _file: file,
            is_of_this_project: true,
            place,
            folder,
        };
        // Git and the checkpoints leave a folder out that ignores all of itself.
        if let Err(error) = fs::write(note.folder.join(IGNORE), "*\n") {
            note.end();
            return Err(error.into());
        }
        Ok(note)
    }

    /// Reads the note of a folder.
    pub(super) fn look(notes: &Path, name: &OsStr) -> Look {
        let Some(file) = open(&notes.join(name)) else {
            return Look {
                state: LeftState::NotKnown,
                _file: None,
            };
        };
        let state = match file.try_lock_shared() {
            Ok(()) => LeftState::CanComeBack,
            Err(TryLockError::WouldBlock) => LeftState::InUse,
            Err(TryLockError::Error(_)) => LeftState::NotKnown,
        };
        Look {
            state,
            _file: Some(file),
        }
    }

    /// Takes the note of a folder to work there, and waits so long for others.
    pub(super) fn take(
        notes: &Path,
        top: &Path,
        name: &OsStr,
        patience: Duration,
    ) -> Result<Self, GitError> {
        let folder = top.join(name);
        let place = notes.join(name);
        // A link would lead to a folder of somebody else.
        let is_there = folder.symlink_metadata().is_ok_and(|file| file.is_dir());
        let file = open(&place).filter(|_| is_there);
        let Some(file) = file else {
            return Err(Problem::NotOurFolder(folder).into());
        };
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if start.elapsed() < patience => thread::sleep(PAUSE),
                Err(TryLockError::WouldBlock) => return Err(Problem::Locked.into()),
                Err(TryLockError::Error(_)) => {
                    return Err(Problem::NoLock(notes.to_owned()).into());
                }
            }
        }
        let mut of = Vec::new();
        // Windows lets only the holder of the lock read, so this reads the open file.
        let is_read = (&file).take(LONGEST).read_to_end(&mut of).is_ok();
        Ok(Self {
            is_of_this_project: is_read && of == top.as_os_str().as_encoded_bytes(),
            _file: file,
            place,
            folder,
        })
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Removes the folder with its note when no file is left in it, and says whether that is so.
    pub(super) fn end(self) -> bool {
        let files = self.folder.join(FILES);
        if !files_in(&self.folder).is_empty() {
            return false;
        }
        remove_empty(&files);
        if files.symlink_metadata().is_ok() {
            return false;
        }
        // The app made these itself, or they were thrown away for good.
        let parts = [COMING, THROWN].map(|part| {
            let part = self.folder.join(part);
            let_everything_go(&part);
            fs::remove_dir_all(part)
        });
        let files = [ROOM].map(|file| fs::remove_file(self.folder.join(file)));
        let is_left = |done: &io::Result<()>| {
            let error = done.as_ref().err();
            error.is_some_and(|error| error.kind() != io::ErrorKind::NotFound)
        };
        if parts.iter().chain(&files).any(is_left) {
            // The next look tries it again.
            // Git still leaves it out then, so nobody commits what is in it.
            tracing::warn!("a folder for thrown away files stays");
            return true;
        }
        drop(fs::remove_file(self.folder.join(IGNORE)));
        // It stays when somebody put another file there. Git shows that one now.
        drop(fs::remove_dir(&self.folder));
        if self.is_of_this_project {
            drop(fs::remove_file(&self.place));
        }
        true
    }
}

/// Lets the files in a folder be removed. The person can have a folder that nobody may write in.
///
/// Windows has no such right for folders.
#[cfg(unix)]
fn let_everything_go(folder: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let Ok(there) = folder.symlink_metadata().map(|folder| folder.permissions()) else {
        return;
    };
    let mode = there.mode() | 0o700;
    if mode != there.mode() {
        // NOTE: our own design; what stays is told, and the next look tries it again.
        drop(fs::set_permissions(
            folder,
            fs::Permissions::from_mode(mode),
        ));
    }
    for entry in folder.read_dir().into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let_everything_go(&entry.path());
        }
    }
}

#[cfg(windows)]
const fn let_everything_go(_folder: &Path) {}

/// No path is longer.
const LONGEST: u64 = 128 * 1024;

/// How long to wait before the next try to get the lock.
const PAUSE: Duration = Duration::from_millis(5);

/// Opens a note. A folder or a pipe with its name is none.
fn open(place: &Path) -> Option<File> {
    let is_file = place.symlink_metadata().is_ok_and(|note| note.is_file());
    is_file.then(|| File::open(place).ok()).flatten()
}

/// Returns the names of the folders in a project that look like ours. A link is none.
pub(super) fn folders_in(top: &Path) -> Vec<OsString> {
    let entries = top.read_dir().into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let names = folders.map(|folder| folder.file_name());
    let mut names: Vec<_> = names
        .filter(|name| name.to_string_lossy().starts_with(PREFIX))
        .collect();
    names.sort();
    names
}

/// Returns the files that were thrown away into this folder, by the names that they had.
///
/// The second file that macOS makes on a disk without attributes is left out. It moves and goes with the
/// first one.
pub(super) fn files_in(folder: &Path) -> Vec<RepoPath> {
    let files = OnDisk::at(&RepoPath::from_git(FILES.as_bytes()), folder, usize::MAX).files();
    let names = files
        .iter()
        .filter(|file| !is_second_file(&folder.join(file.foreign().raw())))
        .filter_map(|file| file.foreign().raw().strip_prefix(FILES).ok());
    let mut names: Vec<RepoPath> = names
        .map(|name| RepoPath::from_git(name.as_os_str().as_encoded_bytes()))
        .collect();
    names.sort();
    names
}

/// Says whether macOS made this file for the attributes of the one beside it.
///
/// NOTE: RFC 1740, appendix B; an `AppleDouble` file begins with this number.
fn is_second_file(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().as_encoded_bytes();
    let Some(first) = name.strip_prefix(b"._") else {
        return false;
    };
    let first = String::from_utf8_lossy(first);
    let has_first = file.with_file_name(&*first).symlink_metadata().is_ok();
    let mut number = [0; 4];
    let is_read =
        has_first && File::open(file).is_ok_and(|mut file| file.read_exact(&mut number).is_ok());
    is_read && number == [0, 5, 0x16, 7]
}

/// Removes a folder with all empty ones in it. A file in it keeps it.
pub(super) fn remove_empty(folder: &Path) {
    if let Ok(entries) = folder.read_dir() {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                remove_empty(&entry.path());
            }
        }
    }
    drop(fs::remove_dir(folder));
}
