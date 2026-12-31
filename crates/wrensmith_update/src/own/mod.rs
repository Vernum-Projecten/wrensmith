// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A folder that the app makes for a moment, beside things that are not ours.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{fs, io};

use wrensmith_place::app::AppFolder;

/// So many letters and numbers come behind the beginning of a name, by chance.
const LETTERS: usize = 6;

/// Says whether [`OwnFolder::new`] makes such a name with this beginning.
pub(crate) fn is_name(name: &OsStr, begin: &OsStr) -> bool {
    let letters = name
        .as_encoded_bytes()
        .strip_prefix(begin.as_encoded_bytes());
    letters.is_some_and(|letters| {
        letters.len() == LETTERS && letters.iter().all(u8::is_ascii_alphanumeric)
    })
}

/// A new folder that only this user can open. Dropping it removes it.
///
/// It is emptied while it is open, and only an empty folder is removed by its path. So nothing else can go, also when
/// another user who can change the folder around it puts something in its place.
#[derive(Debug)]
pub(crate) struct OwnFolder {
    path: PathBuf,
    /// Is nothing when the folder stays.
    open: Option<AppFolder>,
}

impl OwnFolder {
    pub(crate) fn new(around: &Path, begin: &OsStr) -> io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(begin).rand_bytes(LETTERS);
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        Self::take(builder.tempdir_in(around)?.keep())
    }

    /// Takes a folder that was made a moment ago. Whoever can change the folder around it can put another one there
    /// before it is open, and nothing may go into that or away from it.
    fn take(path: PathBuf) -> io::Result<Self> {
        let open = AppFolder::open(&path)?;
        if open.is_mine()? && open.names()?.is_empty() {
            Ok(Self {
                path,
                open: Some(open),
            })
        } else {
            Err(io::Error::other("another folder took the place of ours"))
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Lets it stay with what is in it.
    #[cfg(unix)]
    pub(crate) fn keep(mut self) {
        self.open = None;
    }
}

impl Drop for OwnFolder {
    fn drop(&mut self) {
        if let Some(open) = self.open.take()
            && let Err(error) = remove(open, &self.path)
        {
            tracing::warn!(%error, "a folder for a moment stays until the next start");
        }
    }
}

/// Removes a folder of ours that is open.
pub(crate) fn remove(open: AppFolder, path: &Path) -> io::Result<()> {
    open.empty()?;
    // Nobody can remove a folder of Windows that is open.
    drop(open);
    fs::remove_dir(path)
}

#[cfg(test)]
mod tests;
