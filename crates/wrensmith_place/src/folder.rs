// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An open folder, and what is done from it.

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path};

use cap_std::fs::{Dir, File, Metadata, OpenOptions};

use crate::mark::identity::hold;

/// A folder of a trusted project, or of the app itself, that is open. What is done with it happens in this folder, whatever takes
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
    /// Opens a folder of the app itself, and follows no link that stands in its place.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, and [`io::ErrorKind::NotADirectory`] when a link or a file stands there.
    pub fn of_the_app(path: &Path) -> io::Result<Self> {
        // The systems have several names for a link in the place of a folder.
        let folder = hold(path).map_err(|error| match std::fs::symlink_metadata(path) {
            Ok(found) if !found.is_dir() => io::ErrorKind::NotADirectory.into(),
            _ => error,
        })?;
        // Windows opens the link itself.
        if folder.metadata()?.is_dir() {
            Ok(Self::new(folder, path))
        } else {
            Err(io::ErrorKind::NotADirectory.into())
        }
    }

    /// Says whether only this user can change what is in this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    #[cfg(unix)]
    pub fn is_private(&self) -> io::Result<bool> {
        use cap_std::fs::MetadataExt as _;
        let found = self.folder.dir_metadata()?;
        let me = rustix::process::getuid().as_raw();
        Ok(is_private_to(me, found.uid(), found.mode()))
    }

    /// Says whether only this user can change what is in this folder. On Windows the folder around it, which
    /// belongs to the user, takes care of that.
    ///
    /// # Errors
    ///
    /// The other systems can say no.
    #[cfg(windows)]
    #[expect(
        clippy::unused_self,
        clippy::unnecessary_wraps,
        reason = "the other systems have to ask"
    )]
    pub fn is_private(&self) -> io::Result<bool> {
        Ok(true)
    }

    /// Lets only this user open this folder.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, such as for a folder of somebody else.
    #[cfg(unix)]
    pub fn make_private(&self) -> io::Result<()> {
        rustix::fs::fchmod(&self.folder, rustix::fs::Mode::RWXU)?;
        Ok(())
    }

    /// Does nothing on Windows, as [`Self::is_private`] says.
    ///
    /// # Errors
    ///
    /// The other systems can say no.
    #[cfg(windows)]
    #[expect(
        clippy::unused_self,
        clippy::unnecessary_wraps,
        reason = "the other systems have to ask"
    )]
    pub fn make_private(&self) -> io::Result<()> {
        Ok(())
    }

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

    /// Removes a folder in this one with everything in it. A link in there goes away, and what it leads to stays.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn remove_folder(&self, name: &Path) -> io::Result<()> {
        #[cfg(not(windows))]
        return self.folder.remove_dir_all(name);
        #[cfg(windows)]
        return std::fs::remove_dir_all(self.path.join(name));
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

/// Says whether a folder of this owner with these rights is closed to everybody but me.
#[cfg(unix)]
const fn is_private_to(me: u32, owner: u32, rights: u32) -> bool {
    owner == me && rights & 0o777 == 0o700
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use std::fs;

    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_folder_is_private_when_it_is_mine_and_closed() {
        assert!(is_private_to(501, 501, 0o40_700));
        for (owner, rights) in [
            (0, 0o40_700),
            (502, 0o40_700),
            (501, 0o40_750),
            (501, 0o40_701),
        ] {
            assert!(!is_private_to(501, owner, rights), "{owner} {rights:o}");
        }
    }

    #[cfg(unix)]
    fn link(to: &Path, at: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(to, at)
    }

    /// A junction, which each user of Windows can make.
    #[cfg(windows)]
    #[expect(
        clippy::disallowed_types,
        reason = "only a command of Windows makes one"
    )]
    fn link(to: &Path, at: &Path) -> io::Result<()> {
        let done = std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .args([at, to])
            .output()?;
        if done.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("{done:?}")))
        }
    }

    #[test]
    fn a_link_or_a_file_is_no_folder_of_the_app() -> io::Result<()> {
        let around = tempfile::tempdir()?;
        let real = around.path().join("real");
        fs::create_dir(&real)?;
        assert_eq!(OpenFolder::of_the_app(&real)?.names()?.len(), 0);
        let at = around.path().join("link");
        link(&real, &at)?;
        let file = around.path().join("file");
        fs::write(&file, "")?;
        for wrong in [&at, &file] {
            let error = OpenFolder::of_the_app(wrong)
                .err()
                .map(|error| error.kind());
            assert_eq!(
                error,
                Some(io::ErrorKind::NotADirectory),
                "{}",
                wrong.display()
            );
        }
        let gone = OpenFolder::of_the_app(&around.path().join("gone"));
        assert!(matches!(gone, Err(error) if error.kind() == io::ErrorKind::NotFound));
        Ok(())
    }

    #[test]
    fn what_a_link_leads_to_stays() -> io::Result<()> {
        let around = tempfile::tempdir()?;
        let (theirs, ours) = (around.path().join("theirs"), around.path().join("ours"));
        fs::create_dir(&theirs)?;
        fs::write(theirs.join("one"), "one")?;
        fs::create_dir_all(ours.join("old/deep"))?;
        link(&theirs, &ours.join("old/deep/link"))?;
        let folder = OpenFolder::of_the_app(&ours)?;
        folder.remove_folder(Path::new("old"))?;
        assert_eq!(folder.names()?.len(), 0);
        assert_eq!(fs::read(theirs.join("one"))?, b"one");
        Ok(())
    }
}
