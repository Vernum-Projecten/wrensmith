// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;

use wrensmith_project::trust::TrustedProject;

use super::{Folder, Program, Word};
use crate::launch::{Input, Output};

/// Says who decided what a [`Start`] runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecidedBy {
    /// Our own code, with the choices of the user filled in.
    TheApp,
    /// A command of a project, after the user agreed to exactly this one.
    TrustedProject,
}

/// Describes one program to start.
///
/// Without more, the program gets no input and its output is thrown away.
#[derive(Clone, Debug)]
#[must_use = "it starts nothing until `Programs::start`"]
pub struct Start {
    pub(crate) program: Program,
    pub(crate) arguments: Vec<Word>,
    pub(crate) folder: Folder,
    /// A name without a value is taken away.
    pub(crate) environment: Vec<(OsString, Option<Word>)>,
    pub(crate) input: Input,
    pub(crate) output: Output,
    pub(crate) errors: Output,
    decided_by: DecidedBy,
}

impl Start {
    /// Describes a program without arguments.
    pub fn new(program: Program, folder: Folder) -> Self {
        Self {
            program,
            arguments: Vec::new(),
            folder,
            environment: Vec::new(),
            input: Input::Nothing,
            output: Output::Ignore,
            errors: Output::Ignore,
            decided_by: DecidedBy::TheApp,
        }
    }

    /// Describes `git init` for a project that lies in no repository.
    ///
    /// There are no settings or hooks of Git yet, so this is the one command that needs no proof for
    /// Git. Nobody outside this crate gets it, because another argument could bring hooks along.
    pub(crate) fn new_repository(project: &TrustedProject) -> Self {
        const MOST: usize = 256 * 1024;
        let folder = Folder::for_a_new_repository(project);
        Self::new(Program::named("git"), folder)
            .argument(Word::fixed("init"))
            .argument(Word::fixed("--quiet"))
            // Git translates what it says.
            .set("LC_ALL", Word::fixed("C"))
            .output(Output::Keep { bytes: MOST })
            .errors(Output::Keep { bytes: MOST })
    }

    pub(super) fn of_trusted_project(
        program: Program,
        folder: Folder,
        arguments: Vec<Word>,
        environment: Vec<(OsString, Option<Word>)>,
    ) -> Self {
        Self {
            arguments,
            environment,
            decided_by: DecidedBy::TrustedProject,
            ..Self::new(program, folder)
        }
    }

    /// Adds one argument. The program gets it as it is, no shell reads it.
    pub fn argument(mut self, word: Word) -> Self {
        self.arguments.push(word);
        self
    }

    /// Adds arguments in their order.
    pub fn arguments(mut self, words: impl IntoIterator<Item = Word>) -> Self {
        self.arguments.extend(words);
        self
    }

    /// Sets a variable in the environment of the program.
    pub fn set(mut self, name: &'static str, value: Word) -> Self {
        self.environment.push((name.into(), Some(value)));
        self
    }

    /// Takes a variable out of the environment of the program.
    pub fn unset(mut self, name: &'static str) -> Self {
        self.environment.push((name.into(), None));
        self
    }

    /// Says what the program can read.
    pub fn input(mut self, input: Input) -> Self {
        self.input = input;
        self
    }

    /// Says what happens with the output.
    pub fn output(mut self, output: Output) -> Self {
        self.output = output;
        self
    }

    /// Says what happens with the messages on the error output.
    pub fn errors(mut self, errors: Output) -> Self {
        self.errors = errors;
        self
    }

    /// Says who decided what this runs.
    #[must_use]
    pub fn decided_by(&self) -> DecidedBy {
        self.decided_by
    }
}
