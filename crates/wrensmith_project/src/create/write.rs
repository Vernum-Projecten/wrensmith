// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::ProjectName;
use super::place::{self, PlaceProblem};
use super::template::{INSTRUCTIONS, Template};
use crate::loader::LoaderSource;
use crate::save::{Access, SaveError, move_folder, save};
use crate::trust::id::{self, ProjectId};
use wrensmith_place::{FolderMark, PathError, ProjectRoot};

/// The start of the name of a folder in which a project is being made.
const UNFINISHED: &str = ".wrensmith-new-";

/// A file in such a folder that says that it is ours. Only a folder with it is ever removed, and only
/// while it has the name above.
const MARK: &str = ".wrensmith-unfinished";

/// What stands in that file.
const MARK_TEXT: &str =
    "Wrensmith makes a new project in this folder. While the name of the folder starts with
.wrensmith-new- the project is not whole, and Wrensmith removes the folder after an hour.
In a folder with another name you can delete this file.
";

/// How old such a folder is when it can only come from a crash. Making one takes a moment.
const LEFT_BEHIND: Duration = Duration::from_hours(1);

/// What the user chose for a new project.
#[derive(Clone, Debug)]
pub struct NewProject<'a> {
    /// What people call the game. It can be any text.
    pub title: &'a str,
    /// The name of its folder and its package.
    pub name: ProjectName,
    /// The folder that the project goes into. It is made when it is missing.
    pub parent: &'a Path,
    /// What the project starts with.
    pub template: &'a Template,
    /// Whether it gets an `AGENTS.md`, which tells AI tools about the project.
    pub instructions_for_ai: bool,
}

/// A project that was just made from a template of the app.
#[derive(Clone, Debug)]
pub struct Created {
    root: ProjectRoot,
    /// Nothing when nothing tells the folder apart from another one.
    folder: Option<FolderMark>,
}

impl Created {
    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        &self.root
    }

    /// Whether this is the mark of the folder that the app made. Another one can take its place at any moment.
    pub(crate) fn is_marked(&self, now: Option<&FolderMark>) -> bool {
        let made = self.folder.as_ref().filter(|mark| !mark.is_over());
        made.is_some() && made == now
    }
}

/// Why a project was not made. Nothing of it is left.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CreateError {
    /// The folder cannot be used.
    #[error(transparent)]
    Place(#[from] PlaceProblem),
    /// The system gave no random number for the id of the project.
    #[error("the system gives no random numbers")]
    Random(#[source] getrandom::Error),
    /// The project was made and cannot be opened.
    #[error(transparent)]
    Open(#[from] PathError),
}

impl NewProject<'_> {
    /// Returns the folder that the project would get, or what is in the way.
    ///
    /// Use it while the user types. It reads the disk, so call it in a background task.
    ///
    /// # Errors
    ///
    /// Returns a [`PlaceProblem`] when a project cannot be made there.
    pub fn check(&self) -> Result<PathBuf, PlaceProblem> {
        place::check(self.parent, &self.name)
    }

    /// Makes the project.
    ///
    /// It is written into a hidden folder beside its place, and gets its name when it is whole.
    /// So there is a complete project or none, also when the computer stops halfway.
    ///
    /// # Errors
    ///
    /// Returns a [`CreateError`]. Nothing is left on the disk then, except such a hidden folder
    /// after a crash, which the next new project in the same place removes.
    pub fn create(&self) -> Result<Created, CreateError> {
        self.create_with(&LoaderSource::of_this_version())
    }

    /// Makes the project as [`Self::create`] does, with the library for scenes from another place.
    ///
    /// # Errors
    ///
    /// Returns the same errors.
    pub fn create_with(&self, loader: &LoaderSource) -> Result<Created, CreateError> {
        let folder = self.check()?;
        let made = Above::make(self.parent)?;
        let (unfinished, mark) = self.prepare(loader)?;
        move_folder(unfinished.path(), &folder).map_err(|error| {
            // Someone else can have made the folder in the meantime.
            match place::check(self.parent, &self.name) {
                Err(problem) => problem,
                Ok(_) => PlaceProblem::from_system(&folder, error),
            }
        })?;
        // It has another name now, so there is nothing left to remove.
        drop(unfinished.keep());
        made.keep();
        // NOTE: our own design; the mark goes last, so a crash never leaves a folder that nobody
        // removes. When it stays, the project is whole, and the file says that it can go.
        drop(fs::remove_file(folder.join(MARK)));
        Ok(Created {
            root: ProjectRoot::open(&folder)?,
            folder: mark,
        })
    }

    /// Writes the whole project into a hidden folder, and marks that. Dropping the folder removes it.
    fn prepare(
        &self,
        loader: &LoaderSource,
    ) -> Result<(tempfile::TempDir, Option<FolderMark>), CreateError> {
        let id = ProjectId::new().map_err(CreateError::Random)?;
        remove_left_behind(self.parent);
        let mut unfinished = tempfile::Builder::new();
        unfinished.prefix(UNFINISHED);
        // A folder for temporary files is closed for others, and a project is an ordinary one. The
        // system takes away what the user does not give to new folders.
        #[cfg(unix)]
        unfinished.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o777));
        let unfinished = unfinished
            .tempdir_in(self.parent)
            .map_err(|error| PlaceProblem::from_system(self.parent, error))?;
        // The folder keeps its mark when it gets its name. Under that name it can be another one already.
        let mark = FolderMark::of(unfinished.path(), false);
        fs::write(unfinished.path().join(MARK), MARK_TEXT)
            .and_then(|()| self.write(unfinished.path(), &id, loader))
            .map_err(|error| PlaceProblem::from_system(self.parent, error))?;
        Ok((unfinished, mark))
    }

    fn write(&self, folder: &Path, id: &ProjectId, loader: &LoaderSource) -> io::Result<()> {
        let settings = id.new_file().into_bytes().into();
        let mut files = self.template.files(self.title, &self.name, loader);
        files.push((id::FILE, settings));
        for (path, bytes) in files {
            if path == INSTRUCTIONS && !self.instructions_for_ai {
                continue;
            }
            save(&folder.join(path), &bytes, Access::LikeOtherFiles).map_err(
                |error| match error {
                    SaveError::Folder { source, .. }
                    | SaveError::Lookup { source, .. }
                    | SaveError::Write { source, .. }
                    | SaveError::Replace { source, .. } => source,
                    SaveError::ReadOnly(_) => io::ErrorKind::PermissionDenied.into(),
                },
            )?;
        }
        Ok(())
    }
}

/// The folders above a project that did not exist. They go again when the project fails.
struct Above {
    made: Vec<PathBuf>,
}

impl Above {
    fn make(parent: &Path) -> Result<Self, PlaceProblem> {
        let missing = parent.ancestors().take_while(|folder| !folder.exists());
        let above = Self {
            made: missing.map(ToOwned::to_owned).collect(),
        };
        fs::create_dir_all(parent).map_err(|error| PlaceProblem::from_system(parent, error))?;
        Ok(above)
    }

    fn keep(mut self) {
        self.made.clear();
    }
}

impl Drop for Above {
    fn drop(&mut self) {
        for folder in &self.made {
            // Only an empty folder goes. Someone can have used it in the meantime.
            drop(fs::remove_dir(folder));
        }
    }
}

fn has_the_mark(folder: &Path) -> bool {
    let mark = folder.join(MARK);
    mark.symlink_metadata().is_ok_and(|found| found.is_file())
        // The computer can stop while this file is written.
        && fs::read(mark).is_ok_and(|text| MARK_TEXT.as_bytes().starts_with(&text))
}

/// Removes what a crash left while an earlier project was made.
fn remove_left_behind(parent: &Path) {
    // NOTE: our own design; a folder that stays takes little space and does no harm.
    let Ok(entries) = parent.read_dir() else {
        return;
    };
    for entry in entries.flatten() {
        let is_ours = entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(UNFINISHED.as_bytes());
        let found = entry.path().symlink_metadata();
        let is_old = found.is_ok_and(|found| {
            found.is_dir()
                && found
                    .modified()
                    .is_ok_and(|then| then.elapsed().is_ok_and(|age| age > LEFT_BEHIND))
        });
        if is_ours && is_old {
            drop(if has_the_mark(&entry.path()) {
                fs::remove_dir_all(entry.path())
            } else {
                // The computer can stop before the mark is there. This removes only an empty folder.
                fs::remove_dir(entry.path())
            });
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use super::*;
    use crate::create::templates;

    /// The last moment before the project gets its name is the one where all of it is there.
    #[test]
    fn a_crash_just_before_the_end_leaves_a_folder_that_is_removed_later()
    -> Result<(), Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        let templates = templates()?;
        let new = NewProject {
            title: "Game",
            name: ProjectName::new("game")?,
            parent: around.path(),
            template: templates.first().ok_or("no template")?,
            instructions_for_ai: true,
        };
        let left = new.prepare(&LoaderSource::Newest)?.0.keep();
        assert!(left.join("Cargo.toml").is_file());
        assert!(has_the_mark(&left));
        let created = new.create()?;
        let mark = created.root().folder().join(MARK);
        assert!(!mark.exists());
        Ok(())
    }

    /// On FAT and exFAT the system can give the number of a deleted folder to the next one.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_project_that_was_deleted_is_no_other_one() -> Result<(), Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        let game = around.path().join("game");
        fs::create_dir_all(&game)?;
        let mark = FolderMark::of(&game, true).ok_or("no mark")?;
        let created = Created {
            root: ProjectRoot::open(&game)?,
            folder: Some(mark.clone()),
        };
        assert!(created.is_marked(Some(&mark)) && !created.is_marked(None));
        fs::remove_dir(&game)?;
        let same_text = FolderMark::try_from(String::from(mark))?;
        assert!(!created.is_marked(Some(&same_text)));
        Ok(())
    }
}
