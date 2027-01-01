// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::message::{NotAbsolute, PathInProject};

/// Said where the engine keeps the unsaved edits of scenes for a crash. The app keeps them itself now, so nobody
/// asks this, and an engine refuses it.
///
/// It goes with the next version of the protocol
/// ([issue 348](https://github.com/Vernum-Projecten/wrensmith/issues/348)).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct KeepWork {
    /// The folder, in the folder for data of the app.
    pub folder: WorkFolder,
}

/// Throws away the unsaved edits that a crash left of a scene, for a scene that ends the engine
/// each time it comes back. It works too when there are none.
///
/// A scene that is open stays as it is, and its unsaved edits are kept again from then on.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ForgetWork {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// The folder for unsaved edits, on its way to the engine. It is in the form of the system.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "OsString", into = "OsString")]
pub struct WorkFolder(PathBuf);

impl WorkFolder {
    /// Takes a folder.
    ///
    /// # Errors
    ///
    /// Returns an error when it is no complete path.
    pub fn new(folder: PathBuf) -> Result<Self, NotAbsolute> {
        if folder.is_absolute() {
            Ok(Self(folder))
        } else {
            Err(NotAbsolute)
        }
    }

    /// Returns the folder.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl TryFrom<OsString> for WorkFolder {
    type Error = NotAbsolute;

    fn try_from(folder: OsString) -> Result<Self, NotAbsolute> {
        Self::new(folder.into())
    }
}

impl From<WorkFolder> for OsString {
    fn from(folder: WorkFolder) -> Self {
        folder.0.into()
    }
}
