// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::Path;

/// So much is copied before the next question whether to go on.
const PIECE: usize = 1024 * 1024;

/// What to do with a link in the place of a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Links {
    /// Open what it leads to.
    Follow,
    /// Refuse it, because it could lead out of the project.
    Refuse,
}

/// Opens a file for reading, and refuses everything that only has the name of one.
///
/// A pipe would otherwise hold whoever opens it until somebody writes into it.
///
/// # Errors
///
/// Returns what the system answered, or [`io::ErrorKind::InvalidInput`] when it is no file.
pub fn open_real_file(path: &Path, links: Links) -> io::Result<File> {
    let file = open(path, links)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::ErrorKind::InvalidInput.into())
    }
}

#[cfg(unix)]
fn open(path: &Path, links: Links) -> io::Result<File> {
    use rustix::fs::OFlags;
    use std::os::unix::fs::OpenOptionsExt as _;
    let flags = match links {
        Links::Follow => OFlags::NONBLOCK,
        Links::Refuse => OFlags::NONBLOCK | OFlags::NOFOLLOW,
    };
    OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(path)
}

#[cfg(windows)]
fn open(path: &Path, links: Links) -> io::Result<File> {
    if links == Links::Refuse && path.symlink_metadata()?.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    OpenOptions::new().read(true).open(path)
}

/// Copies the bytes of a file to a name that is free. Only the user may read and write the copy.
///
/// A disk such as APFS or Btrfs shares the room of both until one changes. It returns `false` when
/// `goes_on` said no. Nothing is left of a copy that did not become whole.
///
/// # Errors
///
/// Returns what the system answered.
pub fn copy_to_new_file(from: &Path, to: &Path, goes_on: impl Fn() -> bool) -> io::Result<bool> {
    let mut source = open_real_file(from, Links::Refuse)?;
    if share(&source, from, to)? {
        return Ok(true);
    }
    let mut copy = create_private(to)?;
    let copied = copy_bytes(&mut source, &mut copy, goes_on);
    drop(copy);
    if !matches!(copied, Ok(true)) {
        remove(to);
    }
    copied
}

fn copy_bytes(source: &mut File, copy: &mut File, goes_on: impl Fn() -> bool) -> io::Result<bool> {
    let mut buffer = vec![0; PIECE];
    loop {
        if !goes_on() {
            return Ok(false);
        }
        match source.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(read) => copy.write_all(buffer.get(..read).unwrap_or_default())?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

// NOTE: our own design; what stays takes room and does no harm.
fn remove(path: &Path) {
    drop(fs::remove_file(path));
}

/// Makes the copy with the room of the first file, or says that this disk cannot do so.
#[cfg(target_os = "macos")]
fn share(source: &File, _from: &Path, to: &Path) -> io::Result<bool> {
    use rustix::fs::{CWD, CloneFlags, fclonefileat};
    use std::os::macos::fs::MetadataExt as _;
    use std::os::unix::fs::PermissionsExt as _;
    // NOTE: Apple, chflags(2); the marks of a locked file and of one that only grows, set by the user
    // or the system. A copy would be locked as well, and nobody could remove it.
    const LOCKED: u32 = 0x2 | 0x4 | 0x2_0000 | 0x4_0000;
    if source.metadata()?.st_flags() & LOCKED != 0 {
        return Ok(false);
    }
    if fclonefileat(source, CWD, to, CloneFlags::NOOWNERCOPY).is_err() {
        return Ok(false);
    }
    // The copy has the rights of the first file.
    let private = fs::set_permissions(to, fs::Permissions::from_mode(0o600));
    if private.is_err() {
        remove(to);
    }
    private.map(|()| true)
}

#[cfg(target_os = "linux")]
fn share(source: &File, _from: &Path, to: &Path) -> io::Result<bool> {
    let copy = create_private(to)?;
    let is_shared = rustix::fs::ioctl_ficlone(&copy, source).is_ok();
    drop(copy);
    if !is_shared {
        remove(to);
    }
    Ok(is_shared)
}

/// The system copies the whole file itself, because it can share the room on some disks.
#[cfg(windows)]
fn share(_source: &File, from: &Path, to: &Path) -> io::Result<bool> {
    // The system would replace a file that has the name, so we take it first.
    drop(create_private(to)?);
    let copied = fs::copy(from, to).and_then(|_| {
        let mut permissions = to.metadata()?.permissions();
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "on Windows this is one mark, and the folder decides who may write"
        )]
        permissions.set_readonly(false);
        fs::set_permissions(to, permissions)
    });
    if copied.is_err() {
        remove(to);
    }
    copied.map(|()| true)
}
