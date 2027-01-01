// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{DirEntry, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

use crate::Foreign;
use wrensmith_place::leads_to_another_computer;
use wrensmith_place::{PathError, ProjectRoot};

/// No file that a person writes comes near this.
pub(crate) const WRITTEN: u64 = 1024 * 1024;

/// A lock file has a few hundred bytes for each package.
pub(super) const LOCK: u64 = 16 * 1024 * 1024;

/// A file that could not be used, and why.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileProblem {
    /// The file, from the folder of the project, or the full path when it lies outside.
    pub file: Foreign<PathBuf>,
    /// What is wrong with it.
    pub kind: FileProblemKind,
}

/// What is wrong with a file.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum FileProblemKind {
    /// It is not there, and another file says that it is.
    #[error("it does not exist")]
    Missing,
    /// It is a link that leads out of the project, or to nothing. It was not followed.
    #[error("it leads out of the project")]
    Outside,
    /// It is a folder, a pipe or a device.
    #[error("it is not a file")]
    NotAFile,
    /// It is far larger than such a file can be.
    #[error("it is too large")]
    TooLarge,
    /// There was too much to look at before it, so nobody read it.
    #[error("there is too much to look at")]
    NotReached,
    /// It holds something else than text in UTF-8.
    #[error("it is not a text file in UTF-8")]
    NotText,
    /// The text breaks the rules of its format.
    #[error("line {line}: {message}")]
    Syntax {
        /// The line of the mistake, counted from 1.
        line: usize,
        /// What the library for the format says, in English.
        message: Foreign<String>,
    },
    /// The system does not let us read it. It is [`ResourceBusy`](io::ErrorKind::ResourceBusy) while another
    /// program on Windows, such as a virus scanner, has it open for itself.
    #[error("the system says: {0}")]
    Unreadable(io::ErrorKind),
}

/// Reads a text file of a project, or finds none.
pub(crate) fn text(
    root: &ProjectRoot,
    file: &Path,
    limit: u64,
) -> Result<Option<String>, FileProblemKind> {
    let path = root.resolve(file).map_err(|error| match error {
        PathError::Lookup { source, .. } if source.kind() == io::ErrorKind::NotADirectory => {
            FileProblemKind::Missing
        }
        PathError::Lookup { source, .. } | PathError::Root { source, .. } => {
            FileProblemKind::Unreadable(source.kind())
        }
        _ => FileProblemKind::Outside,
    });
    match path {
        Ok(path) => text_at(path.absolute(), limit),
        // A file stands where the folder would be, so there is no such file.
        Err(FileProblemKind::Missing) => Ok(None),
        Err(problem) => Err(problem),
    }
}

/// Reads a text file that lies in a folder above the project, or finds none.
///
/// `above` is that folder. Links are followed, but not to another computer.
pub(crate) fn text_above(
    above: &Path,
    file: &Path,
    limit: u64,
) -> Result<Option<String>, FileProblemKind> {
    if leads_to_another_computer(above, file) {
        return Err(FileProblemKind::Outside);
    }
    text_at(file, limit)
}

/// Reads a file whose first signs count too, as [`text`] or [`text_above`] would.
///
/// `above` is the folder that holds it when it lies outside the project.
pub(crate) fn exact(
    root: &ProjectRoot,
    above: &Path,
    file: &Path,
    limit: u64,
) -> Result<Option<String>, FileProblemKind> {
    if file.starts_with(root.folder()) {
        let path = root.resolve(file);
        let path = path.map_err(|_problem| FileProblemKind::Outside)?;
        exact_at(path.absolute(), limit)
    } else if leads_to_another_computer(above, file) {
        Err(FileProblemKind::Outside)
    } else {
        exact_at(file, limit)
    }
}

/// Says whether an entry of a folder in the project is a folder, also through a link.
///
/// A link that leaves the project counts as one, so whoever reads in it notices that.
pub(crate) fn is_folder(root: &ProjectRoot, entry: &DirEntry) -> bool {
    match entry.file_type() {
        Ok(kind) if kind.is_symlink() => root
            .resolve(entry.path())
            .map_or(true, |path| path.absolute().is_dir()),
        Ok(kind) => kind.is_dir(),
        Err(_gone) => false,
    }
}

/// Reads a text file at a path that has been checked, or finds none.
fn text_at(path: &Path, limit: u64) -> Result<Option<String>, FileProblemKind> {
    let mut text = exact_at(path, limit)?;
    // Some editors on Windows put a mark at the start.
    if let Some(text) = &mut text
        && text.starts_with('\u{feff}')
    {
        text.remove(0);
    }
    Ok(text)
}

fn exact_at(path: &Path, limit: u64) -> Result<Option<String>, FileProblemKind> {
    let bytes = bytes_at(path, limit)?;
    let text = bytes.map(String::from_utf8).transpose();
    text.map_err(|_not_text| FileProblemKind::NotText)
}

/// Reads any file outside the project as [`text_above`] would, such as a program.
pub(crate) fn bytes_above(
    above: &Path,
    file: &Path,
    limit: u64,
) -> Result<Option<Vec<u8>>, FileProblemKind> {
    if leads_to_another_computer(above, file) {
        return Err(FileProblemKind::Outside);
    }
    bytes_at(file, limit)
}

fn bytes_at(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, FileProblemKind> {
    let unreadable = |error: io::Error| {
        // NOTE: Microsoft, System Error Codes; 32 is a sharing violation and 33 a lock violation. Rust has no
        // word for them.
        let is_in_use = cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33));
        let kind = if is_in_use {
            io::ErrorKind::ResourceBusy
        } else {
            error.kind()
        };
        FileProblemKind::Unreadable(kind)
    };
    match path.metadata() {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(unreadable(error)),
        // Opening a pipe or a device could wait for ever.
        Ok(found) if !found.is_file() => return Err(FileProblemKind::NotAFile),
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if u64::try_from(bytes.len()).map_or(true, |length| length > limit) {
        return Err(FileProblemKind::TooLarge);
    }
    Ok(Some(bytes))
}

/// Reads a TOML file of a project, or finds none.
pub(crate) fn toml(
    root: &ProjectRoot,
    file: &Path,
    limit: u64,
) -> Result<Option<DocumentMut>, FileProblemKind> {
    text(root, file, limit)?
        .map(|text| parse(&text))
        .transpose()
}

/// Reads the text of a TOML file.
pub(crate) fn parse(text: &str) -> Result<DocumentMut, FileProblemKind> {
    text.parse::<DocumentMut>().map_err(|error| {
        let start = error.span().map_or(0, |span| span.start);
        let before = text.bytes().take(start);
        FileProblemKind::Syntax {
            line: before
                .filter(|byte| *byte == b'\n')
                .count()
                .saturating_add(1),
            message: error.message().into(),
        }
    })
}

/// Takes `.` and `..` out of a path that a file in `folder` names.
///
/// Both are seen from the folder of the project. Returns nothing when the path leaves it.
pub(crate) fn inside(folder: &Path, named: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let mut path = folder.to_owned();
    for part in named.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => path.push(name),
            Component::ParentDir => {
                if !path.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path)
}
