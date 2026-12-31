// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An open folder, and what is done from it.

pub mod app;

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path};

use cap_std::fs::{Dir, File, Metadata, OpenOptions};

/// A folder of a trusted project that is open. What is done with it happens in this folder, whatever takes
/// its place.
///
/// On Windows nobody can move or delete it while this is open. `cap-std` 4.0.3 makes, renames, removes and
/// lists by path there, and that path is wrong for a folder on a network share:
/// <https://github.com/cap-std/cap-std/issues/453>. So these four use the path that was opened, which leads
/// to this folder as long as it is open.
#[derive(Debug)]
pub struct OpenFolder {
    folder: Dir,
    #[cfg(windows)]
    path: std::path::PathBuf,
}

impl OpenFolder {
    /// Takes a folder that was opened at this path, and that nobody can move on Windows.
    pub(crate) fn new(folder: std::fs::File, path: &Path) -> Self {
        #[cfg(not(windows))]
        let _: &Path = path;
        Self {
            folder: Dir::from_std_file(folder),
            #[cfg(windows)]
            path: path.to_owned(),
        }
    }

    /// Opens a folder in this one. An empty path is this folder itself.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, and an error for a path that leads out.
    pub fn open_folder(self, inside: &Path) -> io::Result<Self> {
        self.walk(inside, |_, _| Ok(()))
    }

    /// Opens a folder in this one, and makes each one on the way that is missing.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::open_folder`].
    pub fn make_folder(self, inside: &Path) -> io::Result<Self> {
        self.walk(inside, |folder, name| match folder.make(name) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
            _ => Ok(()),
        })
    }

    /// Goes from one folder to the next, so that each one is held while the next is opened.
    fn walk(
        self,
        inside: &Path,
        before: impl Fn(&Self, &Path) -> io::Result<()>,
    ) -> io::Result<Self> {
        let mut folder = self;
        for part in inside.components() {
            let Component::Normal(name) = part else {
                return Err(io::ErrorKind::InvalidInput.into());
            };
            let name = Path::new(name);
            before(&folder, name)?;
            folder = Self {
                folder: folder.folder.open_dir(name)?,
                #[cfg(windows)]
                path: folder.path.join(name),
            };
        }
        Ok(folder)
    }

    /// Asks the system what stands there. An empty path is this folder itself.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn metadata(&self, inside: &Path) -> io::Result<Metadata> {
        if inside.as_os_str().is_empty() {
            self.folder.dir_metadata()
        } else {
            self.folder.metadata(inside)
        }
    }

    /// Like [`Self::metadata`], and follows no link at the end.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn symlink_metadata(&self, inside: &Path) -> io::Result<Metadata> {
        self.folder.symlink_metadata(inside)
    }

    /// Opens a file in this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn open_with(&self, inside: &Path, options: &OpenOptions) -> io::Result<File> {
        self.folder.open_with(inside, options)
    }

    #[cfg(not(windows))]
    fn make(&self, name: &Path) -> io::Result<()> {
        self.folder.create_dir(name)
    }

    #[cfg(windows)]
    fn make(&self, name: &Path) -> io::Result<()> {
        std::fs::DirBuilder::new().create(self.path.join(name))
    }

    /// Returns the names in this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn names(&self) -> io::Result<Vec<OsString>> {
        #[cfg(not(windows))]
        let entries = self.folder.entries()?;
        #[cfg(windows)]
        let entries = self.path.read_dir()?;
        Ok(entries.flatten().map(|entry| entry.file_name()).collect())
    }

    /// Gives a file in this folder another name, in the place of a file that has it.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn rename(&self, file: &Path, name: &Path) -> io::Result<()> {
        #[cfg(not(windows))]
        return self.folder.rename(file, &self.folder, name);
        #[cfg(windows)]
        return std::fs::rename(self.path.join(file), self.path.join(name));
    }

    /// Removes a file in this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn remove_file(&self, name: &Path) -> io::Result<()> {
        #[cfg(not(windows))]
        return self.folder.remove_file(name);
        #[cfg(windows)]
        return std::fs::remove_file(self.path.join(name));
    }

    /// Opens this folder once more, in a way that the system can flush.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    #[cfg(unix)]
    pub fn to_flush(&self) -> io::Result<std::fs::File> {
        // NOTE: Linux, open(2); a folder that is only a place on a path (`O_PATH`) cannot be flushed.
        Ok(self.folder.open(".")?.into_std())
    }

    /// Says whether both are the same folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    #[cfg(unix)]
    pub fn is_the_same_as(&self, other: &Self) -> io::Result<bool> {
        use cap_std::fs::MetadataExt as _;
        let of = |folder: &Self| {
            let found = folder.folder.dir_metadata()?;
            io::Result::Ok((found.dev(), found.ino()))
        };
        Ok(of(self)? == of(other)?)
    }
}
