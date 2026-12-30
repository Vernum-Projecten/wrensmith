// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::{Component, Path};

use wrensmith_project::trust::TrustedProject;
use wrensmith_project::{PathError, ProjectRoot, readable};

use super::program::Which;
use super::{Folder, Program, Start, Word};

/// Is a command that a file of a project asks for, such as an adapter for an AI tool.
///
/// It cannot be started. Show it to the user, in full, with its [`Display`](fmt::Display)
/// form. When the user agrees, [`ProjectCommand::trusted`] turns it into a [`Start`].
#[derive(Clone)]
pub struct ProjectCommand {
    project: ProjectRoot,
    program: String,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
}

/// Says why a command of a project may not start.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NotTrusted {
    /// The user agreed to another command, or to one of another project.
    #[error("the user has not agreed to this command of the project")]
    NotAgreed,
    /// The program is a path that leaves the project, also through a link.
    #[error("the program of the project is not a name and not a file inside the project")]
    OutsideProject(#[source] PathError),
    /// A name in the environment is empty, or has a sign that cannot stand in one.
    #[error("the project asks for a variable with a name that cannot be used")]
    VariableName,
}

/// Two commands are the same when the same words would run in the same folder.
impl PartialEq for ProjectCommand {
    fn eq(&self, other: &Self) -> bool {
        // NOTE: the resolved folder is where the command runs and where its program is looked up.
        // The way in, such as a link, changes neither. A link that leads elsewhere later resolves
        // to another folder, so the user is asked again.
        self.project.folder() == other.project.folder()
            && self.program == other.program
            && self.arguments == other.arguments
            && self.environment == other.environment
    }
}

impl Eq for ProjectCommand {}

impl ProjectCommand {
    /// Takes over what a file in the project says.
    #[must_use]
    pub fn from_project(
        project: &ProjectRoot,
        program: String,
        arguments: Vec<String>,
        environment: Vec<(String, String)>,
    ) -> Self {
        Self {
            project: project.clone(),
            program,
            arguments,
            environment,
        }
    }

    /// Turns the command into a [`Start`] when the user agreed to exactly this command.
    ///
    /// The program is a name to look for in the user's `PATH`, or a path inside the project.
    ///
    /// # Errors
    ///
    /// Returns [`NotTrusted::NotAgreed`] when anything differs from what the user saw, and
    /// another [`NotTrusted`] when the command itself cannot be used.
    pub fn trusted(self, proof: &TrustProof) -> Result<Start, NotTrusted> {
        if !proof.agreed.contains(&self) {
            return Err(NotTrusted::NotAgreed);
        }
        let which = self.which()?;
        let folder = Folder::root(&self.project);
        let bad_name = |name: &str| name.is_empty() || name.contains(['=', '\0']);
        if self.environment.iter().any(|(name, _)| bad_name(name)) {
            return Err(NotTrusted::VariableName);
        }
        Ok(Start::of_trusted_project(
            Program::of_trusted_project(which),
            folder,
            self.arguments
                .into_iter()
                .map(Word::of_trusted_project)
                .collect(),
            self.environment
                .into_iter()
                .map(|(name, value)| (name.into(), Some(Word::of_trusted_project(value))))
                .collect(),
        ))
    }

    fn which(&self) -> Result<Which, NotTrusted> {
        let path = Path::new(&self.program);
        let mut parts = path.components();
        if let (Some(Component::Normal(name)), None) = (parts.next(), parts.next())
            && name == self.program.as_str()
        {
            return Ok(Which::Named(self.program.clone()));
        }
        // A full path is refused as well, also one that leads back into the project.
        if self.program.is_empty() || !path.is_relative() {
            return Err(NotTrusted::OutsideProject(PathError::Outside(path.into())));
        }
        let inside = self
            .project
            .resolve(path)
            .map_err(NotTrusted::OutsideProject)?;
        Ok(Which::At(readable(inside.absolute()).into_owned()))
    }
}

impl fmt::Display for ProjectCommand {
    /// Writes everything that would run, with signs that cannot be seen written out.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, value) in &self.environment {
            writeln!(f, "{}={value:?}", name.escape_debug())?;
        }
        write!(f, "{:?}", self.program)?;
        for argument in &self.arguments {
            write!(f, " {argument:?}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for ProjectCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectCommand")
            .field("project", &self.project.folder())
            .field("program", &self.program)
            .finish_non_exhaustive()
    }
}

/// Proves that the user saw commands of a project and agreed to them.
///
/// It holds the commands themselves. A file that changes after the question asks for a
/// command that is not in here, and that one does not start.
#[derive(Clone, Debug)]
pub struct TrustProof {
    agreed: Vec<ProjectCommand>,
}

impl TrustProof {
    /// Records that the user agreed to these commands after the app showed them.
    ///
    /// The commands come from the adapters that the trust prompt showed. `project` is the answer
    /// to it, and stops to hold when one of those files changes. A command of another project is
    /// left out, so it does not start.
    pub fn user_agreed_to(
        project: &TrustedProject,
        shown: impl IntoIterator<Item = ProjectCommand>,
    ) -> Self {
        let folder = project.root().folder();
        Self {
            agreed: shown
                .into_iter()
                .filter(|command| command.project.folder() == folder)
                .collect(),
        }
    }
}
