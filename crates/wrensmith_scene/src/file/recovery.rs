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
const VERSION: u32 = 2;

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

/// What tells the recovery data of a scene from that of others.
///
/// Another project can have a scene at the same path later, and a project can move. So the identity of its folder and the
/// path inside it count. On a disk that says too little for that, only the full path does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SceneName {
    file: String,
    own: Option<InProject>,
}

/// Where a scene is in a project that is known for sure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InProject {
    /// The identity of the folder of the project, when no other folder can ever have the same one.
    pub project: String,
    /// The path of the scene inside that folder.
    pub path: String,
}

/// Whether recovery data belongs to the project that asks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Belongs {
    /// Its folder is the same one.
    Surely,
    /// The path is the same, and nobody knows whether the folder is.
    Perhaps,
}

/// An open scene as bytes, so that another thread can write it.
#[derive(Clone, Debug)]
pub struct Recovery {
    name: SceneName,
    bytes: Vec<u8>,
}

/// A scene that came back.
#[derive(Debug)]
pub struct Recovered {
    /// The scene, with its unsaved edits.
    pub scene: OpenScene,
    /// The file that it belongs to: its path inside the project when that is known for sure, and else its full path.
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

impl SceneName {
    /// Names a scene by the full path of its file, and by its place in its project when that is known for sure.
    #[must_use]
    pub fn new(file: impl Into<String>, own: Option<InProject>) -> Self {
        let file = file.into();
        Self { file, own }
    }

    /// Returns what the recovery data names the file of the scene.
    fn told(&self) -> &str {
        self.own.as_ref().map_or(&self.file, |own| &own.path)
    }

    /// Whether the recovery data goes along when the folder of the project moves.
    #[must_use]
    pub const fn goes_along(&self) -> bool {
        self.own.is_some()
    }

    /// Whether recovery data that names this file is about this scene.
    #[must_use]
    pub fn is(&self, file: &str) -> bool {
        // Data that was kept without a project has the full path, also after this scene claimed it.
        file == self.told() || file == self.file
    }

    /// Says whose a file with recovery data is. Returns nothing when it belongs to another scene or project.
    #[must_use]
    pub fn belongs(&self, recovery: &Path) -> Option<Belongs> {
        let name = recovery.file_name()?;
        if self.own.is_some() && name == self.file_name().as_str() {
            return Some(Belongs::Surely);
        }
        (name == self.without_project().file_name().as_str()).then_some(Belongs::Perhaps)
    }

    fn without_project(&self) -> Self {
        Self::new(self.file.as_str(), None)
    }

    /// Returns the name for the disk. A person can read which scene it is, and the code keeps two scenes with the same
    /// name apart.
    fn file_name(&self) -> String {
        let name = self.file.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = name.strip_suffix(".bsn").unwrap_or(name);
        let is_plain =
            |letter: &char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_');
        let name: String = name.chars().filter(is_plain).take(LONGEST_NAME).collect();
        let mut code = Sha256::new_with_prefix(self.told().as_bytes());
        if let Some(own) = &self.own {
            // No path has this sign.
            code.update(b"\0");
            code.update(own.project.as_bytes());
        }
        let code = code.finalize();
        let (code, _) = code.split_first_chunk().unwrap_or((&[0; 8], &[]));
        let code = u64::from_be_bytes(*code);
        format!("{name}-{code:016x}.{ENDING}")
    }

    fn place(&self, folder: &Path) -> PathBuf {
        folder.join(self.file_name())
    }
}

impl Recovery {
    /// Takes the scene as it is now. The name of its file comes back with it.
    #[must_use]
    pub fn of(scene: &OpenScene, name: &SceneName) -> Self {
        Self {
            name: name.clone(),
            bytes: Self::pack(&KeptScene::of(scene, name.told())),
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
        save(&self.name.place(folder), &self.bytes, Access::OnlyUser)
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

    /// Gives data to a scene that was kept without the identity of its project, when there is none of this project.
    /// From then on it has this name. Says whose the data of the scene is, or nothing when there is none.
    ///
    /// # Errors
    ///
    /// Returns what the system answered. Nothing changed then.
    pub fn claim(folder: &Path, name: &SceneName) -> io::Result<Option<Belongs>> {
        let own = name.place(folder);
        if own.try_exists()? {
            let is_sure = name.own.is_some();
            return Ok(Some(if is_sure {
                Belongs::Surely
            } else {
                Belongs::Perhaps
            }));
        }
        if name.own.is_none() {
            return Ok(None);
        }
        match fs::rename(name.without_project().place(folder), own) {
            Ok(()) => Ok(Some(Belongs::Perhaps)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Reads what a crash left of a scene, or nothing when there is nothing.
    ///
    /// # Errors
    ///
    /// The same as for [`Recovery::read`].
    pub fn find(folder: &Path, name: &SceneName) -> Result<Option<Recovered>, RecoverError> {
        match Self::read(&name.place(folder)) {
            Ok(found) if name.is(&found.file) => Ok(Some(found)),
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
    pub fn put_aside(folder: &Path, name: &SceneName) -> io::Result<PathBuf> {
        let old = name.place(folder);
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
            // Before 1.0.0 nothing reads an older form (ADR 0058). The desk puts the file aside and says so.
            ..VERSION => return Err(Damaged),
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
    pub fn forget(folder: &Path, name: &SceneName) -> io::Result<()> {
        match fs::remove_file(name.place(folder)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
