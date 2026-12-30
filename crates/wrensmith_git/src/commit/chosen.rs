// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;

use crate::changes::Choice;
use crate::index::Entry;
use crate::names::RepoPath;
use crate::problem::{GitError, Problem};
use crate::state::{Change, ChangedFile, InIndex, State};

/// Checks what a person chose against the state of this moment, and returns each file with its choice.
///
/// `index_can_go` says that the person agreed to lose what only the index has.
pub(crate) fn check<'a>(
    state: &'a State,
    choices: &'a [Choice],
    index_can_go: bool,
) -> Result<Vec<(&'a ChangedFile, &'a Choice)>, GitError> {
    if choices.is_empty() {
        return Err(Problem::NothingChosen.into());
    }
    let files: BTreeMap<&RepoPath, &ChangedFile> =
        state.files.iter().map(|file| (&file.path, file)).collect();
    let (mut found, mut gone) = (Vec::new(), Vec::new());
    let (mut others, mut only_in_index) = (Vec::new(), Vec::new());
    for choice in choices {
        if let Some(file) = files.get(choice.path()) {
            if !index_can_go && file.index == InIndex::Another {
                only_in_index.push(file.path.clone());
            }
            found.push((*file, choice));
        } else if state.repositories.contains(choice.path()) {
            others.push(choice.path().clone());
        } else {
            gone.push(choice.path().clone());
        }
    }
    if !others.is_empty() {
        return Err(Problem::AnotherRepository(others).into());
    }
    if !gone.is_empty() {
        return Err(Problem::ChangedMeanwhile(gone).into());
    }
    if !only_in_index.is_empty() {
        return Err(Problem::IndexHasMore(only_in_index).into());
    }
    Ok(found)
}

/// Says what the index has to hold for a file that is chosen as a whole.
pub(crate) fn whole(file: &ChangedFile) -> Vec<Entry> {
    let path = || file.path.clone();
    match &file.change {
        Change::Deleted | Change::TakenOut | Change::OnlyInIndex => vec![Entry::Nothing(path())],
        Change::Moved { from } => {
            vec![Entry::Nothing(from.clone()), Entry::LikeTheFile(path())]
        }
        Change::New | Change::Changed | Change::AnotherKind | Change::Conflict(_) => {
            vec![Entry::LikeTheFile(path())]
        }
    }
}
