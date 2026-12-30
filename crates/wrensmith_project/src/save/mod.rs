// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writing a file so that a crash leaves the old one or the new one, never half of one.

mod aside;
mod flush;
mod free;
mod lock;
#[cfg(target_os = "macos")]
mod promise;
mod real;
mod swap;
mod target;
#[cfg(test)]
mod tests;
mod within;

use std::fs::{self, File, Permissions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tempfile::{Builder, NamedTempFile};

pub(crate) use aside::{Copied, copy_aside};
pub use free::move_to_free_place;
pub(crate) use lock::{ChangeLock, Held, StillHeld};
pub use real::{Links, copy_to_new_file, open_real_file};
pub use swap::swap;
pub use within::save_in_project;

/// The end of the names of our temporary files.
const TEMPORARY: &str = ".wrensmith-tmp";

/// How much older a temporary file is when it can only come from a crash.
const LEFT_BEHIND: Duration = Duration::from_hours(1);

/// How long to wait before each new try when another program holds a file on Windows.
const PAUSES: [u64; 8] = [10, 20, 40, 80, 160, 320, 640, 640];

/// Who may read a file that does not exist yet. An existing file keeps its permissions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    /// Only the user. On Windows the folder decides, and those of the app are the user's.
    OnlyUser,
    /// Whoever may read other new files of the user, for a file that belongs to a project.
    LikeOtherFiles,
}

/// A reason why a file was not saved. The old file is still whole.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SaveError {
    /// The folder for the file could not be made.
    #[error("the folder {} cannot be made", .folder.display())]
    Folder {
        /// The folder that is missing.
        folder: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// The path is not a place for a file, or cannot be looked up.
    #[error("{} cannot be looked up", .path.display())]
    Lookup {
        /// The path that was asked for.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// Someone marked the file as read-only.
    #[error("{} is read-only", .0.display())]
    ReadOnly(PathBuf),
    /// The new contents could not be written, for example because the disk is full.
    #[error("{} cannot be written", .path.display())]
    Write {
        /// The file that was to be saved.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// The new file could not take the place of the old one.
    #[error("{} cannot be replaced", .path.display())]
    Replace {
        /// The file that was to be saved.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
}

/// What [`save_if`] did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Saving {
    /// The new file is there.
    Saved,
    /// The check just before the replacement said no, and the old file stayed.
    Stopped,
}

/// Saves a file whole, or leaves the old one as it is.
///
/// Makes the folder when it is missing. A symbolic link stays a link, and the file that it
/// leads to is replaced. Waits up to two seconds for a file that another program holds on
/// Windows, so never call this on the interface thread.
///
/// # Errors
///
/// Returns an error when the file is read-only or the system refuses a step. The old file is
/// then unchanged.
pub fn save(path: &Path, contents: &[u8], access: Access) -> Result<(), SaveError> {
    save_if(path, contents, access, || Ok::<_, SaveError>(true)).map(|_| ())
}

/// Makes a folder that only the user can open, with the folders above it.
///
/// A folder that exists keeps its permissions.
///
/// # Errors
///
/// Returns what the system answered.
pub fn create_private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Like [`save`], and asks `last_look` just before the old file goes.
///
/// So a caller can notice that another program changed the file in the meantime. While a program
/// holds the file on Windows, it asks again before each new try.
///
/// # Errors
///
/// Returns an error like [`save`], or the one of `last_look`. An error or `false` leaves the old
/// file.
pub fn save_if<E: From<SaveError>>(
    path: &Path,
    contents: &[u8],
    access: Access,
    mut last_look: impl FnMut() -> Result<bool, E>,
) -> Result<Saving, E> {
    let target = target::follow(path).map_err(|source| SaveError::Lookup {
        path: path.to_owned(),
        source,
    })?;
    let folder = target::folder(&target).ok_or_else(|| SaveError::Lookup {
        path: path.to_owned(),
        source: io::ErrorKind::InvalidFilename.into(),
    })?;
    create_folder(folder, access).map_err(|source| SaveError::Folder {
        folder: folder.to_owned(),
        source,
    })?;
    let existing = existing_permissions(&target)?;
    let write_error = |source| SaveError::Write {
        path: target.clone(),
        source,
    };
    let temporary = temporary_file(&target, folder, access).map_err(write_error)?;
    fill(&temporary, contents, existing).map_err(write_error)?;
    let saving = replace(temporary, &target, &mut last_look)?.map_err(|source| {
        let path = target.clone();
        SaveError::Replace { path, source }
    })?;
    if saving == Saving::Saved {
        flush_folder(folder);
    }
    Ok(saving)
}

fn create_folder(folder: &Path, access: Access) -> io::Result<()> {
    match access {
        Access::OnlyUser => create_private_folder(folder),
        Access::LikeOtherFiles => fs::create_dir_all(folder),
    }
}

/// Returns the permissions to keep, or nothing for a new file.
fn existing_permissions(target: &Path) -> Result<Option<Permissions>, SaveError> {
    match fs::metadata(target) {
        Ok(metadata) if metadata.is_dir() => Err(SaveError::Lookup {
            path: target.to_owned(),
            source: io::ErrorKind::IsADirectory.into(),
        }),
        Ok(metadata) if metadata.permissions().readonly() => {
            Err(SaveError::ReadOnly(target.to_owned()))
        }
        Ok(metadata) => Ok(Some(metadata.permissions())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(SaveError::Lookup {
            path: target.to_owned(),
            source,
        }),
    }
}

/// Makes the file beside the target, because a file can only be renamed on one disk.
fn temporary_file(target: &Path, folder: &Path, access: Access) -> io::Result<NamedTempFile> {
    let mut prefix = std::ffi::OsString::from(".");
    prefix.push(target.file_name().unwrap_or_default());
    prefix.push(".");
    let mut builder = Builder::new();
    builder.prefix(&prefix).suffix(TEMPORARY);
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(match access {
        Access::OnlyUser => 0o600,
        Access::LikeOtherFiles => 0o666,
    }));
    #[cfg(not(unix))]
    let _: Access = access;
    let temporary = builder.tempfile_in(folder)?;
    remove_left_behind(folder, prefix.as_encoded_bytes(), &temporary);
    Ok(temporary)
}

/// Removes what a crash during an earlier save of the same file left.
fn remove_left_behind(folder: &Path, prefix: &[u8], fresh: &NamedTempFile) {
    let modified = |metadata: io::Result<fs::Metadata>| metadata.and_then(|found| found.modified());
    // NOTE: our own design; a file that stays behind takes some space and does no harm, so
    // a failure to look or to remove is no reason to stop the save.
    let (Ok(now), Ok(entries)) = (modified(fresh.as_file().metadata()), folder.read_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        let ours = name.starts_with(prefix) && name.ends_with(TEMPORARY.as_bytes());
        let old = modified(entry.metadata())
            .is_ok_and(|then| now.duration_since(then).is_ok_and(|age| age > LEFT_BEHIND));
        if ours && old {
            drop(fs::remove_file(entry.path()));
        }
    }
}

fn fill(
    temporary: &NamedTempFile,
    contents: &[u8],
    permissions: Option<Permissions>,
) -> io::Result<()> {
    let mut file = temporary.as_file();
    file.write_all(contents)?;
    // On Windows only the read-only mark could be copied, and such a file was refused.
    if cfg!(unix)
        && let Some(permissions) = permissions
    {
        file.set_permissions(permissions)?;
    }
    flush::flush(file)
}

/// Puts the finished file in the place of the old one, when the caller still wants it.
fn replace<E>(
    temporary: NamedTempFile,
    target: &Path,
    last_look: &mut impl FnMut() -> Result<bool, E>,
) -> Result<io::Result<Saving>, E> {
    // `keep` also clears the mark for temporary files on Windows. The file is closed first,
    // because Windows may refuse to rename an open one.
    let (file, path) = match temporary.keep() {
        Ok(kept) => kept,
        Err(error) => return Ok(Err(error.error)),
    };
    drop(file);
    let rename = || fs::rename(&path, target);
    let saving = look_and_try(is_held, thread::sleep, last_look, rename);
    if !matches!(saving, Ok(Ok(Saving::Saved))) {
        drop(fs::remove_file(&path));
    }
    saving
}

/// Looks before every try, because a file that is held can also change while we wait.
///
/// The program that holds the file can keep us from looking at it too. So after a try that was
/// refused, a look that fails waits as well.
fn look_and_try<E>(
    is_temporary: impl Fn(&io::Error) -> bool,
    mut pause: impl FnMut(Duration),
    last_look: &mut impl FnMut() -> Result<bool, E>,
    mut attempt: impl FnMut() -> io::Result<()>,
) -> Result<io::Result<Saving>, E> {
    let mut pauses = PAUSES.into_iter();
    let mut was_held = false;
    loop {
        let refused = match last_look() {
            Ok(false) => return Ok(Ok(Saving::Stopped)),
            Ok(true) => match attempt() {
                Ok(()) => return Ok(Ok(Saving::Saved)),
                Err(error) => {
                    was_held = is_temporary(&error);
                    Ok(Err(error))
                }
            },
            Err(error) => Err(error),
        };
        match pauses.next() {
            Some(milliseconds) if was_held => pause(Duration::from_millis(milliseconds)),
            _ => return refused,
        }
    }
}

/// Gives a finished folder its name. An empty folder of that name makes room for it.
///
/// A folder with something in it stays, also when it got that in the last moment. Both have to lie on the
/// same disk.
///
/// # Errors
///
/// Returns what the system answered. The finished folder is still where it was.
pub fn move_folder(folder: &Path, target: &Path) -> io::Result<()> {
    with_patience(is_held, thread::sleep, || {
        if cfg!(windows) && target.is_dir() {
            // Windows moves no folder to a name that is taken. This fails when it is not empty.
            fs::remove_dir(target)?;
        }
        // NOTE: rename(2) replaces an empty folder and refuses one that is not empty.
        fs::rename(folder, target)
    })?;
    if let Some(parent) = target::folder(target) {
        flush_folder(parent);
    }
    Ok(())
}

/// Gives a finished file its name, in the place of a file that has it.
///
/// Waits up to two seconds for a file that another program holds on Windows. Both have to stand on
/// one disk. Flush the file before, and the folder afterwards.
///
/// # Errors
///
/// Returns what the system answered. The old file is then unchanged.
pub fn move_into_place(file: &Path, target: &Path) -> io::Result<()> {
    with_patience(is_held, thread::sleep, || fs::rename(file, target))
}

/// Brings a file to the disk, for work that writes many.
///
/// On macOS the disk itself can still hold it in its memory. A [`save`] after it empties that, so end
/// with one.
///
/// # Errors
///
/// Returns what the system answered.
pub fn flush_file(file: &File) -> io::Result<()> {
    flush::plain(file)
}

/// Tries again with growing pauses while `is_temporary` says that waiting may help.
fn with_patience(
    is_temporary: impl Fn(&io::Error) -> bool,
    mut pause: impl FnMut(Duration),
    mut attempt: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    for milliseconds in PAUSES {
        match attempt() {
            Err(error) if is_temporary(&error) => pause(Duration::from_millis(milliseconds)),
            finished => return finished,
        }
    }
    attempt()
}

/// Whether another program, such as a virus scanner, holds the file on Windows.
fn is_held(error: &io::Error) -> bool {
    // NOTE: Microsoft, System Error Codes; 5 is access denied, 32 a sharing violation and 33
    // a lock violation.
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Makes new names in a folder survive a power cut, where the system can flush a folder.
pub fn flush_folder(folder: &Path) {
    if cfg!(unix) {
        // NOTE: Linux, fsync(2); the file is saved already and some file systems refuse this.
        drop(File::open(folder).and_then(|folder| folder.sync_all()));
    }
}
