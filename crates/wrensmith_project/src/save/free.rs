// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;

/// Gives a file another name, and fails when that one is taken.
///
/// NOTE: `renameat2(2)` with `RENAME_NOREPLACE` on Linux, `renamex_np(2)` with `RENAME_EXCL` on macOS.
#[cfg(unix)]
pub(super) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(Errno::INVAL | Errno::NOTSUP | Errno::NOSYS) => without_the_flag(from, to),
        done => Ok(done?),
    }
}

/// Some disks do not know the flag. A second name for the file fails too when the place is taken.
#[cfg(unix)]
pub(super) fn without_the_flag(from: &Path, to: &Path) -> io::Result<()> {
    if !from.symlink_metadata()?.is_symlink() && std::fs::hard_link(from, to).is_ok() {
        // The file is in its place now. An old name that stays does no harm, and taking the new one away
        // could hit what another program put there meanwhile.
        drop(std::fs::remove_file(from));
        return Ok(());
    }
    if to.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // NOTE: our own design; exFAT has no second names, and this look is all there is.
    std::fs::rename(from, to)
}

/// NOTE: Microsoft, `MoveFileExW`; without a flag it replaces nothing and copies nothing.
#[cfg(windows)]
pub(super) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // The whole name of a folder has no limit of 260 letters.
    let whole = |path: &Path| {
        let (folder, name) = path.parent().zip(path.file_name())?;
        let path = folder.canonicalize().ok()?.join(name);
        path.into_os_string().into_string().ok()
    };
    let (from, to) = whole(from)
        .zip(whole(to))
        .ok_or(io::ErrorKind::InvalidFilename)?;
    let done = winsafe::MoveFileEx(&from, Some(&to), winsafe::co::MOVEFILE::default());
    done.map_err(|error| {
        let code = i32::try_from(error.raw()).unwrap_or_default();
        io::Error::from_raw_os_error(code)
    })
}
