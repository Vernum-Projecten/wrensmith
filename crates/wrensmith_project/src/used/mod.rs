// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person added last, so that they find it again at once.

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use toml_edit::{Array, Item, value};

use crate::Folders;
use crate::document::{self, ChangeError, Changed};
use crate::kept::{self, FIRST, ListError};
use crate::save::{Access, ChangeLock, StillHeld};

const ADDED: &str = "added";

/// As many as a person sees without scrolling.
const MOST: usize = 8;

/// The things of a few projects stand in one file, and a window shows those of its own.
const MOST_THINGS: usize = 64;

/// The file `components.toml`, `things.toml` or `colours.toml` in the data folder. It is the same for every project.
///
/// Every call reads or writes it, so make them in a background task.
#[derive(Debug)]
pub struct UsedFile {
    path: PathBuf,
    lock: ChangeLock,
    most: usize,
}

impl UsedFile {
    /// Names the file with the components. This does not read it.
    #[must_use]
    pub fn components(folders: &Folders) -> Self {
        Self::new(folders, "components", MOST)
    }

    /// Names the file with the things that somebody put into a scene. This does not read it.
    #[must_use]
    pub fn things(folders: &Folders) -> Self {
        Self::new(folders, "things", MOST_THINGS)
    }

    /// Names the file with the colours that somebody chose, by their codes. This does not read it.
    #[must_use]
    pub fn colours(folders: &Folders) -> Self {
        Self::new(folders, "colours", MOST)
    }

    fn new(folders: &Folders, name: &str, most: usize) -> Self {
        Self {
            path: folders.data().join(format!("{name}.toml")),
            lock: ChangeLock::new(folders, name),
            most,
        }
    }

    /// Returns the whole names, the last one first. No file is none.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn read(&self) -> Result<Vec<String>, ListError> {
        let document = kept::read(&self.path, FIRST)?;
        Ok(document.map_or_else(Vec::new, |document| names(document.get(ADDED))))
    }

    /// Puts a name in front.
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
            all.truncate(self.most);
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
