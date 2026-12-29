// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use super::flush::flush;
use super::target;

/// A copy that keeps the contents of a file.
#[derive(Debug)]
pub(crate) struct Copied {
    pub(crate) path: PathBuf,
    /// Whether this call made it.
    is_new: bool,
}

impl Copied {
    /// Removes a copy that turned out not to be needed, and never an earlier one.
    pub(crate) fn undo(self) {
        if self.is_new {
            // NOTE: our own design; a copy too many does no harm.
            drop(fs::remove_file(self.path));
        }
    }
}

/// Copies the contents of a file to a new name beside it, such as `settings.broken-1.toml`.
///
/// An earlier copy is never overwritten. A copy with the same contents is used again, so
/// trying twice does not make two of them.
pub(crate) fn copy_aside(path: &Path, label: &str, contents: &[u8]) -> io::Result<Copied> {
    let folder = target::folder(path).ok_or(io::ErrorKind::InvalidFilename)?;
    for number in 1..u32::MAX {
        let copy = folder.join(name(path, label, number));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&copy) {
            Ok(mut file) => {
                let written = file.write_all(contents).and_then(|()| flush(&file));
                if let Err(error) = written {
                    drop(file);
                    drop(fs::remove_file(&copy));
                    return Err(error);
                }
                return Ok(Copied {
                    path: copy,
                    is_new: true,
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&copy).is_ok_and(|earlier| earlier == contents) {
                    return Ok(Copied {
                        path: copy,
                        is_new: false,
                    });
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn name(path: &Path, label: &str, number: u32) -> OsString {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(".{label}-{number}"));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    name
}
