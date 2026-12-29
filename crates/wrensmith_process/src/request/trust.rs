// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::{Component, Path, PathBuf};

use super::program::Which;
use super::{Folder, Program, Start, Word};

/// Is a command that a file of a project asks for, such as an adapter for an AI tool.
///
/// It cannot be started. Show it to the user, in full, with its [`Display`](fmt::Display)
/// form. When the user agrees, [`ProjectCommand::trusted`] turns it into a [`Start`].
#[derive(Clone, PartialEq, Eq)]
pub struct ProjectCommand {
    project: PathBuf,
    program: String,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
}

/// Says why a command of a project may not start.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotTrusted {
    /// The user agreed to another command, or to one of another project.
    #[error("the user has not agreed to this command of the project")]
    NotAgreed,
    /// The program is a path that leaves the project.
    #[error("the program {0} of the project is not a name and not a file inside the project")]
    OutsideProject(String),
    /// The project has no full path.
    #[error("{} is not a full path", .0.display())]
    NotAbsolute(PathBuf),
    /// A name in the environment is empty, or has a sign that cannot stand in one.
    #[error("the project asks for a variable with a name that cannot be used")]
    VariableName,
}

impl ProjectCommand {
    /// Takes over what a file in the project says.
    #[must_use]
    pub fn from_project(
        project: &Path,
        program: String,
        arguments: Vec<String>,
        environment: Vec<(String, String)>,
    ) -> Self {
        Self {
            project: project.into(),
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
        let folder = Folder::project(&self.project)
            .map_err(|_not_absolute| NotTrusted::NotAbsolute(self.project.clone()))?;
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
        let parts: Vec<_> = path.components().collect();
        let plain = |part: &Component<'_>| matches!(part, Component::Normal(_) | Component::CurDir);
        match parts.as_slice() {
            [Component::Normal(name)] if *name == self.program.as_str() => {
                Ok(Which::Named(self.program.clone()))
            }
            [_, _, ..] if parts.iter().all(plain) => Ok(Which::At(self.project.join(path))),
            _ => Err(NotTrusted::OutsideProject(self.program.clone())),
        }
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
            .field("project", &self.project)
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
    /// Call this only from the answer to the trust prompt, or with what was stored outside
    /// the project after an earlier answer.
    pub fn user_agreed_to(shown: impl IntoIterator<Item = ProjectCommand>) -> Self {
        Self {
            agreed: shown.into_iter().collect(),
        }
    }
}
