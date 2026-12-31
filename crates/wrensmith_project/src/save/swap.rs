// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::thread;

#[cfg(windows)]
use super::free::from_windows;
#[cfg(unix)]
use super::free::is_unknown_here;
use super::free::move_to_free_place;
#[cfg(windows)]
use super::{is_held, with_patience};

/// What came of [`swap`].
#[derive(Debug)]
#[must_use]
pub struct Swapped {
    /// Where the old one is, or what the system answered.
    pub old: io::Result<PathBuf>,
    /// Earlier versions that an editor saved in the same moment, as [`move_to_free_place`] returns them.
    /// Each one stands beside a file that moved, also when it did not work in the end.
    pub beside: Vec<PathBuf>,
}

/// Puts a file or link in the place of another one, and loses neither.
///
/// macOS and Linux exchange both in one step. Where a disk does not promise that, the old one gets the name
/// `aside` first. All three have to be on one disk. On Windows the new file takes over the rights and
/// the other streams of the old one.
///
/// A program that ends between those two moves leaves nothing at `target`, the old one at `aside` and the
/// new one at `new`. So write down all three places before you call this, and look there at the next start.
/// Whoever saves a file of its own calls [`save`](super::save), which has no such moment.
///
/// Compare the old one afterwards. A program can have written to it until the last moment.
///
/// # Errors
///
/// [`Swapped::old`] has what the system answered. The old one stands at `target` then, or at `aside` when
/// somebody made something at `target` in the same moment.
pub fn swap(new: &Path, target: &Path, aside: &Path) -> Swapped {
    let old = match at_once(new, target, aside) {
        Ok(Some(old)) => Ok(old),
        Ok(None) => return set_aside(new, target, aside, move_to_free_place),
        Err(error) => Err(error),
    };
    Swapped {
        old,
        beside: Vec::new(),
    }
}

/// Does it in two steps. A test has its own `move_to`, because few disks let an editor save in between.
pub(super) fn set_aside(
    new: &Path,
    target: &Path,
    aside: &Path,
    move_to: impl Fn(&Path, &Path) -> io::Result<Option<PathBuf>>,
) -> Swapped {
    let mut beside = Vec::new();
    let mut step = |from: &Path, to: &Path| {
        beside.extend(move_to(from, to)?);
        Ok(())
    };
    // When an editor saved twice in this moment, the place is taken and the next step says so.
    let old = step(target, aside).and_then(|()| {
        step(new, target).inspect_err(|_| {
            // The caller finds it at `aside` when even this does not work.
            drop(step(aside, target));
        })
    });
    Swapped {
        old: old.map(|()| aside.to_owned()),
        beside,
    }
}

/// Returns nothing when the disk cannot do it.
#[cfg(unix)]
fn at_once(new: &Path, target: &Path, _aside: &Path) -> io::Result<Option<PathBuf>> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    #[cfg(target_os = "macos")]
    if !target.parent().is_some_and(super::promise::can_exchange) {
        return Ok(None);
    }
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
        drop(move_to_free_place(aside, target));
    }
    Ok(None)
}
