// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// More links than this in a row is a circle. Linux has the same limit.
const MOST_LINKS: usize = 40;

/// Follows symbolic links to the file that has to be replaced, which may not exist yet.
pub(super) fn follow(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_owned();
    for _ in 0..MOST_LINKS {
        match fs::symlink_metadata(&target) {
            Ok(found) if found.is_symlink() => {
                let link = fs::read_link(&target)?;
                target = match folder(&target) {
                    // `join` replaces everything when the link is absolute.
                    Some(folder) => folder.join(link),
                    None => link,
                };
            }
            Ok(_) => return Ok(target),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(target),
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("the symbolic links form a circle"))
}

/// Returns the folder that a file is in, and `.` for a bare name.
pub(super) fn folder(path: &Path) -> Option<&Path> {
    path.file_name()?;
    let folder = path.parent()?;
    Some(if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    })
}
