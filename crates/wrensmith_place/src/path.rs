// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use cap_std::fs::Dir;

use crate::mark::FolderMark;
use crate::nearby::leads_to_another_computer;
use crate::readable::{self, without};
use crate::trusted::{self, About, Trusted, WrongFolder};

/// The folder of a project, with every symbolic link in it resolved.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProjectRoot {
    folder: PathBuf,
    opened: PathBuf,
    trusted: Option<Arc<Trusted>>,
}

/// A place inside a project, which may not exist yet.
///
/// Only [`ProjectRoot::resolve`] makes one. The file system can change afterwards,
/// so resolve a path again when time has passed.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProjectPath {
    absolute: PathBuf,
    relative: PathBuf,
    trusted: Option<Arc<Trusted>>,
}

/// A reason why a path was refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PathError {
    /// The project folder is missing or cannot be read.
    #[error("the project folder {} cannot be opened", .folder.display())]
    Root {
        /// The folder that was asked for.
        folder: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// The project path leads to something else than a folder.
    #[error("{} is not a folder", .0.display())]
    NotAFolder(PathBuf),
    /// The path leads out of the project.
    #[error("{} is outside the project", .0.display())]
    Outside(PathBuf),
    /// Part of the path cannot be looked up.
    #[error("{} cannot be looked up", .path.display())]
    Lookup {
        /// The path that was asked for.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
}

impl ProjectRoot {
    /// Opens a project folder.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is missing, cannot be read, or is a file.
    pub fn open(folder: impl AsRef<Path>) -> Result<Self, PathError> {
        let asked = folder.as_ref();
        let folder = asked.canonicalize().map_err(|source| PathError::Root {
            folder: asked.to_owned(),
            source,
        })?;
        if folder.is_dir() {
            Ok(Self {
                folder,
                opened: asked.to_owned(),
                trusted: None,
            })
        } else {
            Err(PathError::NotAFolder(asked.to_owned()))
        }
    }

    /// Returns the project with the mark of the folder that a person trusted.
    ///
    /// Its files are opened from that folder only. When another one takes its place, opening and saving fail
    /// with [`WrongFolder`](crate::WrongFolder).
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is away or is another one already.
    pub fn trusted(mut self, mark: FolderMark) -> Result<Self, PathError> {
        let trusted = Trusted::new(self.folder.clone(), mark);
        let entered = trusted.enter();
        entered.map_err(|source| PathError::Root {
            folder: self.opened.clone(),
            source,
        })?;
        self.trusted = Some(Arc::new(trusted));
        Ok(self)
    }

    /// Returns what stood in the place of the trusted folder since the last call, also when it is back.
    ///
    /// Opening and saving a file note it, on any thread. All copies of this project share it.
    #[must_use]
    pub fn take_seen(&self) -> Vec<WrongFolder> {
        let trusted = self.trusted.as_ref();
        trusted.map_or_else(Vec::new, |trusted| trusted.take_seen())
    }

    /// Returns the folder itself.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Returns the folder as a person writes it, to store it in a file.
    ///
    /// A name that is no Unicode loses the parts that no text can hold.
    #[must_use]
    pub fn readable(&self) -> String {
        let folder = self.folder.to_string_lossy();
        without(&folder).unwrap_or_else(|| folder.into_owned())
    }

    /// Returns the exact name when [`ProjectRoot::readable`] loses a part of it.
    #[must_use]
    pub fn unreadable(&self) -> Option<&[u8]> {
        let name = self.folder.as_os_str();
        name.to_str().is_none().then_some(name.as_encoded_bytes())
    }

    /// Finds a place inside the project.
    ///
    /// `path` is relative to the project, or starts with the project folder as it was
    /// opened or as [`ProjectRoot::folder`] gives it. Any other absolute path is refused
    /// without touching it, because opening one can already contact another computer.
    /// Symbolic links are followed before the check, so a link cannot lead out unnoticed.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Outside`] when the path leaves the project, also halfway, and
    /// [`PathError::Lookup`] when the system cannot answer.
    pub fn resolve(&self, path: impl AsRef<Path>) -> Result<ProjectPath, PathError> {
        let asked = path.as_ref();
        self.look_up(asked).map_err(|error| {
            // In another folder nearly everything is missing, and that would hide the real reason.
            let entered = self.trusted.as_ref().map(|trusted| trusted.enter());
            match entered {
                Some(Err(source)) if WrongFolder::of(&source).is_some() => PathError::Lookup {
                    path: asked.to_owned(),
                    source,
                },
                _ => error,
            }
        })
    }

    fn look_up(&self, asked: &Path) -> Result<ProjectPath, PathError> {
        let outside = || PathError::Outside(asked.to_owned());
        let inside = asked
            .strip_prefix(&self.folder)
            .or_else(|_| asked.strip_prefix(&self.opened))
            .unwrap_or(asked);
        let plain = plain_names(inside).ok_or_else(outside)?;
        let plain = self.folder.join(plain);
        if leads_to_another_computer(&self.folder, &plain) {
            return Err(outside());
        }
        let absolute = resolve_links(&plain).map_err(|error| match error {
            Link::Dangling => outside(),
            Link::System(source) => PathError::Lookup {
                path: asked.to_owned(),
                source,
            },
        })?;
        match absolute.strip_prefix(&self.folder) {
            Ok(relative) => Ok(ProjectPath {
                relative: relative.to_owned(),
                absolute,
                trusted: self.trusted.clone(),
            }),
            // NOTE: the error only repeats that the prefix differs.
            Err(_) => Err(outside()),
        }
    }
}

/// Builds the path again from its names, or returns nothing when it holds more than names.
///
/// This drops a slash at the end, which would hide a link from the check behind it.
fn plain_names(path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) if is_one_name(name) => plain.push(name),
            Component::Normal(_)
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => return None,
        }
    }
    Some(plain)
}

/// Whether the system sees one name, and other programs the same one.
fn is_one_name(name: &OsStr) -> bool {
    !cfg!(windows) || readable::is_one_name(&name.to_string_lossy())
}

impl ProjectPath {
    /// Returns the full path, for the file system.
    #[must_use]
    pub fn absolute(&self) -> &Path {
        &self.absolute
    }

    /// Opens the file to read it, from the trusted folder when the project has a mark.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, [`io::ErrorKind::IsADirectory`] for a folder,
    /// [`io::ErrorKind::InvalidInput`] for something else that is no file, and
    /// [`WrongFolder`](crate::WrongFolder) when the trusted folder is not in its place.
    pub fn open(&self) -> io::Result<File> {
        let Some(trusted) = &self.trusted else {
            let open = || trusted::open_path(&self.absolute);
            return trusted::open_file(|| self.about(), open);
        };
        let folder = trusted.enter()?;
        let look = || Ok((&folder.metadata(within(&self.relative))?).into());
        let open = || folder.open_with(&self.relative, &trusted::reading());
        trusted::open_file(look, || Ok(open()?.into_std()))
    }

    /// Asks the system what stands there, without opening it.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, and [`WrongFolder`](crate::WrongFolder) when the trusted folder is
    /// not in its place.
    pub fn about(&self) -> io::Result<About> {
        match &self.trusted {
            Some(trusted) => {
                let found = trusted.enter()?.metadata(within(&self.relative))?;
                Ok((&found).into())
            }
            None => Ok((&self.absolute.metadata()?).into()),
        }
    }

    /// Returns the names in this folder of the project.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::about`].
    pub fn names(&self) -> io::Result<Vec<OsString>> {
        if let Some(trusted) = &self.trusted {
            let folder = trusted.enter()?;
            let entries = folder.read_dir(within(&self.relative))?;
            return Ok(entries.flatten().map(|entry| entry.file_name()).collect());
        }
        let entries = self.absolute.read_dir()?;
        Ok(entries.flatten().map(|entry| entry.file_name()).collect())
    }

    /// Opens the trusted folder for a save in it. Returns nothing when the project has no mark.
    ///
    /// On Windows nobody can move the folder while this is open, so keep it for one save only.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::about`].
    pub fn enter_to_write(&self) -> io::Result<Option<Dir>> {
        let trusted = self.trusted.as_ref();
        trusted.map(|trusted| trusted.enter()).transpose()
    }

    /// Returns the path from the project folder, as this system writes it.
    ///
    /// Windows uses `\` between the names, so this is not for files that people share.
    #[must_use]
    pub fn relative(&self) -> &Path {
        &self.relative
    }
}

/// The folder itself has an empty path, which no system takes.
fn within(relative: &Path) -> &Path {
    if relative.as_os_str().is_empty() {
        Path::new(".")
    } else {
        relative
    }
}

enum Link {
    Dangling,
    System(io::Error),
}

/// Resolves the part of a path that exists, and puts the rest behind it.
fn resolve_links(path: &Path) -> Result<PathBuf, Link> {
    let mut existing = path.to_owned();
    let mut rest: Vec<OsString> = Vec::new();
    loop {
        match existing.canonicalize() {
            Ok(mut resolved) => {
                resolved.extend(rest.iter().rev());
                return Ok(resolved);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // A link to nothing exists itself. Writing through it could land anywhere.
                if existing.symlink_metadata().is_ok() {
                    return Err(Link::Dangling);
                }
                let Some(name) = existing.file_name().map(ToOwned::to_owned) else {
                    return Err(Link::System(error));
                };
                rest.push(name);
                if !existing.pop() {
                    return Err(Link::System(error));
                }
            }
            Err(error) => return Err(Link::System(error)),
        }
    }
}
