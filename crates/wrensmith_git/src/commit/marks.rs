// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use crate::index::{Entry, PrivateIndex};
use crate::names::{CommitId, RepoPath};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::FileKind;

/// A larger file is no text that somebody writes, and Git makes no marks in one that is no text.
const LARGEST: u64 = 16 * 1024 * 1024;

impl Repository {
    /// Makes sure that a commit of the whole index, with these entries in it, has no marks of a conflict.
    pub(crate) fn no_marks_with(
        &self,
        entries: &[Entry],
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let index = PrivateIndex::copy_of(self)?;
        self.put_into_index(entries, Some(&index), watch)?;
        self.no_marks_in(&index, watch)
    }

    /// Makes sure that a commit of this index has no marks of a conflict.
    ///
    /// It looks at what the commit gets. The file on the disk can be another version. Git reads all of it in
    /// one program, because a guard against malware can hold up each file that we open.
    pub(super) fn no_marks_in(
        &self,
        index: &PrivateIndex,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let files = self.new_contents(index, watch)?;
        let ids: BTreeSet<&CommitId> = files.iter().map(|(id, _)| id).collect();
        let marked = self.with_marks(ids.into_iter().collect(), watch)?;
        let marked = files.into_iter().filter(|(id, _)| marked.contains(id));
        let mut marked: Vec<RepoPath> = marked.map(|(_, path)| path).collect();
        if marked.is_empty() {
            return Ok(());
        }
        marked.sort();
        Err(Problem::HasMarks(marked).into())
    }

    /// Lists the files of an index that are not as in the last commit, each with its content.
    ///
    /// <https://git-scm.com/docs/git-diff-index#_raw_output_format>
    fn new_contents(
        &self,
        index: &PrivateIndex,
        watch: &Watch<'_>,
    ) -> Result<Vec<(CommitId, RepoPath)>, GitError> {
        let has_commit = self.last(watch)?.is_some();
        let order = if has_commit {
            Order::look(&[
                "diff-index",
                "--cached",
                "--raw",
                "--no-abbrev",
                "--no-renames",
            ])
            .fixed("-z")
            .fixed("HEAD")
        } else {
            Order::look(&["ls-files", "--stage", "-z"])
        };
        let list = self.ask(order.with_index(index.file())?, watch)?;
        let parts = list.split(|byte| *byte == 0);
        let mut files = Vec::new();
        let mut add = |kind: Option<&str>, id: Option<&str>, path: &[u8]| {
            let kind = kind.and_then(FileKind::read);
            let id = id.and_then(CommitId::read).filter(|id| !id.is_nothing());
            if let (Some(FileKind::File | FileKind::Program), Some(id)) = (kind, id) {
                files.push((id, RepoPath::from_git(path)));
            }
        };
        if has_commit {
            // `:<old mode> <new mode> <old number> <new number> <letter>`, a zero and the path.
            let mut parts = parts;
            while let (Some(about), Some(path)) = (parts.next(), parts.next()) {
                let about = String::from_utf8_lossy(about);
                let mut about = about.split(' ').skip(1);
                add(about.next(), about.nth(1), path);
            }
        } else {
            // `<mode> <number> <side>`, a tab and the path.
            for line in parts {
                let mut line = line.splitn(2, |byte| *byte == b'\t');
                let (Some(about), Some(path)) = (line.next(), line.next()) else {
                    continue;
                };
                let about = String::from_utf8_lossy(about);
                let mut about = about.split(' ');
                add(about.next(), about.next(), path);
            }
        }
        Ok(files)
    }

    /// Returns the contents that have marks.
    ///
    /// <https://git-scm.com/docs/git-cat-file#_batch_output>
    fn with_marks(
        &self,
        ids: Vec<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<BTreeSet<CommitId>, GitError> {
        let mut marked = BTreeSet::new();
        if ids.is_empty() {
            return Ok(marked);
        }
        let lines = |ids: &[&CommitId]| -> Vec<u8> {
            let lines = ids.iter().flat_map(|id| [id.as_str(), "\n"]);
            lines.collect::<String>().into_bytes()
        };
        let order = Order::look(&["cat-file", "--batch-check=%(objectsize)"]);
        let sizes = self.ask(order.input(lines(&ids)), watch)?;
        let sizes = String::from_utf8_lossy(&sizes);
        let sizes = sizes.lines().map(|size| size.parse().unwrap_or(u64::MAX));
        let texts = ids.into_iter().zip(sizes);
        let (mut parts, mut part, mut all) = (Vec::new(), Vec::new(), 0);
        for (id, size) in texts.filter(|(_, size)| *size <= LARGEST) {
            if all + size > LARGEST {
                parts.push(std::mem::take(&mut part));
                all = 0;
            }
            all += size;
            part.push(id);
        }
        parts.push(part);
        for part in parts.iter().filter(|part| !part.is_empty()) {
            let order = Order::look(&["cat-file", "--batch"]).input(lines(part));
            let contents = self.ask(order, watch)?;
            let mut rest = contents.as_slice();
            while !rest.is_empty() {
                let (id, content, behind) = first_of(rest).ok_or(Problem::StrangeAnswer)?;
                if are_marks_in(content) {
                    marked.insert(id);
                }
                rest = behind;
            }
        }
        Ok(marked)
    }
}

/// Splits `<number> blob <size>`, the content and a line end from what comes behind them.
fn first_of(answer: &[u8]) -> Option<(CommitId, &[u8], &[u8])> {
    let end = answer.iter().position(|byte| *byte == b'\n')?;
    let (about, rest) = answer.split_at_checked(end)?;
    let mut about = std::str::from_utf8(about).ok()?.split(' ');
    let id = CommitId::read(about.next()?)?;
    let size = about.nth(1)?.parse().ok()?;
    let (content, behind) = rest.get(1..)?.split_at_checked(size)?;
    Some((id, content, behind.strip_prefix(b"\n")?))
}

/// <https://git-scm.com/docs/git-merge#_how_conflicts_are_presented>
fn are_marks_in(text: &[u8]) -> bool {
    let mut wanted = [&b"<<<<<<< "[..], b"=======", b">>>>>>> "]
        .into_iter()
        .peekable();
    for line in text.split(|byte| *byte == b'\n') {
        if line.contains(&0) {
            return false;
        }
        wanted.next_if(|mark| {
            let is_whole = *mark == b"=======" && line.strip_suffix(b"\r").unwrap_or(line) == *mark;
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
    use super::*;

    #[test]
    fn marks_count_in_their_order_only() {
        for (text, expected) in [
            ("a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> other\n", true),
            ("a\r\n<<<<<<< HEAD\r\n=======\r\n>>>>>>> other\r\n", true),
            ("Title\n=======\n", false),
            (">>>>>>> x\n=======\n<<<<<<< y\n", false),
            ("\0\n<<<<<<< a\n=======\n>>>>>>> b\n", false),
            ("", false),
        ] {
            assert_eq!(are_marks_in(text.as_bytes()), expected, "{text}");
        }
    }
}
