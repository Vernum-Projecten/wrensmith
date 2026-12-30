// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A save in the folder that the user trusted, also when another one takes its place meanwhile.
//!
//! It does what [`save_if`] does, from an open folder. A path would be looked up anew for each step.

use std::io;
use std::path::Path;
use std::thread;

use cap_std::fs::{Dir, OpenOptions, Permissions};
use wrensmith_place::ProjectPath;

use super::{
    Access, LEFT_BEHIND, SaveError, Saving, TEMPORARY, flush, is_held, look_and_try, save_if,
};

/// Saves a file of a project as [`save_if`] does.
///
/// With the mark of a trusted folder, the new file and the swap both happen in that folder. When another
/// one stands in its place at the start, nothing is written.
///
/// # Errors
///
/// Returns an error like [`save_if`]. An error or `false` leaves the old file.
pub fn save_in_project<E: From<SaveError>>(
    place: &ProjectPath,
    contents: &[u8],
    access: Access,
    mut last_look: impl FnMut() -> Result<bool, E>,
) -> Result<Saving, E> {
    let path = place.absolute();
    let lookup = |source| SaveError::Lookup {
        path: path.to_owned(),
        source,
    };
    let Some(project) = place.enter_to_write().map_err(lookup)? else {
        return save_if(path, contents, access, last_look);
    };
    let name = place.relative().file_name();
    let name = Path::new(name.ok_or_else(|| lookup(io::ErrorKind::InvalidFilename.into()))?);
    let folder = open_folder(&project, place.relative()).map_err(|source| SaveError::Folder {
        folder: path.parent().unwrap_or(path).to_owned(),
        source,
    })?;
    let existing = existing_permissions(&folder, name, path)?;
    let write_error = |source| SaveError::Write {
        path: path.to_owned(),
        source,
    };
    let temporary =
        write_beside(&folder, name, contents, existing.as_ref(), access).map_err(write_error)?;
    let rename = || folder.rename(&temporary, &folder, name);
    let saving = look_and_try(is_held, thread::sleep, &mut last_look, rename);
    if !matches!(saving, Ok(Ok(Saving::Saved))) {
        // NOTE: our own design; what stays takes room, and a later save removes it.
        drop(folder.remove_file(&temporary));
    }
    let saving = saving?.map_err(|source| SaveError::Replace {
        path: path.to_owned(),
        source,
    })?;
    if saving == Saving::Saved && cfg!(unix) {
        // NOTE: Linux, fsync(2); the file is saved already and some file systems refuse this.
        drop(folder.into_std_file().sync_all());
    }
    Ok(saving)
}

/// Opens the folder of a file, and makes it when it is missing.
fn open_folder(project: &Dir, file: &Path) -> io::Result<Dir> {
    match file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        Some(parent) => {
            project.create_dir_all(parent)?;
            project.open_dir(parent)
        }
        None => project.open_dir("."),
    }
}

/// Returns the permissions to keep, or nothing for a new file.
fn existing_permissions(
    folder: &Dir,
    name: &Path,
    path: &Path,
) -> Result<Option<Permissions>, SaveError> {
    let lookup = |source| SaveError::Lookup {
        path: path.to_owned(),
        source,
    };
    // The path had no link, so one that stands here now is new. A save would put a file in its place.
    match folder.symlink_metadata(name) {
        Ok(found) if found.is_dir() => Err(lookup(io::ErrorKind::IsADirectory.into())),
        Ok(found) if !found.is_file() => Err(lookup(io::ErrorKind::InvalidInput.into())),
        Ok(found) if found.permissions().readonly() => Err(SaveError::ReadOnly(path.to_owned())),
        Ok(found) => Ok(Some(found.permissions())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(lookup(source)),
    }
}

/// Writes the whole new file beside the old one, and returns its name.
fn write_beside(
    folder: &Dir,
    name: &Path,
    contents: &[u8],
    existing: Option<&Permissions>,
    access: Access,
) -> io::Result<String> {
    let prefix = format!(".{}.", name.display());
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    cap_std::fs::OpenOptionsExt::mode(
        &mut options,
        match access {
            Access::OnlyUser => 0o600,
            Access::LikeOtherFiles => 0o666,
        },
    );
    #[cfg(not(unix))]
    let _: Access = access;
    let (temporary, mut file) = loop {
        let number = getrandom::u64().map_err(io::Error::from)?;
        let temporary = format!("{prefix}{number:016x}{TEMPORARY}");
        match folder.open_with(&temporary, &options) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };
    let mut write = || {
        io::Write::write_all(&mut file, contents)?;
        // On Windows only the read-only mark could be copied, and such a file was refused.
        if let Some(permissions) = existing.filter(|_| cfg!(unix)) {
            file.set_permissions(permissions.clone())?;
        }
        flush::flush(&file.try_clone()?.into_std())
    };
    let written = write();
    if written.is_ok() {
        remove_left_behind(folder, &prefix, &file);
    }
    // Windows may refuse to rename an open file.
    drop(file);
    if let Err(error) = written {
        drop(folder.remove_file(&temporary));
        return Err(error);
    }
    Ok(temporary)
}

/// Removes what a crash during an earlier save of the same file left.
fn remove_left_behind(folder: &Dir, prefix: &str, fresh: &cap_std::fs::File) {
    let modified = |found: io::Result<cap_std::fs::Metadata>| found.and_then(|it| it.modified());
    // NOTE: our own design; what stays does no harm, so a failure is no reason to stop the save.
    let (Ok(now), Ok(entries)) = (modified(fresh.metadata()), folder.entries()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let bytes = name.as_encoded_bytes();
        let is_ours = bytes.starts_with(prefix.as_bytes()) && bytes.ends_with(TEMPORARY.as_bytes());
        let is_old = modified(entry.metadata())
            .is_ok_and(|then| now.duration_since(then).is_ok_and(|age| age > LEFT_BEHIND));
        if is_ours && is_old {
            drop(folder.remove_file(&name));
        }
    }
}
