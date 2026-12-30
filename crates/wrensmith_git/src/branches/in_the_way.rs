// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use wrensmith_process::Word;

use super::Place;
use crate::commit::as_paths;
use crate::names::{CommitId, RepoPath};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};

impl Repository {
    /// Makes sure that Git writes over no file that it does not know, before it goes from here to another
    /// commit.
    ///
    /// Git itself refuses for a file that it knows nothing about. It writes over an ignored one without a
    /// word, and `--no-overwrite-ignore` does not help for a real merge and a rebase. We tried that with
    /// Git 2.34 and 2.54. <https://git-scm.com/docs/git-merge>
    ///
    /// `also` names more commits whose files come to the disk on the way.
    pub(crate) fn nothing_in_the_way(
        &self,
        from: Option<&CommitId>,
        to: &CommitId,
        also: Option<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let mut coming = self.paths_between(from, to, watch)?;
        if let (Some(from), Some(_)) = (from, also) {
            // A rebase makes each own commit again, also with a file that a later one deleted.
            let range = format!("{to}..{from}");
            let order = Order::look(&["log", "-z", "--format=", "--name-only", "--no-renames"]);
            let order = order.word(Word::name(&range.into())?);
            coming.extend(as_paths(&self.ask(order, watch)?));
        }
        // Most files that change are known, so what is left after this is short.
        coming.retain(|path| on_the_disk(path, self.top()) != OnDisk::Nothing);
        if coming.is_empty() {
            return Ok(());
        }
        let known = as_paths(&self.ask(Order::look(&["ls-files", "-z"]), watch)?);
        let known: BTreeSet<RepoPath> = known.into_iter().collect();
        let mut found = BTreeSet::new();
        for path in coming.into_iter().filter(|path| !known.contains(path)) {
            match on_the_disk(&path, self.top()) {
                OnDisk::Nothing => {}
                OnDisk::Folder(files) => {
                    found.extend(files.into_iter().filter(|file| !known.contains(file)));
                }
                OnDisk::File(file) => {
                    if !known.contains(&file) {
                        found.insert(file);
                    }
                }
            }
        }
        if !found.is_empty() && self.sees_no_difference_in_case(watch)? {
            // The disk takes `Rock.glb` for `rock.glb`, which Git knows and which only gets another name.
            let small = |path: &RepoPath| path.foreign().raw().to_string_lossy().to_lowercase();
            let known: BTreeSet<String> = known.iter().map(small).collect();
            found.retain(|path| !known.contains(&small(path)));
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(Problem::WouldOverwrite(found.into_iter().collect()).into())
        }
    }

    fn sees_no_difference_in_case(&self, watch: &Watch<'_>) -> Result<bool, GitError> {
        let order = Order::look(&["config", "--type=bool", "--get", "core.ignoreCase"]);
        let done = self.run(order, watch)?;
        Ok(done.output.starts_with(b"true"))
    }

    /// Says which files with changes of the person stand in the way after Git refused to go to a commit.
    ///
    /// The list in the words of Git has no form that is promised.
    pub(super) fn changed_and_coming(
        &self,
        to: &Place,
        watch: &Watch<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        let to = self.commit_at(to.commit_word(), watch)?;
        let to = to.ok_or(Problem::NoSuchPlace)?;
        let from = self.last(watch)?;
        let coming = self.paths_between(from.as_ref(), &to, watch)?;
        let coming: BTreeSet<RepoPath> = coming.into_iter().collect();
        let state = self.plain_state(false, watch)?;
        let files = state.files.into_iter().map(|file| file.path);
        Ok(files.filter(|path| coming.contains(path)).collect())
    }
}

/// What stands where a file comes.
#[derive(Debug, Eq, PartialEq)]
enum OnDisk {
    Nothing,
    /// A file or a link there, or in the place of a folder above it.
    File(RepoPath),
    /// A folder with these files.
    Folder(Vec<RepoPath>),
}

/// A folder with more files than this is not looked through. Its first ones stand for all.
const MOST: usize = 10_000;

fn on_the_disk(path: &RepoPath, top: &Path) -> OnDisk {
    let whole = path.foreign().raw();
    let mut above = PathBuf::new();
    for part in whole.components() {
        above.push(part);
        match top.join(&above).symlink_metadata() {
            Err(_missing) => return OnDisk::Nothing,
            Ok(file) if !file.is_dir() => {
                let file = RepoPath::from_git(above.as_os_str().as_encoded_bytes());
                return OnDisk::File(file);
            }
            Ok(_) => {}
        }
    }
    let (mut files, mut folders) = (Vec::new(), vec![whole.clone()]);
    while let Some(folder) = folders.pop() {
        // NOTE: our own design; a folder that cannot be read counts as something in the way.
        let Ok(entries) = top.join(&folder).read_dir() else {
            files.push(RepoPath::from_git(folder.as_os_str().as_encoded_bytes()));
            continue;
        };
        for entry in entries.flatten() {
            if files.len() >= MOST {
                return OnDisk::Folder(files);
            }
            // Git writes `/` on every system.
            let mut name = folder.as_os_str().to_owned();
            name.push("/");
            name.push(entry.file_name());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(name.into());
            } else {
                files.push(RepoPath::from_git(name.as_encoded_bytes()));
            }
        }
    }
    OnDisk::Folder(files)
}
