// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::StoreError;
use crate::contents::{Adding, Contents, Hash};
use crate::written::Written;

/// What stands at one place of a checkpoint.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Entry {
    File {
        hash: Hash,
        size: u64,
        executable: bool,
    },
    Link {
        target: Written,
        to_folder: bool,
    },
    /// A folder has an entry of its own, so an empty one comes back too.
    Folder,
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
        executable: bool,
    },
    Link {
        target: Written,
        to_folder: bool,
    },
    Folder {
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
) -> Result<Hash, StoreError> {
    let mut lists: BTreeMap<PathBuf, Vec<Item>> = BTreeMap::new();
    lists.insert(PathBuf::new(), Vec::new());
    for (path, entry) in entries {
        let what = match entry.clone() {
            Entry::File {
                hash,
                size,
                executable,
            } => What::File {
                hash,
                size,
                executable,
            },
            Entry::Link { target, to_folder } => What::Link { target, to_folder },
            Entry::Folder => {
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
        adding.add(list, &bytes)?;
        if folder.as_os_str().is_empty() {
            return Ok(list);
        }
        add(&mut lists, &folder, What::Folder { list });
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

/// Reads the lists of a checkpoint back.
pub(crate) fn read(
    list: Hash,
    contents: &Contents,
) -> Result<BTreeMap<PathBuf, Entry>, StoreError> {
    let mut entries = BTreeMap::new();
    let mut waiting = vec![(PathBuf::new(), list)];
    while let Some((folder, list)) = waiting.pop() {
        for (name, what) in items(list, contents)? {
            let path = folder.join(name);
            let entry = match what {
                What::File {
                    hash,
                    size,
                    executable,
                } => Entry::File {
                    hash,
                    size,
                    executable,
                },
                What::Link { target, to_folder } => Entry::Link { target, to_folder },
                What::Folder { list } => {
                    waiting.push((path.clone(), list));
                    Entry::Folder
                }
            };
            entries.insert(path, entry);
        }
    }
    Ok(entries)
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
                What::Folder { list } => waiting.push(list),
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
