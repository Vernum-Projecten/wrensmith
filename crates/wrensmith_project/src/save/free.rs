// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
#[cfg(unix)]
use std::fs::File;
use std::path::{Path, PathBuf};
use std::{fs, io, thread};

use super::{is_held, with_patience};

/// Moves a file, link or folder in one step to a place where nothing is.
///
/// The folder of the new place has to exist, on the same disk. [`std::fs::rename`] would write over a
/// file. Some disks know no such move. There the old name can stay beside the new one, when the system
/// does not let it go.
///
/// An editor can save under the old name in that same moment, and even twice. It returns the path of the
/// earlier one of these versions, which then stands beside the last one. Tell the user about it.
///
/// # Errors
///
/// Returns [`io::ErrorKind::AlreadyExists`] when something is there, or what the system answered. What
/// had to move is still where it was.
pub fn move_to_free_place(from: &Path, to: &Path) -> io::Result<Option<PathBuf>> {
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
fn rename(from: &Path, to: &Path) -> io::Result<Option<PathBuf>> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(error) if is_unknown_here(error) => without_the_flag(from, to),
        done => Ok(done.map(|()| None)?),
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
pub(super) fn without_the_flag(from: &Path, to: &Path) -> io::Result<Option<PathBuf>> {
    if from.symlink_metadata()?.is_file() && fs::hard_link(from, to).is_ok() {
        // The file is in its place now. An old name that stays does no harm, and taking the new one away
        // could hit what another program put there meanwhile.
        let aside = old_name_aside(from);
        return Ok(aside.and_then(|aside| settle_old_name(from, aside, to)));
    }
    after_a_look(from, to).map(|()| None)
}

/// Gives whatever has the old name of a moved file a free one beside it, such as `scene 1.ron`.
///
/// An editor can save under the old name, with a new file in its place. So it goes aside in one step, and
/// only then we look what it is. Everybody can see the name, because after a crash it can be the only copy.
#[cfg(unix)]
pub(super) fn old_name_aside(from: &Path) -> Option<PathBuf> {
    const MOST_NAMES: u32 = 1_000;
    let mut names = (1..=MOST_NAMES).map(|number| from.with_file_name(numbered(from, number)));
    let aside = names.find_map(|aside| {
        // An empty file keeps the name free for the next step.
        match File::create_new(&aside) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
            made => Some(made.map(|_file| aside)),
        }
    });
    // Without the right to change the folder the old name stays, which does no harm.
    let aside = aside?.ok()?;
    if fs::rename(from, &aside).is_err() {
        drop(fs::remove_file(&aside));
        return None;
    }
    Some(aside)
}

/// Removes what went aside when it is only a second name of the moved file. Another file gets its name
/// back. When somebody saved once more, it stays where it is, and its path comes back.
#[cfg(unix)]
pub(super) fn settle_old_name(from: &Path, aside: PathBuf, moved: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;

    let number = |path: &Path| {
        let found = path.symlink_metadata().ok()?;
        Some((found.dev(), found.ino()))
    };
    let number_aside = number(&aside);
    let is_the_moved_one = number_aside.is_some() && number_aside == number(moved);
    // A second name replaces nothing, so it cannot hit a file that came in this moment.
    if is_the_moved_one || fs::hard_link(&aside, from).is_ok() {
        drop(fs::remove_file(&aside));
        return None;
    }
    Some(aside)
}

/// Puts a number before the end of a name, so that the file still opens in the same program.
#[must_use]
pub fn numbered(path: &Path, number: u32) -> OsString {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" {number}"));
    if let Some(end) = path.extension() {
        name.push(".");
        name.push(end);
    }
    name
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
fn rename(from: &Path, to: &Path) -> io::Result<Option<PathBuf>> {
    // The whole name of a folder has no limit of 260 letters.
    let whole = |path: &Path| {
        let (folder, name) = path.parent().zip(path.file_name())?;
        let path = folder.canonicalize().ok()?.join(name);
        path.into_os_string().into_string().ok()
    };
    // The call takes text only, and a name on Windows can be something else.
    let Some((from, to)) = whole(from).zip(whole(to)) else {
        return after_a_look(from, to).map(|()| None);
    };
    let moved = winsafe::MoveFileEx(&from, Some(&to), winsafe::co::MOVEFILE::default());
    moved.map(|()| None).map_err(from_windows)
}

#[cfg(windows)]
pub(super) fn from_windows(error: winsafe::co::ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.raw().cast_signed())
}
