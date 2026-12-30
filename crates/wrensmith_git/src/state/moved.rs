// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;

use super::{Change, FileKind, InIndex, State};
use crate::index::PrivateIndex;
use crate::names::{RepoPath, as_pathspecs};
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// With more files than this that are gone or new, nobody looks for pairs. Git compares each with each.
const MOST: usize = 500;

/// Finds the files that got another place outside Git. To Git one is gone and another one is new.
///
/// Git can compare them when the index names the new ones, so that happens in a copy of the index.
pub(super) fn find(
    repository: &Repository,
    state: &mut State,
    watch: &Watch<'_>,
) -> Result<(), GitError> {
    let is_plain = |index: InIndex, kind: FileKind| {
        index == InIndex::Nothing && matches!(kind, FileKind::File | FileKind::Program)
    };
    let of = |change: &Change| -> Vec<&RepoPath> {
        let files = state.files.iter();
        files
            .filter(|file| file.change == *change && is_plain(file.index, file.kind))
            .map(|file| &file.path)
            .collect()
    };
    let (gone, new) = (of(&Change::Deleted), of(&Change::New));
    if gone.is_empty() || new.is_empty() || gone.len() > MOST || new.len() > MOST {
        return Ok(());
    }
    let index = PrivateIndex::copy_of(repository)?;
    let order = Order::look(&[
        "add",
        "--intent-to-add",
        "--force",
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ]);
    let order = order
        .input(as_pathspecs(new.iter().copied()))
        .with_index(index.file())?;
    if !repository.run(order, watch)?.ended.went_well() {
        // NOTE: our own design; a file can go in this moment, and then the two just show apart.
        return Ok(());
    }
    let order = Order::look(&[
        "diff-files",
        "--raw",
        "-z",
        "--find-renames",
        "--diff-filter=R",
        "--ignore-submodules=dirty",
    ]);
    let mut pairs = read(&repository.ask(order.with_index(index.file())?, watch)?);
    // The index can also have a file that is new and gone again. That one did not move.
    pairs.retain(|to, from| new.contains(&to) && gone.contains(&&*from));
    let mut contents = BTreeMap::new();
    state.files.retain(|file| {
        let is_from = pairs.values().any(|from| *from == file.path);
        if is_from {
            contents.insert(file.path.clone(), file.before.clone());
        }
        !is_from
    });
    for file in &mut state.files {
        if let Some(from) = pairs.get(&file.path) {
            file.before = contents.remove(from).flatten();
            file.change = Change::Moved { from: from.clone() };
        }
    }
    Ok(())
}

/// Reads `:<modes> <contents> R<score>`, the old and the new path, each with a zero behind it. The new
/// path leads to the old one.
///
/// <https://git-scm.com/docs/git-diff-files#_raw_output_format>
fn read(bytes: &[u8]) -> BTreeMap<RepoPath, RepoPath> {
    let mut parts = bytes.split(|byte| *byte == 0);
    let mut pairs = BTreeMap::new();
    while let (Some(about), Some(from), Some(to)) = (parts.next(), parts.next(), parts.next()) {
        if about.starts_with(b":") {
            pairs.insert(RepoPath::from_git(to), RepoPath::from_git(from));
        }
    }
    pairs
}
