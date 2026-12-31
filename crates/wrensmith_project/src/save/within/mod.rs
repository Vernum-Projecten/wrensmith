// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A save in the folder that the user trusted, also when another one takes its place meanwhile.
//!
//! It does what [`save_if`] does, from an open folder. A path would be looked up anew for each step.

#[cfg(test)]
mod tests;

use std::fs::File;
use std::io;
use std::path::Path;
use std::thread;

use cap_std::fs::{OpenOptions, Permissions};
use wrensmith_place::{OpenFolder, ProjectPath};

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
    last_look: impl FnMut() -> Result<bool, E>,
) -> Result<Saving, E> {
    save_with(place, contents, access, last_look, |what| match what {
        Flush::File(file) => flush::flush(file),
        #[cfg(unix)]
        Flush::Folder(folder) => flush::folder(folder),
    })
}

/// What a save brings to the disk.
enum Flush<'a> {
    /// The new file, before it gets its name.
    File(&'a File),
    /// The folder with the new name in it. Windows has no way to do that.
    #[cfg(unix)]
    Folder(&'a File),
}

fn save_with<E: From<SaveError>>(
    place: &ProjectPath,
    contents: &[u8],
    access: Access,
    mut last_look: impl FnMut() -> Result<bool, E>,
    mut flush: impl FnMut(Flush<'_>) -> io::Result<()>,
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
    let around = place.relative().parent().unwrap_or(Path::new(""));
    let folder = project
        .make_folder(around)
        .map_err(|source| SaveError::Folder {
            folder: path.parent().unwrap_or(path).to_owned(),
            source,
        })?;
    let existing = existing_permissions(&folder, name, path)?;
    let write_error = |source| SaveError::Write {
        path: path.to_owned(),
        source,
    };
    let temporary = write_beside(
        &folder,
        name,
        contents,
        existing.as_ref(),
        access,
        &mut flush,
    )
    .map_err(write_error)?;
    let temporary = Path::new(&temporary);
    let rename = || folder.rename(temporary, name);
    let saving = look_and_try(is_held, thread::sleep, &mut last_look, rename);
    if !matches!(saving, Ok(Ok(Saving::Saved))) {
        // NOTE: our own design; what stays takes room, and a later save removes it.
        drop(folder.remove_file(temporary));
    }
    let replace_error = |source| SaveError::Replace {
        path: path.to_owned(),
        source,
    };
    let saving = saving?.map_err(replace_error)?;
    #[cfg(unix)]
    if saving == Saving::Saved {
        is_in_its_place(place, around, &folder).map_err(replace_error)?;
        let folder = folder.to_flush();
        flush::told(folder.and_then(|folder| flush(Flush::Folder(&folder))));
    }
    Ok(saving)
}

/// Fails when somebody moved the folder of the file during the save, so that the new file went with it.
///
/// Windows moves no folder that is open.
#[cfg(unix)]
fn is_in_its_place(place: &ProjectPath, around: &Path, folder: &OpenFolder) -> io::Result<()> {
    // The save is over when the whole project moved in this moment, so only a folder in it counts.
    let Ok(Some(project)) = place.enter_to_write() else {
        return Ok(());
    };
    if project.open_folder(around)?.is_the_same_as(folder)? {
        Ok(())
    } else {
        Err(io::ErrorKind::NotFound.into())
    }
}

/// Returns the permissions to keep, or nothing for a new file.
fn existing_permissions(
    folder: &OpenFolder,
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
    folder: &OpenFolder,
    name: &Path,
    contents: &[u8],
    existing: Option<&Permissions>,
    access: Access,
    flush: &mut impl FnMut(Flush<'_>) -> io::Result<()>,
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
        // Six signs, because a system limits the length of a name.
        let number = getrandom::u32().map_err(io::Error::from)? >> 8;
        let temporary = format!("{prefix}{number:06x}{TEMPORARY}");
        match folder.open_with(Path::new(&temporary), &options) {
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
        flush(Flush::File(&file.try_clone()?.into_std()))
    };
    let written = write();
    if written.is_ok() {
        remove_left_behind(folder, &prefix, &file);
    }
    // Windows may refuse to rename an open file.
    drop(file);
    if let Err(error) = written {
        drop(folder.remove_file(Path::new(&temporary)));
        return Err(error);
    }
    Ok(temporary)
}

/// Removes what a crash during an earlier save of the same file left.
fn remove_left_behind(folder: &OpenFolder, prefix: &str, fresh: &cap_std::fs::File) {
    let modified = |found: io::Result<cap_std::fs::Metadata>| found.and_then(|it| it.modified());
    // NOTE: our own design; what stays does no harm, so a failure is no reason to stop the save.
    let (Ok(now), Ok(names)) = (modified(fresh.metadata()), folder.names()) else {
        return;
    };
    for name in names {
        let bytes = name.as_encoded_bytes();
        let is_ours = bytes.starts_with(prefix.as_bytes()) && bytes.ends_with(TEMPORARY.as_bytes());
        let name = Path::new(&name);
        let is_old = is_ours
            && modified(folder.symlink_metadata(name))
                .is_ok_and(|then| now.duration_since(then).is_ok_and(|age| age > LEFT_BEHIND));
        if is_old {
            drop(folder.remove_file(name));
        }
    }
}
