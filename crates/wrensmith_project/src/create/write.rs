// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::place::{self, PlaceProblem};
use super::template::{INSTRUCTIONS, Template};
use super::{NameError, ProjectName};
use crate::path::{PathError, ProjectRoot};
use crate::save::{Access, SaveError, move_folder, save};
use crate::trust::id::{self, ProjectId};

/// The start of the name of a folder in which a project is being made.
const UNFINISHED: &str = ".wrensmith-new-";

/// A file in such a folder that says that it is ours. Only a folder with it is ever removed.
const MARK: &str = ".wrensmith-unfinished";

/// What stands in that file.
const MARK_TEXT: &str =
    "Wrensmith makes a new project in this folder. When it is still here after an hour, making it
failed, and Wrensmith removes this folder.
";

/// How old such a folder is when it can only come from a crash. Making one takes a moment.
const LEFT_BEHIND: Duration = Duration::from_hours(1);

/// What the user chose for a new project.
#[derive(Clone, Debug)]
pub struct NewProject<'a> {
    /// The name of the project and of its folder.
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
}

impl Created {
    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        &self.root
    }
}

/// Why a project was not made. Nothing of it is left.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CreateError {
    /// The name cannot be used.
    #[error(transparent)]
    Name(#[from] NameError),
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
        let folder = self.check()?;
        let id = ProjectId::new().map_err(CreateError::Random)?;
        let made = Above::make(self.parent)?;
        remove_left_behind(self.parent);
        // Dropping it removes everything in it.
        let mut unfinished = tempfile::Builder::new();
        unfinished.prefix(UNFINISHED);
        // A folder for temporary files is closed for others, and a project is an ordinary one. The
        // system takes away what the user does not give to new folders.
        #[cfg(unix)]
        unfinished.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o777));
        let unfinished = unfinished
            .tempdir_in(self.parent)
            .map_err(|error| PlaceProblem::from_system(self.parent, error))?;
        let mark = unfinished.path().join(MARK);
        fs::write(&mark, MARK_TEXT)
            .and_then(|()| self.write(unfinished.path(), &id))
            // Without the mark nobody removes the folder any more, so that comes last.
            .and_then(|()| fs::remove_file(&mark))
            .map_err(|error| PlaceProblem::from_system(self.parent, error))?;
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
        Ok(Created {
            root: ProjectRoot::open(&folder)?,
        })
    }

    fn write(&self, folder: &Path, id: &ProjectId) -> io::Result<()> {
        let settings = id.new_file().into_bytes().into();
        let mut files = self.template.files(&self.name);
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
        && fs::read(mark).is_ok_and(|text| text == MARK_TEXT.as_bytes())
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
        if is_ours && is_old && has_the_mark(&entry.path()) {
            drop(fs::remove_dir_all(entry.path()));
        }
    }
}
