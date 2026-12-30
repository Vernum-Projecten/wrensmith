// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of a project on this computer, which stand in the folder of the user.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use toml_edit::Item;

use crate::document::{self, Found, formats};

/// The name in the file that says which project it belongs to.
pub(super) const PROJECT: &str = "project";

/// The most letters of the name of the project in the name of the file.
const LONGEST: usize = 40;

/// The bytes of the hash in the name of the file.
const HASH: usize = 8;

/// A settings file of a project on this computer.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ProjectFile {
    /// The file.
    pub file: PathBuf,
    /// The folder of the project, or nothing when the file does not say it.
    pub project: Option<PathBuf>,
    /// Whether that folder is there.
    pub folder: ProjectFolder,
}

/// Whether the folder of a project is there now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectFolder {
    /// It is there.
    Present,
    /// It is not there. It may have moved, or stand on a disk that is not connected, so ask
    /// before you remove anything.
    Gone,
    /// The system did not say.
    Unknown,
}

/// Returns the name of the file for a project, such as `my-game-0123456789abcdef.toml`.
///
/// The name is safe on every system. Two projects with the same name differ in the hash of
/// the full path. Files of users have these names, so the rule never changes.
///
/// `unreadable` has the exact name of a folder that no text can hold.
pub(crate) fn file_name(project: &str, unreadable: Option<&[u8]>) -> String {
    let folder = project
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    let mut name = String::new();
    for letter in folder.chars().take(LONGEST) {
        if letter.is_ascii_alphanumeric() || letter == '_' {
            name.push(letter.to_ascii_lowercase());
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = match name.trim_end_matches('-') {
        "" => "project",
        name => name,
    };
    let hash = Sha256::new()
        .chain_update(project)
        .chain_update(unreadable.unwrap_or_default())
        .finalize()
        .iter()
        .take(HASH)
        .fold(0_u64, |hash, byte| (hash << 8) | u64::from(*byte));
    format!("{name}-{hash:016x}.toml")
}

/// Lists the files in the folder, by name.
pub(super) fn list(folder: &Path) -> io::Result<Vec<ProjectFile>> {
    let entries = match folder.read_dir() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return document::nothing_is_there(folder).map(|()| Vec::new());
        }
        entries => entries?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let file = entry?.path();
        if is_settings_file(&file) {
            files.push(read(file));
        }
    }
    files.sort_by(|one, other| one.file.cmp(&other.file));
    Ok(files)
}

/// Whether it is a file of ours. A copy such as `game-1.broken-1.toml` has one dot more.
fn is_settings_file(file: &Path) -> bool {
    file.extension().is_some_and(|end| end == "toml")
        && file
            .file_stem()
            .is_some_and(|stem| !stem.as_encoded_bytes().contains(&b'.'))
}

fn read(file: PathBuf) -> ProjectFile {
    let project = match document::read(&file, formats::SETTINGS) {
        Found::Usable(usable) => usable
            .document
            .get(PROJECT)
            .and_then(Item::as_str)
            .map(PathBuf::from),
        // The settings themselves report what is wrong with the file.
        Found::Missing | Found::Broken { .. } | Found::Newer { .. } | Found::Unreadable(_) => None,
    };
    let folder = match project.as_ref().map(fs::metadata) {
        Some(Ok(found)) if found.is_dir() => ProjectFolder::Present,
        Some(Ok(_)) => ProjectFolder::Gone,
        Some(Err(error)) if error.kind() == io::ErrorKind::NotFound => ProjectFolder::Gone,
        Some(Err(_)) | None => ProjectFolder::Unknown,
    };
    ProjectFile {
        file,
        project,
        folder,
    }
}
