// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_project::trust::{GitPlace, TrustEnded, TrustedGit, TrustedProject};
use wrensmith_project::{PathError, ProjectRoot, readable};

use super::word::RequestError;

/// Is the folder that a program runs in.
///
/// A folder of a project also says where programs are never looked for.
///
/// Git is known by its name. A link with another name and `git -C` from elsewhere are not noticed, and
/// only our own code or a command that the user agreed to can do that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    path: PathBuf,
    project: Option<PathBuf>,
    git: ForGit,
}

/// Says whether Git may run in the folder of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ForGit {
    /// Nobody was asked about Git.
    No,
    /// Only the one command that makes a repository, which `Start` writes itself.
    NewRepository(Box<TrustedProject>),
    /// The user agreed to what Git starts there. The folder is the real one.
    Proof(Box<TrustedGit>, PathBuf),
}

/// What a check found about Git, just before a program starts.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Checked {
    /// Git has nothing to do with this folder.
    NotForGit,
    /// It makes a new repository here.
    NewRepository,
    /// It works in this repository, or finds none.
    In(Option<GitPlace>),
}

/// Says why Git may not run in the folder of a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NotForGit {
    /// The folder came without the proof for Git, from [`Folder::project_with_git`].
    #[error("Git needs a proof of its own to run in a project")]
    NoProof,
    /// The settings or hooks of Git are others than those that the user agreed to.
    #[error(transparent)]
    Ended(#[from] TrustEnded),
}

impl Folder {
    /// Runs the program in the root of a project.
    ///
    /// Many programs read settings from the folder that they run in, and Cargo and Git start
    /// others that such a setting names. So this asks for the proof that the user trusts it.
    ///
    /// Git does not start in this folder. It needs [`Folder::project_with_git`].
    #[must_use]
    pub fn project(project: &TrustedProject) -> Self {
        Self::root(project.root())
    }

    /// Runs the program in a folder inside a project.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Outside`] when the folder leaves the project, also through a link,
    /// and another [`PathError`] when the system cannot tell.
    pub fn inside_project(project: &TrustedProject, folder: &Path) -> Result<Self, PathError> {
        let root = project.root();
        Ok(Self::of(root, root.resolve(folder)?.absolute()))
    }

    /// Runs Git in the root of a project, or a program that starts Git by itself, such as `gh`.
    ///
    /// The settings and hooks of Git are compared with those that the user saw, shortly before the
    /// program starts. Git itself also gets told which repository it is, with `GIT_DIR` and
    /// `GIT_WORK_TREE`, unless the [`Start`](super::Start) names another one. Another program does not
    /// get these, because it can work in more than one repository.
    #[must_use]
    pub fn project_with_git(git: &TrustedGit) -> Self {
        Self::with_git(git, git.root().folder())
    }

    /// Runs such a program in a folder inside a project.
    ///
    /// It does not start when another repository lies between that folder and the project.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Folder::inside_project`].
    pub fn inside_project_with_git(git: &TrustedGit, folder: &Path) -> Result<Self, PathError> {
        let folder = git.root().resolve(folder)?;
        Ok(Self::with_git(git, folder.absolute()))
    }

    fn with_git(git: &TrustedGit, folder: &Path) -> Self {
        Self {
            git: ForGit::Proof(Box::new(git.clone()), folder.into()),
            ..Self::of(git.root(), folder)
        }
    }

    pub(super) fn for_a_new_repository(project: &TrustedProject) -> Self {
        Self {
            git: ForGit::NewRepository(Box::new(project.clone())),
            ..Self::project(project)
        }
    }

    /// Checks the proof for Git. Call it just before the program starts.
    pub(crate) fn check_git(&self, runs_git: bool) -> Result<Checked, NotForGit> {
        match &self.git {
            ForGit::Proof(git, folder) => {
                let place = git.place_for(folder)?;
                Ok(if runs_git {
                    Checked::In(place)
                } else {
                    Checked::NotForGit
                })
            }
            ForGit::No if runs_git && self.project.is_some() => Err(NotForGit::NoProof),
            ForGit::No => Ok(Checked::NotForGit),
            ForGit::NewRepository(project) if project.refuses_a_repository().is_some() => {
                Err(TrustEnded::GitRefuses.into())
            }
            ForGit::NewRepository(_) => Ok(Checked::NewRepository),
        }
    }

    /// Runs the program in a folder that belongs to no project.
    ///
    /// The compiler cannot see whether that is true. For a folder of a project use
    /// [`Folder::project`], which asks for the proof of trust.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] when the path is not a full one.
    pub fn elsewhere(path: &Path) -> Result<Self, RequestError> {
        if path.is_absolute() {
            Ok(Self {
                path: path.into(),
                project: None,
                git: ForGit::No,
            })
        } else {
            Err(RequestError::NotAbsolute(path.into()))
        }
    }

    /// For a command of a project, which has a proof of its own.
    pub(super) fn root(root: &ProjectRoot) -> Self {
        Self::of(root, root.folder())
    }

    fn of(root: &ProjectRoot, folder: &Path) -> Self {
        Self {
            path: readable(folder).into_owned(),
            project: Some(root.folder().into()),
            git: ForGit::No,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn project_root(&self) -> Option<&Path> {
        self.project.as_deref()
    }
}
