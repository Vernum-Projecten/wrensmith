// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::changes::Choice;
use crate::index::Entry;
use crate::names::RepoPath;
use crate::problem::{GitError, Problem};
use crate::state::{Change, ChangedFile, FileKind, InIndex, State};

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

/// A larger file is no text that somebody writes, and Git makes no marks in one that is no text.
const LARGEST: u64 = 16 * 1024 * 1024;

/// Returns the files whose text still has the marks that Git puts around a conflict.
pub(crate) fn with_marks<'a>(
    files: impl IntoIterator<Item = &'a ChangedFile>,
    top: &Path,
) -> Vec<RepoPath> {
    let files = files.into_iter().filter(|file| {
        matches!(file.kind, FileKind::File | FileKind::Program)
            && file.path.below(top).is_some_and(|path| has_marks(&path))
    });
    files.map(|file| file.path.clone()).collect()
}

fn has_marks(file: &Path) -> bool {
    // NOTE: our own design; a file that is gone or cannot be read has no marks to find.
    let is_text = file
        .symlink_metadata()
        .is_ok_and(|file| file.is_file() && file.len() <= LARGEST);
    is_text && File::open(file).is_ok_and(|file| are_marks_in(&mut BufReader::new(file)))
}

/// <https://git-scm.com/docs/git-merge#_how_conflicts_are_presented>
pub(super) fn are_marks_in(text: &mut dyn BufRead) -> bool {
    let mut wanted = [&b"<<<<<<< "[..], b"=======", b">>>>>>> "]
        .into_iter()
        .peekable();
    for line in text.split(b'\n') {
        let Ok(line) = line else { return false };
        if line.contains(&0) {
            return false;
        }
        wanted.next_if(|mark| {
            let is_whole =
                *mark == b"=======" && line.strip_suffix(b"\r").unwrap_or(&line) == *mark;
            is_whole || *mark != b"=======" && line.starts_with(mark)
        });
        if wanted.peek().is_none() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn marks_count_in_their_order_only() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("file");
        for (text, expected) in [
            ("a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> other\n", true),
            ("Title\n=======\n", false),
            (">>>>>>> x\n=======\n<<<<<<< y\n", false),
            ("", false),
        ] {
            fs::write(&file, text)?;
            assert_eq!(has_marks(&file), expected, "{text}");
        }
        assert!(!has_marks(&folder.path().join("gone")));
        Ok(())
    }
}
