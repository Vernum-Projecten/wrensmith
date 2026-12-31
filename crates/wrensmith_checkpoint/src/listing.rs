// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::contents::{Adding, Contents, Hash};
use crate::rights::Rights;
use crate::written::Written;
use crate::{StoreError, Work};

/// What stands at one place of a checkpoint.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Entry {
    File {
        hash: Hash,
        size: u64,
        rights: Option<Rights>,
    },
    Link {
        target: Written,
        to_folder: bool,
    },
    /// A folder has an entry of its own, so an empty one comes back too.
    Folder {
        rights: Option<Rights>,
    },
}

impl Entry {
    pub(crate) fn is_folder(&self) -> bool {
        matches!(self, Self::Folder { .. })
    }
}

/// One line in the list of a folder.
#[derive(Debug, Deserialize, Serialize)]
struct Item {
    name: Written,
    #[serde(flatten)]
    what: What,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum What {
    File {
        hash: Hash,
        size: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rights: Option<Rights>,
    },
    Link {
        target: Written,
        to_folder: bool,
    },
    Folder {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rights: Option<Rights>,
        /// The content with the list of that folder.
        list: Hash,
    },
}

/// Writes a list for each folder, and returns the one of the first folder.
///
/// A folder in which nothing changed has the same list as before, so it takes no room again.
pub(crate) fn write(
    entries: &BTreeMap<PathBuf, Entry>,
    adding: &mut Adding<'_>,
    work: &Work<'_>,
) -> Result<Hash, StoreError> {
    let mut lists: BTreeMap<PathBuf, Vec<Item>> = BTreeMap::new();
    lists.insert(PathBuf::new(), Vec::new());
    for (path, entry) in entries {
        let what = match entry.clone() {
            Entry::File { hash, size, rights } => What::File { hash, size, rights },
            Entry::Link { target, to_folder } => What::Link { target, to_folder },
            Entry::Folder { .. } => {
                lists.entry(path.clone()).or_default();
                continue;
            }
        };
        add(&mut lists, path, what);
    }
    // What lies deepest comes first, because the list above it names it.
    while let Some((folder, mut items)) = lists.pop_last() {
        items.sort_by_key(|item| item.name.name());
        let bytes = serde_json::to_vec(&items)
            .map_err(|error| StoreError::at(Path::new("list"), std::io::Error::other(error)))?;
        let list = Hash::of(&bytes);
        adding.add(list, &bytes, work)?;
        if folder.as_os_str().is_empty() {
            return Ok(list);
        }
        let rights = match entries.get(&folder) {
            Some(Entry::Folder { rights }) => *rights,
            _ => None,
        };
        add(&mut lists, &folder, What::Folder { rights, list });
    }
    Err(StoreError::Damaged(PathBuf::from("list")))
}

fn add(lists: &mut BTreeMap<PathBuf, Vec<Item>>, path: &Path, what: What) {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let item = Item {
        name: name.into(),
        what,
    };
    lists.entry(folder.to_owned()).or_default().push(item);
}

/// The lists of a checkpoint, as far as they can be read.
#[derive(Debug, Default)]
pub(crate) struct Listed {
    pub(crate) entries: BTreeMap<PathBuf, Entry>,
    /// The folders whose list is damaged, so nobody knows what was in them.
    pub(crate) damaged: BTreeSet<PathBuf>,
}

/// Reads the lists of a checkpoint back. Without the first one there is nothing to go on with.
pub(crate) fn read(list: Hash, contents: &Contents) -> Result<Listed, StoreError> {
    let mut listed = Listed::default();
    let mut waiting = vec![(PathBuf::new(), list)];
    while let Some((folder, list)) = waiting.pop() {
        let items = match items(list, contents) {
            Err(StoreError::Damaged(_)) if !folder.as_os_str().is_empty() => {
                listed.damaged.insert(folder);
                continue;
            }
            items => items?,
        };
        for (name, what) in items {
            let path = folder.join(name);
            let entry = match what {
                What::File { hash, size, rights } => Entry::File { hash, size, rights },
                What::Link { target, to_folder } => Entry::Link { target, to_folder },
                What::Folder { rights, list } => {
                    waiting.push((path.clone(), list));
                    Entry::Folder { rights }
                }
            };
            listed.entries.insert(path, entry);
        }
    }
    Ok(listed)
}

/// Looks which checkpoints the store still has as a whole.
///
/// Most lists are the same in every checkpoint, so each one is read once.
#[derive(Debug, Default)]
pub(crate) struct Looks {
    lists: BTreeMap<Hash, Look>,
    /// Every content that the checkpoints need, with its lists.
    pub(crate) needed: BTreeSet<Hash>,
}

/// What a list says about its own folder.
#[derive(Debug, Default)]
struct Look {
    is_whole: bool,
    folders: Vec<Hash>,
}

impl Looks {
    /// Says whether every content of a checkpoint is there with its size. It reads only the lists.
    pub(crate) fn is_whole(
        &mut self,
        list: Hash,
        contents: &Contents,
        work: &Work<'_>,
    ) -> Result<bool, StoreError> {
        let mut is_whole = true;
        let mut met = BTreeSet::new();
        let mut waiting = vec![list];
        while let Some(list) = waiting.pop() {
            if !met.insert(list) {
                continue;
            }
            if !self.lists.contains_key(&list) {
                work.check()?;
                let look = self.look(list, contents)?;
                self.lists.insert(list, look);
            }
            if let Some(look) = self.lists.get(&list) {
                is_whole &= look.is_whole;
                waiting.extend(&look.folders);
            }
        }
        Ok(is_whole)
    }

    fn look(&mut self, list: Hash, contents: &Contents) -> Result<Look, StoreError> {
        self.needed.insert(list);
        let items = match items(list, contents) {
            Ok(items) => items,
            Err(StoreError::Stopped) => return Err(StoreError::Stopped),
            // Nobody can use one that the system does not let us read.
            Err(_) => return Ok(Look::default()),
        };
        let mut look = Look {
            is_whole: true,
            folders: Vec::new(),
        };
        for (_, what) in items {
            match what {
                What::File { hash, size, .. } => {
                    look.is_whole &= contents.size(hash) == Some(size);
                    self.needed.insert(hash);
                }
                What::Link { .. } => {}
                What::Folder { list, .. } => look.folders.push(list),
            }
        }
        Ok(look)
    }
}

/// Adds every content that a checkpoint needs, with its lists.
pub(crate) fn needed(
    list: Hash,
    contents: &Contents,
    needed: &mut BTreeSet<Hash>,
) -> Result<(), StoreError> {
    let mut waiting = vec![list];
    while let Some(list) = waiting.pop() {
        // Most lists are the same in every checkpoint.
        if !needed.insert(list) {
            continue;
        }
        for (_, what) in items(list, contents)? {
            match what {
                What::File { hash, .. } => {
                    needed.insert(hash);
                }
                What::Link { .. } => {}
                What::Folder { list, .. } => waiting.push(list),
            }
        }
    }
    Ok(())
}

fn items(list: Hash, contents: &Contents) -> Result<Vec<(std::ffi::OsString, What)>, StoreError> {
    let damaged = || StoreError::Damaged(contents.place(list));
    let items: Vec<Item> =
        serde_json::from_slice(&contents.bytes(list)?).map_err(|_broken| damaged())?;
    let named = items.into_iter().map(|item| {
        let name = item.name.name().filter(|name| is_one_name(name));
        Ok((name.ok_or_else(damaged)?, item.what))
    });
    named.collect()
}

/// Says whether a name is one, and not a way to another folder.
fn is_one_name(name: &std::ffi::OsStr) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(part)) if part == name) && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody with the rights of the user can change the store. A name in it stays one name.
    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    fn a_name_that_leads_elsewhere_is_damage() -> Result<(), Box<dyn std::error::Error>> {
        let store = tempfile::tempdir()?;
        let work = Work::new(&|_| {}, &|| true);
        for name in ["../a", "/a", "a/b", "..", ".", "", "a"] {
            let mut contents = Contents::open(store.path())?;
            let item = Item {
                name: std::ffi::OsStr::new(name).into(),
                what: What::Link {
                    target: std::ffi::OsStr::new("a").into(),
                    to_folder: false,
                },
            };
            let bytes = serde_json::to_vec(&[item])?;
            let list = Hash::of(&bytes);
            let mut adding = contents.adding();
            adding.add(list, &bytes, &work)?;
            adding.finish()?;
            let read = read(list, &contents);
            assert_eq!(read.is_ok(), name == "a", "{name}: {read:?}");
        }
        Ok(())
    }
}
