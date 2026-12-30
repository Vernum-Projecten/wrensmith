// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;
use std::{fs, io, thread};

#[cfg(unix)]
use super::TEMPORARY;
use super::{is_held, with_patience};

/// Moves a file, link or folder in one step to a place where nothing is.
///
/// The folder of the new place has to exist, on the same disk. [`std::fs::rename`] would write over a
/// file. Some disks know no such move. There the old name can stay beside the new one, when the system
/// does not let it go.
///
/// # Errors
///
/// Returns [`io::ErrorKind::AlreadyExists`] when something is there, or what the system answered. What
/// had to move is still where it was.
pub fn move_to_free_place(from: &Path, to: &Path) -> io::Result<()> {
    let moved = with_patience(is_held, thread::sleep, || rename(from, to));
    moved.map_err(|error| {
        // The systems have several errors for a place that is taken.
        if from.symlink_metadata().is_ok() && to.symlink_metadata().is_ok() {
            io::ErrorKind::AlreadyExists.into()
        } else {
            error
        }
    })
}

/// NOTE: `renameat2(2)` with `RENAME_NOREPLACE` on Linux, `renamex_np(2)` with `RENAME_EXCL` on macOS.
#[cfg(unix)]
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(error) if is_unknown_here(error) => without_the_flag(from, to),
        done => Ok(done?),
    }
}

/// Whether the system or the disk does not know the request.
#[cfg(unix)]
pub(super) fn is_unknown_here(error: rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    // NOTE: rename(2) of Linux and of Apple; EINVAL also stands for a folder that would lie in itself,
    // and the longer way refuses that too.
    [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::INVAL, Errno::NOSYS].contains(&error)
}

/// Some disks do not know the flag. A second name for the file fails too when the place is taken.
#[cfg(unix)]
pub(super) fn without_the_flag(from: &Path, to: &Path) -> io::Result<()> {
    if from.symlink_metadata()?.is_file() && fs::hard_link(from, to).is_ok() {
        // The file is in its place now. An old name that stays does no harm, and taking the new one away
        // could hit what another program put there meanwhile.
        remove_old_name(from, to);
        return Ok(());
    }
    after_a_look(from, to)
}

/// Removes a name of a file that has a second one now, and never another file.
///
/// An editor can save under the old name in the same moment, with a new file in its place. So whatever
/// has the name goes aside in one step, and only then we look what it is.
#[cfg(unix)]
pub(super) fn remove_old_name(from: &Path, second: &Path) {
    use std::os::unix::fs::MetadataExt as _;

    let Some(folder) = from.parent() else { return };
    let aside = tempfile::Builder::new()
        .prefix(".")
        .suffix(TEMPORARY)
        .make_in(folder, |aside| {
            if aside.symlink_metadata().is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, aside)
        });
    // Without the right to change the folder the name stays.
    let Ok(aside) = aside else { return };
    let number = |path: &Path| {
        let found = path.symlink_metadata().ok()?;
        Some((found.dev(), found.ino()))
    };
    let number_aside = number(aside.path());
    if number_aside.is_some() && number_aside == number(second) {
        // Dropping it removes the name, and the file has the second one.
        return;
    }
    if let Ok(((), aside)) = aside.keep() {
        // It fails when somebody saved once more. The older version then stays beside the newest one.
        drop(after_a_look(&aside, from));
    }
}

/// For a disk that knows no better. Between the look and the move somebody can take the place.
fn after_a_look(from: &Path, to: &Path) -> io::Result<()> {
    match to.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
        Err(error) => Err(error),
    }
}

/// NOTE: Microsoft, `MoveFileExW`; without a flag it replaces nothing and copies nothing.
#[cfg(windows)]
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // The whole name of a folder has no limit of 260 letters.
    let whole = |path: &Path| {
        let (folder, name) = path.parent().zip(path.file_name())?;
        let path = folder.canonicalize().ok()?.join(name);
        path.into_os_string().into_string().ok()
    };
    // The call takes text only, and a name on Windows can be something else.
    let Some((from, to)) = whole(from).zip(whole(to)) else {
        return after_a_look(from, to);
    };
    winsafe::MoveFileEx(&from, Some(&to), winsafe::co::MOVEFILE::default()).map_err(from_windows)
}

#[cfg(windows)]
pub(super) fn from_windows(error: winsafe::co::ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.raw().cast_signed())
}
