// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};
use std::thread;

use super::{is_held, with_patience};

/// Puts a file or link in the place of another one, and loses neither. It returns where the old one is.
///
/// macOS and Linux exchange both in one step. Where a disk cannot do that, the old one gets the name
/// `aside` first, so for a moment nothing stands at `target`. All three have to be on one disk. On
/// Windows the new file takes over the rights and the other streams of the old one.
///
/// Compare the old one afterwards. A program can have written to it until the last moment.
///
/// # Errors
///
/// Returns what the system answered. The old one stands at `target` then, or at `aside` when
/// somebody made something at `target` in the same moment.
pub fn swap(new: &Path, target: &Path, aside: &Path) -> io::Result<PathBuf> {
    match at_once(new, target, aside)? {
        Some(old) => Ok(old),
        None => set_aside(new, target, aside),
    }
}

/// Gives a file, link or folder another name on the same disk, and never replaces anything.
///
/// # Errors
///
/// Returns [`io::ErrorKind::AlreadyExists`] when something has the name, or what the system answered.
pub fn move_to_free_name(from: &Path, to: &Path) -> io::Result<()> {
    with_patience(is_held, thread::sleep, || rename_to_free(from, to))
}

pub(super) fn set_aside(new: &Path, target: &Path, aside: &Path) -> io::Result<PathBuf> {
    move_to_free_name(target, aside)?;
    match move_to_free_name(new, target) {
        Ok(()) => Ok(aside.to_owned()),
        Err(error) => {
            // The caller finds it at `aside` when even this does not work.
            drop(move_to_free_name(aside, target));
            Err(error)
        }
    }
}

/// Returns nothing when the disk cannot do it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn at_once(new: &Path, target: &Path, _aside: &Path) -> io::Result<Option<PathBuf>> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    match renameat_with(CWD, new, CWD, target, RenameFlags::EXCHANGE) {
        Ok(()) => Ok(Some(new.to_owned())),
        Err(error) if is_unknown_here(error) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

#[cfg(windows)]
fn at_once(new: &Path, target: &Path, aside: &Path) -> io::Result<Option<PathBuf>> {
    // Its own name for a file that is no text goes the longer way.
    let (Some(new), Some(target_name), Some(aside_name)) =
        (new.to_str(), target.to_str(), aside.to_str())
    else {
        return Ok(None);
    };
    let is_there = |path: &Path| path.symlink_metadata().is_ok();
    let found = target.symlink_metadata()?;
    // NOTE: our own design; a read-only file is refused with the same error as one that a program holds,
    // and only for the second it helps to wait.
    if !found.is_file() || found.permissions().readonly() || is_there(aside) {
        return Ok(None);
    }
    let flags = winsafe::co::REPLACEFILE::default();
    let replaced = with_patience(is_held, thread::sleep, || {
        winsafe::ReplaceFile(target_name, new, Some(aside_name), flags).map_err(from_windows)
    });
    if replaced.is_ok() {
        return Ok(Some(aside.to_owned()));
    }
    // NOTE: Microsoft, ReplaceFileW; after error 1177 the old file has the name `aside` already.
    if is_there(aside) && !is_there(target) {
        drop(move_to_free_name(aside, target));
    }
    Ok(None)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(error) if is_unknown_here(error) => rename_after_a_look(from, to),
        Err(error) => Err(error.into()),
    }
}

#[cfg(windows)]
fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    let (Some(from_name), Some(to_name)) = (from.to_str(), to.to_str()) else {
        return rename_after_a_look(from, to);
    };
    // Without a flag, Windows refuses a name that is taken.
    winsafe::MoveFileEx(from_name, Some(to_name), winsafe::co::MOVEFILE::default())
        .map_err(from_windows)
}

/// For a disk that knows no better. Between the look and the rename somebody can take the name.
fn rename_after_a_look(from: &Path, to: &Path) -> io::Result<()> {
    match to.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => std::fs::rename(from, to),
        Err(error) => Err(error),
    }
}

/// Whether the system or the disk does not know the request.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn is_unknown_here(error: rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    // NOTE: rename(2) of Linux and of Apple; EINVAL also stands for a folder that would lie in itself,
    // and the longer way refuses that too.
    [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::INVAL, Errno::NOSYS].contains(&error)
}

#[cfg(windows)]
fn from_windows(error: winsafe::co::ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.raw().cast_signed())
}
