// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

/// The folder of a project, with every symbolic link in it resolved.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProjectRoot {
    folder: PathBuf,
    opened: PathBuf,
}

/// A place inside a project, which may not exist yet.
///
/// Only [`ProjectRoot::resolve`] makes one. The file system can change afterwards,
/// so resolve a path again when time has passed.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProjectPath {
    absolute: PathBuf,
    relative: PathBuf,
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
            })
        } else {
            Err(PathError::NotAFolder(asked.to_owned()))
        }
    }

    /// Returns the folder itself.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Returns the folder as a person writes it, to store it in a file.
    ///
    /// Windows puts `\\?\` before a path that it has resolved. A name that is no Unicode
    /// loses the parts that no text can hold.
    pub(crate) fn readable(&self) -> String {
        readable(&self.folder.to_string_lossy())
    }

    /// Returns the exact name when [`ProjectRoot::readable`] loses a part of it.
    pub(crate) fn unreadable(&self) -> Option<&[u8]> {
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
        let outside = || PathError::Outside(asked.to_owned());
        let inside = asked
            .strip_prefix(&self.folder)
            .or_else(|_| asked.strip_prefix(&self.opened))
            .unwrap_or(asked);
        let plain = plain_names(inside).ok_or_else(outside)?;
        let absolute = resolve_links(&self.folder.join(plain)).map_err(|error| match error {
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
            }),
            // NOTE: the error only repeats that the prefix differs.
            Err(_) => Err(outside()),
        }
    }
}

fn readable(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        None => path.to_owned(),
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        },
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

/// Whether the system also sees one name.
///
/// On Windows a path that starts with `\\?\` can hold `/` inside a name, and `:` names a
/// drive or a hidden stream of a file.
fn is_one_name(name: &OsStr) -> bool {
    !cfg!(windows) || !name.to_string_lossy().contains(['/', ':'])
}

impl ProjectPath {
    /// Returns the full path, for the file system.
    #[must_use]
    pub fn absolute(&self) -> &Path {
        &self.absolute
    }

    /// Returns the path from the project folder, as this system writes it.
    ///
    /// Windows uses `\` between the names, so this is not for files that people share.
    #[must_use]
    pub fn relative(&self) -> &Path {
        &self.relative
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

#[cfg(test)]
mod tests {
    use super::readable;

    #[test]
    fn a_path_is_stored_as_a_person_writes_it() {
        for (path, written) in [
            ("/home/ann/game", "/home/ann/game"),
            (r"\\?\C:\Users\ann\game", r"C:\Users\ann\game"),
            (r"\\?\UNC\server\share\game", r"\\server\share\game"),
        ] {
            assert_eq!(readable(path), written);
        }
    }
}
