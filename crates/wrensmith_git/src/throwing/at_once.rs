// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A guard against malware can hold up every move of a file, so thousands of them take minutes. Whole
//! folders move in one step, and the rest side by side.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// More threads than this do not make a disk faster.
const MOST_THREADS: usize = 8;

/// Does something with each item in several threads, and returns the results in the order of the items.
pub(super) fn side_by_side<I: Sync, R: Send>(items: &[I], act: impl Fn(&I) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    thread::scope(|scope| {
        for _ in 0..threads.min(MOST_THREADS).min(items.len()) {
            scope.spawn(|| {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(number) else {
                        return;
                    };
                    let result = act(item);
                    let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
                    done.push((number, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_by_key(|(number, _)| *number);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Returns the largest folders in which nothing is but files that go for good.
///
/// A folder to which one of the files in `coming` comes is none, because a terminal can be open in it and it
/// has rights of its own.
pub(super) fn whole_folders(
    top: &Path,
    going: &BTreeSet<&Path>,
    coming: &BTreeSet<&Path>,
) -> Vec<PathBuf> {
    let around = |paths: &BTreeSet<&Path>| -> BTreeSet<PathBuf> {
        let folders = paths.iter().flat_map(|path| path.ancestors().skip(1));
        folders.map(Path::to_owned).collect()
    };
    let mut look = Look {
        top,
        going,
        around: around(going),
        stays: around(coming),
        whole: Vec::new(),
    };
    let first = look.around.iter();
    let first = first.filter(|folder| folder.components().count() == 1);
    for folder in first.cloned().collect::<Vec<_>>() {
        if look.is_whole(&folder) {
            look.whole.push(folder);
        }
    }
    look.whole
}

struct Look<'a> {
    top: &'a Path,
    going: &'a BTreeSet<&'a Path>,
    /// The folders around files that go.
    around: BTreeSet<PathBuf>,
    /// The folders around files that come.
    stays: BTreeSet<PathBuf>,
    whole: Vec<PathBuf>,
}

impl Look<'_> {
    /// Looks through one folder. When it stays, those in it that are whole come into the list.
    fn is_whole(&mut self, folder: &Path) -> bool {
        let place = self.top.join(folder);
        let is_folder = place.symlink_metadata().is_ok_and(|place| place.is_dir());
        let Some(entries) = is_folder.then(|| place.read_dir().ok()).flatten() else {
            return false;
        };
        let (mut all, mut inside) = (!self.stays.contains(folder), Vec::new());
        for entry in entries {
            let Ok(entry) = entry else {
                all = false;
                continue;
            };
            let path = folder.join(entry.file_name());
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                all &= self.going.contains(path.as_path());
            } else if self.around.contains(&path) && self.is_whole(&path) {
                inside.push(path);
            } else {
                all = false;
            }
        }
        if !all {
            self.whole.append(&mut inside);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_has_its_result_in_order() {
        let items: Vec<usize> = (0..100).collect();
        assert_eq!(side_by_side(&items, |item| *item), items);
    }

    #[test]
    fn only_folders_without_anything_else_are_whole() -> std::io::Result<()> {
        let top = tempfile::tempdir()?;
        for file in [
            "a/1",
            "a/b/2",
            "c/3",
            "c/stays",
            "c/d/4",
            "e/.git/HEAD",
            "e/5",
        ] {
            let place = top.path().join(file);
            std::fs::create_dir_all(place.parent().unwrap_or(top.path()))?;
            std::fs::write(place, "")?;
        }
        let going = ["a/1", "a/b/2", "c/3", "c/d/4", "e/5", "f/7", "gone/6"].map(Path::new);
        let coming = ["f/8"].map(Path::new);
        let whole = whole_folders(top.path(), &going.into(), &coming.into());
        assert_eq!(whole, ["a", "c/d"].map(PathBuf::from));
        Ok(())
    }
}
