// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The components that a person added last, so that they find them again at once.

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use toml_edit::{Array, Item, value};

use crate::document::{self, ChangeError, Changed};
use crate::folders::Folders;
use crate::kept::{self, FIRST, ListError};
use crate::save::{Access, ChangeLock, StillHeld};

const ADDED: &str = "added";

/// As many as a person sees without scrolling.
const MOST: usize = 8;

/// The file `components.toml` in the data folder. It is the same for every project.
///
/// Every call reads or writes it, so make them in a background task.
#[derive(Debug)]
pub struct UsedFile {
    path: PathBuf,
    lock: ChangeLock,
}

impl UsedFile {
    /// Names the file. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            path: folders.data().join("components.toml"),
            lock: ChangeLock::new(folders, "components"),
        }
    }

    /// Returns the whole names of the components, the last one first. No file is none.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn read(&self) -> Result<Vec<String>, ListError> {
        let document = kept::read(&self.path, FIRST)?;
        Ok(document.map_or_else(Vec::new, |document| names(document.get(ADDED))))
    }

    /// Puts a component in front.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn add(&self, name: &str) -> Result<Changed, ChangeError> {
        let held = self.lock.hold();
        let _held = held.map_err(|StillHeld| ChangeError::Busy(self.path.clone()))?;
        document::change(&self.path, FIRST, Access::OnlyUser, &|document| {
            let mut all = names(document.get(ADDED));
            all.retain(|known| known != name);
            all.insert(0, name.to_owned());
            all.truncate(MOST);
            document.insert(ADDED, value(all.iter().collect::<Array>()));
            Ok(())
        })
    }
}

fn names(list: Option<&Item>) -> Vec<String> {
    let list = list.and_then(Item::as_array).into_iter().flatten();
    list.filter_map(|name| Some(name.as_str()?.to_owned()))
        .collect()
}
