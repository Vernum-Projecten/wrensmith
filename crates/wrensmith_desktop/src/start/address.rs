// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use interprocess::local_socket::{GenericFilePath, Listener, ListenerOptions, Name, ToFsName as _};
use serde::{Deserialize, Serialize};
use wrensmith_project::{Access, Folders, SaveError, save};

/// The largest address file that is read.
const LARGEST: usize = 64 * 1024;

const VERSION: u32 = 1;

/// Where the first process listens. Only the user can read the file with it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct Address {
    version: u32,
    /// The path of the socket, or the name of the pipe.
    pub(super) name: String,
    pub(super) process: u32,
}

impl Address {
    /// Reads the address, or finds none that can be used.
    pub(super) fn read(folder: &Path) -> Option<Self> {
        // NOTE: our own design; the caller looks again until its time is over.
        let text = fs::read(file(folder)).ok()?;
        let address: Self = (text.len() <= LARGEST)
            .then(|| serde_json::from_slice(&text).ok())
            .flatten()?;
        (address.version == VERSION).then_some(address)
    }

    pub(super) fn save(name: String, folder: &Path) -> Result<Self, SaveError> {
        let address = Self {
            version: VERSION,
            name,
            process: std::process::id(),
        };
        let text = serde_json::to_vec(&address).map_err(|error| SaveError::Write {
            path: file(folder),
            source: error.into(),
        })?;
        save(&file(folder), &text, Access::OnlyUser)?;
        Ok(address)
    }

    /// Returns the name for the library.
    pub(super) fn socket(&self) -> io::Result<Name<'_>> {
        self.name.as_str().to_fs_name::<GenericFilePath>()
    }

    /// Removes the address, and the socket that a crash can leave behind.
    pub(super) fn remove(folder: &Path) {
        // NOTE: our own design; the next first process writes a new address with a new name,
        // so what stays behind is in nobody's way.
        if let Some(old) = Self::read(folder) {
            remove_socket(Path::new(&old.name));
        }
        drop(fs::remove_file(file(folder)));
    }
}

fn file(folder: &Path) -> PathBuf {
    folder.join("address.json")
}

/// Makes a name that nobody can guess, so nobody can wait at it before us.
fn random_name() -> io::Result<String> {
    Ok(format!("{:016x}", getrandom::u64()?))
}

/// Starts to listen, and returns the name for the address.
#[cfg(windows)]
pub(super) fn listen(_: &Path, folders: &Folders) -> io::Result<(Listener, String)> {
    use interprocess::os::windows::local_socket::ListenerOptionsExt as _;
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;
    use widestring::U16CString;

    let id = folders.build().app_id();
    let name = format!(r"\\.\pipe\{id}-{}{}", random_name()?, random_name()?);
    // NOTE: Microsoft, "Security Descriptor String Format"; the owner of the pipe has full
    // access, and nobody else has any. The usual rights let every user read.
    let only_owner = U16CString::from_str("D:P(A;;GA;;;OW)").map_err(io::Error::other)?;
    let listener = ListenerOptions::new()
        .name(name.as_str().to_fs_name::<GenericFilePath>()?)
        .security_descriptor(SecurityDescriptor::deserialize(&only_owner)?)
        .create_sync()?;
    Ok((listener, name))
}

/// Pipes of a process that is gone are gone too.
#[cfg(windows)]
fn remove_socket(_: &Path) {}

/// The start of the name of a folder that holds one socket.
#[cfg(unix)]
const SOCKET_FOLDER: &str = "wrensmith-";

/// Starts to listen, and returns the name for the address.
///
/// The path of a socket has room for about 100 bytes, so a long home folder needs another
/// place. The folder for temporary files comes last, because a system can clean it up.
#[cfg(unix)]
pub(super) fn listen(folder: &Path, folders: &Folders) -> io::Result<(Listener, String)> {
    let own_folder_in = |place: &Path| -> io::Result<PathBuf> {
        Ok(place.join(format!("{SOCKET_FOLDER}{}", random_name()?)))
    };
    let mut places = Vec::new();
    if let Some(runtime) = folders.runtime() {
        places.push(own_folder_in(runtime)?.join("s"));
    }
    places.push(folder.join("socket"));
    places.push(own_folder_in(folders.temporary())?.join("s"));
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for place in places {
        match listen_at(&place) {
            Ok(listener) => return Ok(listener),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Listens in a folder that only the user can open. The rights of the folder protect the
/// socket, because macOS cannot set those of a socket before it can be used.
#[cfg(unix)]
fn listen_at(path: &Path) -> io::Result<(Listener, String)> {
    use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};

    let folder = path.parent().ok_or(io::ErrorKind::InvalidFilename)?;
    let text = path.to_str().ok_or(io::ErrorKind::InvalidFilename)?;
    // The parent has to be there: it belongs to the system or was made before.
    let made = match fs::DirBuilder::new().mode(0o700).create(folder) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => false,
        Err(error) => return Err(error),
    };
    // The caller has the lock, so a socket that is there belongs to nobody.
    remove_only_socket(path);
    let result = fs::set_permissions(folder, fs::Permissions::from_mode(0o700))
        .and_then(|()| text.to_fs_name::<GenericFilePath>())
        .and_then(|name| ListenerOptions::new().name(name).create_sync());
    match result {
        Ok(listener) => Ok((listener, text.to_owned())),
        Err(error) => {
            if made {
                drop(fs::remove_dir(folder));
            }
            Err(error)
        }
    }
}

/// Removes a socket and the folder that was made for it, and never anything else.
#[cfg(unix)]
fn remove_socket(socket: &Path) {
    remove_only_socket(socket);
    let folder = socket.parent().filter(|folder| {
        folder.file_name().is_some_and(|name| {
            name.as_encoded_bytes()
                .starts_with(SOCKET_FOLDER.as_bytes())
        })
    });
    if let Some(folder) = folder {
        // This only works on an empty folder.
        drop(fs::remove_dir(folder));
    }
}

#[cfg(unix)]
fn remove_only_socket(socket: &Path) {
    use std::os::unix::fs::FileTypeExt as _;

    let found = fs::symlink_metadata(socket);
    if found.is_ok_and(|found| found.file_type().is_socket()) {
        drop(fs::remove_file(socket));
    }
}
