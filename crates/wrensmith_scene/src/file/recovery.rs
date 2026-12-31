// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What brings an open scene back after a crash, with its list of undo.

use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use wrensmith_project::{Access, Folders, SaveError, save};

use super::kept::KeptScene;
use crate::history::OpenScene;

/// The first bytes of a file with recovery data.
const START: &[u8; 8] = b"wrscene\0";

/// The version of the form. Another form gets the next number.
const VERSION: u32 = 1;

/// The most bytes that are read. A full list of undo and the largest scene fit twice.
const LARGEST: u64 = 512 << 20;

/// The end of the names of these files.
const ENDING: &str = "recovery";

/// The end of the name of such a file that was damaged.
const DAMAGED: &str = "damaged";

/// How many damaged files of one scene are put aside.
const MOST_ASIDE: u32 = 1000;

/// The most letters that a file name takes from the scene.
const LONGEST_NAME: usize = 40;

/// An open scene as bytes, so that another thread can write it.
#[derive(Clone, Debug)]
pub struct Recovery {
    scene: String,
    bytes: Vec<u8>,
}

/// A scene that came back.
#[derive(Debug)]
pub struct Recovered {
    /// The scene, with its unsaved edits.
    pub scene: OpenScene,
    /// The file that it belongs to, as the app named it.
    pub file: String,
    /// Whether the steps of undo were damaged and are gone. The scene itself is whole.
    pub lost_steps: bool,
}

/// A reason why a scene does not come back.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RecoverError {
    /// The system does not give the file.
    #[error("{} cannot be read", .path.display())]
    System {
        /// The file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// A newer Wrensmith wrote it.
    #[error("the recovery data has version {0}, which is newer than this Wrensmith")]
    Newer(u32),
    /// It is damaged, or it is something else.
    #[error("the recovery data is damaged")]
    Damaged,
}

impl Recovery {
    /// Takes the scene as it is now.
    ///
    /// `file` is how the app names the file of the scene, such as its full path. It comes back
    /// with the scene.
    #[must_use]
    pub fn of(scene: &OpenScene, file: &str) -> Self {
        Self {
            scene: file.to_owned(),
            bytes: Self::pack(&KeptScene::of(scene, file)),
        }
    }

    pub(super) fn pack(kept: &KeptScene<'_>) -> Vec<u8> {
        // NOTE: `rmp_serde::to_vec`; writing plain data into memory has no way to fail, and an
        // empty answer reads as damaged.
        let data = rmp_serde::to_vec(kept).unwrap_or_default();
        let mut bytes = Vec::with_capacity(data.len().saturating_add(64));
        bytes.extend_from_slice(START);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&Sha256::digest(&data));
        bytes.extend_from_slice(&data);
        bytes
    }

    /// Returns the bytes for the file.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Returns the folder for these files in the data of the app.
    #[must_use]
    pub fn folder(folders: &Folders) -> PathBuf {
        folders.data().join("recovery")
    }

    /// Writes it to that folder, over the older one of the same scene.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be written. The older one is then whole.
    pub fn save(&self, folder: &Path) -> Result<(), SaveError> {
        save(&place(folder, &self.scene), &self.bytes, Access::OnlyUser)
    }

    /// Lists the files that a crash left. Call it before a scene is opened.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, unless there is no such folder yet.
    pub fn left_behind(folder: &Path) -> io::Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut files = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|ending| ending == ENDING) {
                files.push(path);
            }
        }
        files.sort();
        Ok(files)
    }

    /// Reads what a crash left of a scene, or nothing when there is nothing. `file` is the name that
    /// [`Recovery::of`] got.
    ///
    /// # Errors
    ///
    /// The same as for [`Recovery::read`].
    pub fn find(folder: &Path, file: &str) -> Result<Option<Recovered>, RecoverError> {
        match Self::read(&place(folder, file)) {
            Ok(found) if found.file == file => Ok(Some(found)),
            // Somebody put the data of another scene there.
            Ok(_) => Err(RecoverError::Damaged),
            Err(RecoverError::System { source, .. })
                if source.kind() == io::ErrorKind::NotFound =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Puts what a crash left of a scene aside, and returns its new place. It is for data that is
    /// damaged: somebody may still get something out of it, and it is no longer in the way.
    ///
    /// # Errors
    ///
    /// Returns what the system answered. The file is then where it was.
    pub fn put_aside(folder: &Path, file: &str) -> io::Result<PathBuf> {
        let old = place(folder, file);
        for number in 1..=MOST_ASIDE {
            let ending = match number {
                1 => DAMAGED.to_owned(),
                number => format!("{number}.{DAMAGED}"),
            };
            let new = old.with_extension(ending);
            // Only this app writes here, so nobody takes the name in between.
            if new.symlink_metadata().is_err() {
                return fs::rename(&old, &new).map(|()| new);
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Reads a scene from such a file.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, is damaged or comes from a newer version.
    pub fn read(path: &Path) -> Result<Recovered, RecoverError> {
        let system = |source| RecoverError::System {
            path: path.to_owned(),
            source,
        };
        if !path.metadata().map_err(system)?.is_file() {
            return Err(RecoverError::Damaged);
        }
        let mut bytes = Vec::new();
        let file = File::open(path).map_err(system)?;
        file.take(LARGEST).read_to_end(&mut bytes).map_err(system)?;
        Self::open(&bytes)
    }

    /// Opens a scene from its bytes.
    ///
    /// # Errors
    ///
    /// Returns an error when the bytes are damaged or come from a newer version.
    pub fn open(bytes: &[u8]) -> Result<Recovered, RecoverError> {
        use RecoverError::Damaged;
        let rest = bytes.strip_prefix(START).ok_or(Damaged)?;
        let (version, rest) = rest.split_first_chunk().ok_or(Damaged)?;
        let version = u32::from_le_bytes(*version);
        match version {
            VERSION => {}
            0 => return Err(Damaged),
            newer => return Err(RecoverError::Newer(newer)),
        }
        let (sum, data) = rest.split_first_chunk::<32>().ok_or(Damaged)?;
        if *Sha256::digest(data) != *sum {
            return Err(Damaged);
        }
        // NOTE: `rmp_serde::from_slice`; its answer names a place in these bytes, which helps
        // nobody.
        let kept: KeptScene<'_> = rmp_serde::from_slice(data).map_err(|_error| Damaged)?;
        let (mut scene, steps) = kept.open().map_err(|_damaged| Damaged)?;
        let has_steps = if let Some(steps) = steps {
            scene.take_steps(steps)
        } else {
            let text = scene.document().write();
            scene.lose_steps(&text);
            false
        };
        Ok(Recovered {
            scene,
            file: kept.file.into_owned(),
            lost_steps: !has_steps,
        })
    }

    /// Removes the file of a scene that was closed as it should.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, unless there was no such file.
    pub fn forget(folder: &Path, file: &str) -> io::Result<()> {
        match fs::remove_file(place(folder, file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Returns the place for a scene. A person can read whose it is, and the code keeps two scenes
/// with the same name apart.
fn place(folder: &Path, scene: &str) -> PathBuf {
    let name = scene.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.strip_suffix(".bsn").unwrap_or(name);
    let is_plain = |letter: &char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_');
    let name: String = name.chars().filter(is_plain).take(LONGEST_NAME).collect();
    let code = Sha256::digest(scene.as_bytes());
    let (code, _) = code.split_first_chunk().unwrap_or((&[0; 8], &[]));
    let code = u64::from_be_bytes(*code);
    folder.join(format!("{name}-{code:016x}.{ENDING}"))
}
