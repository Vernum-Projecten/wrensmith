// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::names::RepoPath;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::FileKind;

/// An index of our own, so that the one of the person stays as it is. It is gone when this is dropped.
///
/// <https://git-scm.com/docs/git#Documentation/git.txt-GITINDEXFILE>
#[derive(Debug)]
pub(crate) struct PrivateIndex {
    file: PathBuf,
    _folder: TempDir,
}

impl PrivateIndex {
    /// Makes one that names no file.
    pub(crate) fn empty(repository: &Repository) -> io::Result<Self> {
        let folder = repository.runner().own_folder()?;
        Ok(Self {
            file: folder.path().join("index"),
            _folder: folder,
        })
    }

    /// Makes a copy. It keeps what Git remembers about each file, so Git reads only the changed ones.
    pub(crate) fn copy_of(repository: &Repository) -> io::Result<Self> {
        let index = Self::empty(repository)?;
        match copy_with_time(&repository.inside().join("index"), &index.file) {
            // A new repository has none.
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(index),
        }
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }
}

/// Copies an index with the time when Git wrote it.
///
/// Git compares a file again when it is not older than the index. With a newer time, a file that changed
/// in the same moment and kept its size would count as unchanged.
/// <https://git-scm.com/docs/racy-git>
fn copy_with_time(from: &Path, to: &Path) -> io::Result<()> {
    let mut from = File::open(from)?;
    let mut to = File::create_new(to)?;
    io::copy(&mut from, &mut to)?;
    to.set_modified(from.metadata()?.modified()?)
}

/// What the index should say about one path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Entry {
    /// What the file is now, or nothing when it is gone.
    LikeTheFile(RepoPath),
    /// This content, which Git has already.
    Content {
        path: RepoPath,
        kind: FileKind,
        content: crate::names::CommitId,
    },
    /// Nothing, also when the file is there.
    Nothing(RepoPath),
}

impl Repository {
    /// Puts entries into an index: the one of the person, or a private one.
    ///
    /// `git add` would ask other repositories in the project what changed there, and so start programs
    /// that their settings name. `git update-index` looks at the named paths only.
    /// <https://git-scm.com/docs/git-update-index>
    pub(crate) fn put_into_index(
        &self,
        entries: &[Entry],
        index: Option<&PrivateIndex>,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let (mut exact, mut like_the_file) = (Vec::new(), Vec::new());
        let nothing = self.no_content();
        // What goes comes first, because a folder can take the place of a file.
        for entry in entries {
            if let Entry::Nothing(path) = entry {
                exact.extend(format!("0 {nothing}\t").into_bytes());
                exact.extend(path.to_git());
                exact.push(0);
            }
        }
        for entry in entries {
            match entry {
                Entry::Nothing(_) => {}
                Entry::Content {
                    path,
                    kind,
                    content,
                } => {
                    exact.extend(format!("{} {content}\t", kind.mode()).into_bytes());
                    exact.extend(path.to_git());
                    exact.push(0);
                }
                Entry::LikeTheFile(path) => {
                    like_the_file.extend(path.to_git());
                    like_the_file.push(0);
                }
            }
        }
        if !exact.is_empty() {
            let order = Order::work(&["update-index", "-z", "--index-info"]).input(exact);
            self.patiently(&on(order, index)?, watch)?;
        }
        if !like_the_file.is_empty() {
            let words = [
                "update-index",
                "-z",
                "--add",
                "--remove",
                "--replace",
                "--stdin",
            ];
            let order = Order::work(&words).input(like_the_file);
            self.patiently(&on(order, index)?, watch)?;
        }
        Ok(())
    }

    /// Makes an index say about these paths what the last commit says.
    ///
    /// `git reset` compares every path with every change, so 200,000 files would take minutes.
    pub(crate) fn reset_in_index(
        &self,
        paths: &[RepoPath],
        index: Option<&PrivateIndex>,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut gone: BTreeSet<Vec<u8>> = paths.iter().map(RepoPath::to_git).collect();
        let mut before = Vec::new();
        if self.last(watch)?.is_some() {
            // Each line is what `--index-info` reads: `<mode> <type> <number>`, a tab and the path.
            // https://git-scm.com/docs/git-update-index#_using_index_info
            let list = self.ask(Order::look(&["ls-tree", "-r", "-z", "HEAD"]), watch)?;
            for line in list.split(|byte| *byte == 0) {
                let path = line.splitn(2, |byte| *byte == b'\t').nth(1);
                if path.is_some_and(|path| gone.remove(path)) {
                    before.extend(line);
                    before.push(0);
                }
            }
        }
        let nothing = self.no_content();
        let mut lines = Vec::new();
        // What goes comes first, because a folder can take the place of a file.
        for path in gone {
            lines.extend(format!("0 {nothing}\t").into_bytes());
            lines.extend(path);
            lines.push(0);
        }
        lines.extend(before);
        let order = Order::work(&["update-index", "-z", "--index-info"]).input(lines);
        self.patiently(&on(order, index)?, watch).map(drop)
    }

    /// Lets the index of the person know the time and size of each file again, so that Git reads them only
    /// once. Git says with a failure that files have changes.
    pub(crate) fn refresh_index(&self, watch: &Watch<'_>) -> Result<(), GitError> {
        let order = Order::work(&["update-index", "-q", "--refresh"]);
        self.run(order, watch).map(drop)
    }

    /// Runs a short command again when another program holds the index at this moment. A code editor asks
    /// Git for the state all the time.
    pub(crate) fn patiently(&self, order: &Order, watch: &Watch<'_>) -> Result<Vec<u8>, GitError> {
        const PAUSES: [u64; 5] = [20, 50, 100, 300, 800];
        for pause in PAUSES {
            match self.ask(order.clone(), watch) {
                Err(error) if matches!(error.problem(), Problem::Locked) => {
                    std::thread::sleep(std::time::Duration::from_millis(pause));
                }
                answer => return answer,
            }
        }
        self.ask(order.clone(), watch)
    }

    /// Returns the number that stands for no content. It is longer in a repository with SHA-256.
    fn no_content(&self) -> String {
        let is_long = std::fs::read(self.shared().join("config")).is_ok_and(|config| {
            let config = String::from_utf8_lossy(&config).to_ascii_lowercase();
            config.contains("objectformat") && config.contains("sha256")
        });
        "0".repeat(if is_long { 64 } else { 40 })
    }
}

fn on(order: Order, index: Option<&PrivateIndex>) -> Result<Order, GitError> {
    Ok(match index {
        Some(index) => order.with_index(index.file())?,
        None => order,
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    #[test]
    fn a_copy_of_an_index_is_as_old_as_the_index() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let (from, to) = (folder.path().join("index"), folder.path().join("copy"));
        std::fs::write(&from, "DIRC")?;
        let time = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_700);
        File::options()
            .write(true)
            .open(&from)?
            .set_modified(time)?;
        copy_with_time(&from, &to)?;
        assert_eq!(std::fs::metadata(&to)?.modified()?, time);
        assert_eq!(std::fs::read(&to)?, b"DIRC");
        Ok(())
    }
}
