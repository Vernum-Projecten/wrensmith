// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A folder that the app made for itself.
//!
//! A folder of a project is an [`OpenFolder`](super::OpenFolder), and only a path of a trusted project leads to
//! one. Nobody asks for trust here, so this is another type, and the two cannot take each other's place.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::Path;

use cap_std::fs::{OpenOptions, OpenOptionsExt as _};

use super::OpenFolder;
use crate::mark::identity;

/// A folder of the app that is open. What is done with it happens in this folder, whatever takes its place, and no
/// name in it is followed when it is a link.
///
/// On Windows nobody can move or delete it while this is open.
#[derive(Debug)]
pub struct AppFolder(OpenFolder);

impl AppFolder {
    /// Opens a folder, and follows no link in its place. The folders above it can be links of a person.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, [`io::ErrorKind::NotADirectory`] when a link or a file stands there, and
    /// [`io::ErrorKind::CrossesDevices`] when somebody connected another disk there.
    pub fn open(path: &Path) -> io::Result<Self> {
        // The systems have several names for a link in the place of a folder.
        let folder =
            identity::hold_beside_its_parent(path).map_err(
                |error| match std::fs::symlink_metadata(path) {
                    Ok(found) if !found.is_dir() => io::ErrorKind::NotADirectory.into(),
                    _ => error,
                },
            )?;
        Ok(Self(OpenFolder::new(folder, path)))
    }

    /// Says whether only this user can change what is in this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    #[cfg(unix)]
    pub fn is_private(&self) -> io::Result<bool> {
        use cap_std::fs::MetadataExt as _;
        let found = self.0.folder.dir_metadata()?;
        let me = rustix::process::getuid().as_raw();
        Ok(is_private_to(me, found.uid(), found.mode()))
    }

    /// Says whether this user owns the folder.
    ///
    /// Some disks keep no owner, such as one with FAT, and give everything to the user for whom somebody connected
    /// them. There a new file of this user belongs to that one too, so the folder counts as ours.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    #[cfg(unix)]
    pub fn is_mine(&self) -> io::Result<bool> {
        use cap_std::fs::MetadataExt as _;
        use std::os::unix::fs::MetadataExt as _;
        let me = rustix::process::getuid().as_raw();
        if self.0.folder.dir_metadata()?.uid() == me {
            return Ok(true);
        }
        // In a folder of somebody else that is closed to us, nothing is ours.
        let Ok(tried) = self.new_file(OWNER) else {
            return Ok(false);
        };
        let owner = tried.metadata().map(|found| found.uid());
        self.remove(OsStr::new(OWNER))?;
        Ok(owner? != me)
    }

    /// Says whether this user owns the folder. On Windows it lies in the profile of the user.
    ///
    /// # Errors
    ///
    /// The other systems can say no.
    #[cfg(windows)]
    pub fn is_mine(&self) -> io::Result<bool> {
        Ok(true)
    }

    /// Says whether only this user can change what is in this folder. On Windows the profile of the user around it
    /// takes care of that.
    ///
    /// # Errors
    ///
    /// The other systems can say no.
    #[cfg(windows)]
    pub fn is_private(&self) -> io::Result<bool> {
        Ok(true)
    }

    /// Lets only this user open this folder. A disk that keeps no rights stays open to others.
    ///
    /// # Errors
    ///
    /// Returns what the system answered for a folder of somebody else.
    #[cfg(unix)]
    pub fn make_private(&self) -> io::Result<()> {
        // The owner can always do this. So for them the disk is what says no: vfat(5) of Linux answers so.
        match rustix::fs::fchmod(&self.0.folder, rustix::fs::Mode::RWXU) {
            Err(error) if !self.is_mine()? => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// Does nothing on Windows, as [`Self::is_private`] says.
    ///
    /// # Errors
    ///
    /// The other systems can say no.
    #[cfg(windows)]
    pub fn make_private(&self) -> io::Result<()> {
        Ok(())
    }

    /// Returns the names in this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn names(&self) -> io::Result<Vec<OsString>> {
        self.0.names()
    }

    /// Says what stands at a name.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, and [`io::ErrorKind::NotFound`] when nothing does.
    pub fn at(&self, name: &OsStr) -> io::Result<At> {
        // `cap-std` does not call a junction a link.
        #[cfg(windows)]
        let found = std::fs::symlink_metadata(self.0.path.join(name))?;
        #[cfg(not(windows))]
        let found = self.0.symlink_metadata(Path::new(name))?;
        Ok(if found.is_symlink() {
            At::Link
        } else if found.is_dir() {
            At::Folder
        } else {
            At::File
        })
    }

    /// Opens a file to read it, and no link. On Windows nobody can write to it or remove it until it is closed.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, and [`io::ErrorKind::InvalidInput`] when no file stands there.
    pub fn read(&self, name: &str) -> io::Result<File> {
        if self.at(OsStr::new(name))? != At::File {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        options.share_mode(FILE_SHARE_READ);
        #[cfg(unix)]
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed());
        let file = self.0.open_with(Path::new(name), &options)?.into_std();
        if file.metadata()?.is_file() {
            Ok(file)
        } else {
            Err(io::ErrorKind::InvalidInput.into())
        }
    }

    /// Makes a new file that only this user can open, whatever the umask is. A file or a link with that name goes
    /// away first, because somebody else can still have the file open, and the link would lead elsewhere.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn new_file(&self, name: &str) -> io::Result<File> {
        match self.at(OsStr::new(name)) {
            Ok(At::Folder) => return Err(io::ErrorKind::IsADirectory.into()),
            Ok(At::File | At::Link) => self.remove(OsStr::new(name))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        Ok(self.0.open_with(Path::new(name), &options)?.into_std())
    }

    /// Gives a file another name, in the place of a file that has it.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.0.rename(Path::new(from), Path::new(to))
    }

    /// Removes what stands at a name, a folder with everything in it. What a link leads to stays.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn remove(&self, name: &OsStr) -> io::Result<()> {
        let at = self.at(name)?;
        let name = Path::new(name);
        #[cfg(not(windows))]
        return match at {
            At::Folder => remove_folder(&self.0.folder, name),
            At::File | At::Link => self.0.remove_file(name),
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTypeExt as _;
            let path = self.0.path.join(name);
            match at {
                At::Folder => std::fs::remove_dir_all(path),
                // This removes the link itself:
                // <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-removedirectoryw>
                At::Link if path.symlink_metadata()?.file_type().is_symlink_dir() => {
                    std::fs::remove_dir(path)
                }
                At::File | At::Link => std::fs::remove_file(path),
            }
        }
    }

    /// Removes everything in this folder.
    ///
    /// # Errors
    ///
    /// Returns the first answer of the system that was no, after a try with each name.
    pub fn empty(&self) -> io::Result<()> {
        let mut first = Ok(());
        for name in self.names()? {
            match self.remove(&name) {
                // On a disk with FAT macOS removes a file `._one` together with `one`.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                removed => first = first.and(removed),
            }
        }
        first
    }
}

/// Removes a folder with everything in it, from one open folder to the next. It follows no link, and stops at another
/// disk.
///
/// `cap-std` 4.0.3 fails when a file goes away by itself. On a disk with FAT macOS removes `._one` together with
/// `one`.
#[cfg(unix)]
fn remove_folder(around: &impl std::os::fd::AsFd, name: &Path) -> io::Result<()> {
    use rustix::fs::{AtFlags, Mode, OFlags, fstat, openat, unlinkat};
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let folder = openat(around, name, flags, Mode::empty())?;
    if fstat(&folder)?.st_dev != fstat(around)?.st_dev {
        return Err(io::ErrorKind::CrossesDevices.into());
    }
    let mut first = Ok(());
    for name in names_in(&folder)? {
        first = first.and(remove_entry(&folder, &name));
    }
    first?;
    Ok(unlinkat(around, name, AtFlags::REMOVEDIR)?)
}

#[cfg(unix)]
fn remove_entry(folder: &std::os::fd::OwnedFd, name: &std::ffi::CStr) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;

    use rustix::fs::{AtFlags, FileType, statat, unlinkat};
    use rustix::io::Errno;
    let found = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW);
    let is_folder = match found {
        Err(Errno::NOENT) => return Ok(()),
        found => FileType::from_raw_mode(found?.st_mode) == FileType::Directory,
    };
    if is_folder {
        return remove_folder(folder, Path::new(OsStr::from_bytes(name.to_bytes())));
    }
    match unlinkat(folder, name, AtFlags::empty()) {
        Err(Errno::NOENT) | Ok(()) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(unix)]
fn names_in(folder: &std::os::fd::OwnedFd) -> io::Result<Vec<std::ffi::CString>> {
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(folder)? {
        let entry = entry?;
        if ![&b"."[..], b".."].contains(&entry.file_name().to_bytes()) {
            names.push(entry.file_name().to_owned());
        }
    }
    Ok(names)
}

/// The name of a file with which [`AppFolder::is_mine`] asks the disk who owns what this user makes.
pub const OWNER: &str = "eu-wrensmith-update-owner";

/// Is what stands at a name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum At {
    /// A file, or something else that is no folder.
    File,
    /// A real folder.
    Folder,
    /// A link of any kind, also a junction and a connected disk on Windows.
    Link,
}

/// Lets others read a file, and neither write to it nor remove it:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew>
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 1;

/// Says whether a folder of this owner with these rights is closed to everybody but me.
#[cfg(unix)]
const fn is_private_to(me: u32, owner: u32, rights: u32) -> bool {
    owner == me && rights & 0o777 == 0o700
}

#[cfg(test)]
mod tests;
