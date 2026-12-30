// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io;

/// Brings a file to the disk.
pub(super) fn flush(file: &File) -> io::Result<()> {
    flush_with(|| file.sync_all(), || plain(file))
}

/// Flushes with `full`, and with `plain` when the place of the file does not know `full`.
///
/// On macOS the standard library asks the disk itself to empty its memory. Apple documents
/// that for the file systems of its own disks only, and a network share can refuse it.
pub(super) fn flush_with(
    full: impl FnOnce() -> io::Result<()>,
    plain: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    match full() {
        Err(error) if is_unknown_here(&error) => plain(),
        finished => finished,
    }
}

#[cfg(target_os = "macos")]
pub(super) fn plain(file: &File) -> io::Result<()> {
    Ok(rustix::fs::fsync(file)?)
}

/// Elsewhere the standard library already uses the only way there is.
#[cfg(not(target_os = "macos"))]
pub(super) fn plain(file: &File) -> io::Result<()> {
    file.sync_all()
}

/// Whether the file system does not know the request. A full or broken disk is something else.
#[cfg(target_os = "macos")]
fn is_unknown_here(error: &io::Error) -> bool {
    use rustix::io::Errno;
    // NOTE: Apple, fcntl(2) and intro(2); a file system answers in any of these ways when it
    // has no `F_FULLFSYNC`.
    [
        Errno::NOTSUP,
        Errno::OPNOTSUPP,
        Errno::NOTTY,
        Errno::INVAL,
        Errno::NOSYS,
    ]
    .iter()
    .any(|errno| error.raw_os_error() == Some(errno.raw_os_error()))
}

#[cfg(not(target_os = "macos"))]
fn is_unknown_here(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Unsupported
}
