// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What changed inside a file, and the choice of what to commit of it or to throw away.
//!
//! - `reader`: the answer of `git diff-index`
//! - `chosen`: which lines are chosen, and what the file is with only those
//! - `large`: files that Git LFS keeps

mod chosen;
mod large;
mod reader;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

pub use chosen::{Choice, ChosenLines, HowMuch};
pub use large::Pointer;

use crate::index::PrivateIndex;
use crate::names::{CommitId, PATHSPEC, RepoPath, as_pathspecs};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{Change, ChangedFile, FileKind, InIndex};

/// A file above this is not compared line by line. Nobody reads that, and it takes long.
const LARGEST: &str = "core.bigFileThreshold=8m";
const LARGEST_BYTES: u64 = 8 * 1024 * 1024;

/// More text than this is not shown either, as when a small file is one long line many times.
const MOST_TEXT: usize = 24 * 1024 * 1024;

/// What changed in one file since the last commit.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct FileChanges {
    /// The file.
    pub path: RepoPath,
    /// What it was, or nothing for a new file.
    pub old: Option<Version>,
    /// What it is now, or nothing when it is gone.
    pub new: Option<Version>,
    /// What is different in it.
    pub content: Content,
    /// The number of the old content.
    pub(crate) old_content: Option<CommitId>,
}

/// One version of a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Version {
    /// What it is.
    pub kind: FileKind,
}

/// The change of the content of a file.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Content {
    /// Lines of text. It is empty when only the kind or the rights of the file changed, or its place.
    Text(Vec<Part>),
    /// No text, such as a picture or a model.
    NoText(Sizes),
    /// Text or not, there is too much of it to show.
    TooLarge(Sizes),
    /// Git LFS keeps the file, and Git only has a note about it.
    Lfs {
        /// The note before, or nothing when Git had the file itself or none.
        old: Option<Pointer>,
        /// The note now.
        new: Option<Pointer>,
    },
}

/// How large a file was and is, in bytes. Nothing means that there is none, or that nobody could tell.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Sizes {
    /// Before.
    pub old: Option<u64>,
    /// Now, as it is on the disk.
    pub new: Option<u64>,
}

/// Changed lines that stand together, with some lines around them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Part {
    /// The line that this belongs to, such as the start of a function. It can be empty.
    pub heading: Foreign<String>,
    /// The lines, with the old ones before the new ones.
    pub lines: Vec<Line>,
    /// How many lines of the old file stand before this part.
    pub(crate) before: usize,
    /// The same for the new file.
    pub(crate) before_new: usize,
}

/// One line of a part.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    /// Which version has it.
    pub of: LineOf,
    /// Its number in the old file, counted from 1.
    pub old: Option<usize>,
    /// Its number in the new file, counted from 1.
    pub new: Option<usize>,
    /// All of its bytes, with the end of the line.
    pub(crate) bytes: Vec<u8>,
}

/// Which version of a file has a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineOf {
    /// Both, so it did not change.
    Both,
    /// Only the old one, so it is gone.
    Old,
    /// Only the new one.
    New,
}

/// How a line ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineEnd {
    /// As on macOS and Linux.
    Lf,
    /// As on Windows. Show it when a line only differs in this.
    CrLf,
    /// It is the last line, and the file has no end of a line there.
    None,
}

impl Line {
    /// Returns the text without the end of the line. Bytes that are no text show as U+FFFD.
    #[must_use]
    pub fn text(&self) -> Foreign<String> {
        let (text, _) = chosen::split_end(&self.bytes);
        String::from_utf8_lossy(text).into_owned().into()
    }

    /// Returns how the line ends.
    #[must_use]
    pub fn end(&self) -> LineEnd {
        chosen::split_end(&self.bytes).1
    }
}

impl FileChanges {
    /// Says whether single lines of it can be chosen.
    #[must_use]
    pub fn has_lines(&self) -> bool {
        let is_file = |version: &Option<Version>| {
            version
                .as_ref()
                .is_none_or(|version| matches!(version.kind, FileKind::File | FileKind::Program))
        };
        is_file(&self.old)
            && is_file(&self.new)
            && matches!(&self.content, Content::Text(parts) if !parts.is_empty())
    }
}

impl Repository {
    /// Compares one file with the last commit, whatever the index says.
    ///
    /// No program that shows differences in another way is started, also when the project names one.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::ChangedMeanwhile`] when the file does not differ any more, and another
    /// [`GitError`] when there is no answer.
    pub fn changes(&self, file: &ChangedFile, watch: &Watch<'_>) -> Result<FileChanges, GitError> {
        if file.kind == FileKind::Repository {
            return Err(Problem::AnotherRepository(vec![file.path.clone()]).into());
        }
        let from = match &file.change {
            Change::Moved { from } => Some(from),
            _ => None,
        };
        // Git compares only what the index names. So a new file gets into an index of our own.
        let is_known = file.before.is_some()
            && !matches!(file.change, Change::TakenOut | Change::Moved { .. })
            || file.change == Change::New && file.index != InIndex::Nothing;
        let index = if is_known {
            None
        } else {
            let index = PrivateIndex::empty(self)?;
            if file.change != Change::Deleted {
                let words = [
                    "add",
                    "--intent-to-add",
                    "--force",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ];
                let order = Order::look(&words).input(as_pathspecs([&file.path]));
                self.ask(order.with_index(index.file())?, watch)?;
            }
            Some(index)
        };
        let mut order = Order::look(&[
            "-c",
            LARGEST,
            // Some leave the space of an empty line out, and then the line has no sign.
            "-c",
            "diff.suppressBlankEmpty=false",
            "diff-index",
            "--patch",
            "--full-index",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--ignore-submodules=dirty",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--unified=3",
            "--inter-hunk-context=0",
        ])
        .word(self.tree_of_last(watch)?)
        .fixed("--")
        .word(Word::behind(PATHSPEC, file.path.foreign()))
        .most(MOST_TEXT);
        if let Some(from) = from {
            order = order.word(Word::behind(PATHSPEC, from.foreign()));
        }
        if let Some(index) = &index {
            order = order.with_index(index.file())?;
        }
        let done = self.run(order, watch)?;
        let is_cut = done.is_cut;
        let bytes = if is_cut { done.output } else { done.well()? };
        let read = match reader::read(&bytes, is_cut) {
            None => return Err(Problem::StrangeAnswer.into()),
            Some(reader::Answer::Same) => {
                return Err(Problem::ChangedMeanwhile(vec![file.path.clone()]).into());
            }
            Some(reader::Answer::Changed(read)) => read,
        };
        let sides = read.sides;
        // Git leaves out what stayed the same.
        let version = |is_there: bool, kind: Option<FileKind>| {
            let kind = kind.unwrap_or(file.kind);
            is_there.then_some(Version { kind })
        };
        let old = version(!sides.is_new, sides.old.or(sides.new));
        let new = version(!sides.is_gone, sides.new.or(sides.old));
        let old_content = old.and(sides.old_content.or_else(|| file.before.clone()));
        let content = match read.content {
            reader::Content::Text(parts) => large::pointers(&parts, old.is_some(), new.is_some())
                .unwrap_or(Content::Text(parts)),
            reader::Content::NoText => {
                let bytes = self.sizes(file, old_content.as_ref(), watch)?;
                if bytes
                    .old
                    .max(bytes.new)
                    .is_some_and(|size| size >= LARGEST_BYTES)
                {
                    Content::TooLarge(bytes)
                } else {
                    Content::NoText(bytes)
                }
            }
            reader::Content::Cut => {
                Content::TooLarge(self.sizes(file, old_content.as_ref(), watch)?)
            }
        };
        Ok(FileChanges {
            path: file.path.clone(),
            old,
            new,
            content,
            old_content,
        })
    }

    fn sizes(
        &self,
        file: &ChangedFile,
        old: Option<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<Sizes, GitError> {
        let old = match old {
            Some(old) => {
                let order = Order::look(&["cat-file", "-s"]).word(old.word());
                self.line(order, watch)?.parse().ok()
            }
            None => None,
        };
        let new = file.path.below(self.top());
        let new = new.and_then(|path| path.symlink_metadata().ok());
        Ok(Sizes {
            old,
            new: new.filter(|new| !new.is_dir()).map(|new| new.len()),
        })
    }

    /// Returns the last commit as a word, or an empty folder when there is none yet.
    pub(crate) fn tree_of_last(&self, watch: &Watch<'_>) -> Result<Word, GitError> {
        if self.last(watch)?.is_some() {
            return Ok(Word::fixed("HEAD"));
        }
        self.empty_tree(watch)
    }

    /// Returns the empty folder. Git knows it without storing it, by a number that depends on the repository.
    pub(crate) fn empty_tree(&self, watch: &Watch<'_>) -> Result<Word, GitError> {
        let order = Order::look(&["hash-object", "-t", "tree", "--stdin"]);
        let empty = CommitId::read(&self.line(order, watch)?).ok_or(Problem::StrangeAnswer)?;
        Ok(empty.word())
    }
}
