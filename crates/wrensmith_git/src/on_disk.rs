// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use crate::names::RepoPath;

/// What stands where a file comes.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum OnDisk {
    Nothing,
    /// A file or a link there, or in the place of a folder above it.
    File(RepoPath),
    /// A folder with these files.
    Folder(Vec<RepoPath>),
}

impl OnDisk {
    /// Looks at the place of a file, and lists at most so many files of a folder.
    pub(crate) fn at(path: &RepoPath, top: &Path, most: usize) -> Self {
        let whole = &true_name(path.foreign().raw(), top);
        let mut above = PathBuf::new();
        for part in whole.components() {
            above.push(part);
            match top.join(&above).symlink_metadata() {
                Err(_missing) => return OnDisk::Nothing,
                Ok(file) if !file.is_dir() => {
                    let file = RepoPath::from_git(above.as_os_str().as_encoded_bytes());
                    return Self::File(file);
                }
                Ok(_) => {}
            }
        }
        let (mut files, mut folders) = (Vec::new(), vec![whole.clone()]);
        while let Some(folder) = folders.pop() {
            // NOTE: our own design; a folder that cannot be read counts as something in the way.
            let Ok(entries) = top.join(&folder).read_dir() else {
                files.push(RepoPath::from_git(folder.as_os_str().as_encoded_bytes()));
                continue;
            };
            for entry in entries.flatten() {
                if files.len() >= most {
                    return Self::Folder(files);
                }
                // Git writes `/` on every system.
                let mut name = folder.as_os_str().to_owned();
                name.push("/");
                name.push(entry.file_name());
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(name.into());
                } else {
                    files.push(RepoPath::from_git(name.as_encoded_bytes()));
                }
            }
        }
        Self::Folder(files)
    }

    /// Returns the files that would be gone when another one comes there.
    pub(crate) fn files(self) -> Vec<RepoPath> {
        match self {
            Self::Nothing => Vec::new(),
            Self::File(file) => vec![file],
            Self::Folder(files) => files,
        }
    }
}

/// Returns the name that a file has on the disk.
///
/// macOS and Windows take `rock.glb` for `Rock.glb`, and Git can know the file by another case.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn true_name(path: &Path, top: &Path) -> PathBuf {
    let find = || {
        let place = top.join(path);
        let whole = if place.symlink_metadata().ok()?.is_symlink() {
            place
                .parent()?
                .canonicalize()
                .ok()?
                .join(place.file_name()?)
        } else {
            place.canonicalize().ok()?
        };
        let found = whole.strip_prefix(top.canonicalize().ok()?).ok()?;
        let parts: Vec<_> = found.iter().collect();
        // Git writes `/` on every system.
        let found = PathBuf::from(parts.join(std::ffi::OsStr::new("/")));
        is_same_name(&found, path).then_some(found)
    };
    find().unwrap_or_else(|| path.to_owned())
}

/// Returns the name that a file has on the disk. Another case is another file here.
#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn true_name(path: &Path, _top: &Path) -> PathBuf {
    path.to_owned()
}

/// Says whether two names differ at most in upper and lower case.
pub(crate) fn is_same_name(one: &Path, other: &Path) -> bool {
    let small = |path: &Path| path.to_string_lossy().replace('\\', "/").to_lowercase();
    one == other || cfg!(any(target_os = "macos", windows)) && small(one) == small(other)
}
