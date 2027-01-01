// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use wrensmith_process::{RequestError, Word};
use wrensmith_project::Foreign;

/// A command that only reads and says nothing for this long hangs, for example on a disk that is gone.
const LOOKING: Duration = Duration::from_mins(2);

/// The same for one with hooks, filters or a server. A hook can run all tests of a game.
const WORKING: Duration = Duration::from_hours(1);

/// The usual limit for an answer. A repository with 200,000 files says less.
const MOST: usize = 128 * 1024 * 1024;

/// Names a submodule that has another version, also when the project hides it with `ignore = all`.
///
/// <https://git-scm.com/docs/gitmodules#Documentation/gitmodules.txt-submoduleltnamegtignore>
pub(crate) const SUBMODULES_TOO: &str = "--ignore-submodules=none";

/// Holds the value of a setting for [`Order::not_into`].
const DIRTY: &str = "WRENSMITH_GIT_DIRTY";

/// One command of Git.
#[derive(Clone, Debug)]
pub(crate) struct Order {
    pub(super) words: Vec<Word>,
    pub(super) input: Vec<u8>,
    pub(super) environment: Vec<(&'static str, Word)>,
    /// How long it may say nothing.
    pub(super) patience: Duration,
    /// How much it may answer.
    pub(super) most: usize,
    /// Whether it changes something, so that hooks can run and questions can come.
    pub(super) works: bool,
}

impl Order {
    /// Describes a command that only reads.
    pub(crate) fn look(words: &[&'static str]) -> Self {
        Self {
            words: words.iter().copied().map(Word::fixed).collect(),
            input: Vec::new(),
            environment: Vec::new(),
            patience: LOOKING,
            most: MOST,
            works: false,
        }
    }

    /// Describes a command that changes something or talks to a server.
    pub(crate) fn work(words: &[&'static str]) -> Self {
        Self {
            patience: WORKING,
            works: true,
            ..Self::look(words)
        }
    }

    pub(crate) fn word(mut self, word: Word) -> Self {
        self.words.push(word);
        self
    }

    pub(crate) fn words(mut self, words: impl IntoIterator<Item = Word>) -> Self {
        self.words.extend(words);
        self
    }

    pub(crate) fn fixed(self, word: &'static str) -> Self {
        self.word(Word::fixed(word))
    }

    /// Lets Git work from another folder than the project, for a repository that begins above it.
    pub(crate) fn working_in(mut self, folder: &Path) -> Result<Self, RequestError> {
        let words = [Word::fixed("-C"), Word::path(folder)?];
        self.words.splice(0..0, words);
        Ok(self)
    }

    /// Lets Git not look into these submodules, whatever the project says about them.
    ///
    /// `--config-env` takes a name with any sign, and `-c` ends one at the first `=`.
    /// <https://git-scm.com/docs/git#Documentation/git.txt---config-envnameenvvar>
    pub(crate) fn not_into<'a>(mut self, names: impl IntoIterator<Item = &'a OsString>) -> Self {
        let words = names.into_iter().map(|name| {
            let mut setting = name.clone();
            setting.push(".ignore=");
            setting.push(DIRTY);
            Word::behind(
                "--config-env=submodule.",
                &Foreign::<OsString>::from(setting),
            )
        });
        self.words.splice(0..0, words);
        self.environment.push((DIRTY, Word::fixed("dirty")));
        self
    }

    /// Puts a name of its own before the entry that the command writes into the log of `HEAD`.
    ///
    /// <https://git-scm.com/docs/git#Documentation/git.txt-GITREFLOGACTION>
    pub(crate) fn named_in_the_log(mut self, name: &str) -> Result<Self, RequestError> {
        self = self.logged();
        let name = Word::name(&Foreign::<String>::from(name))?;
        self.environment.push(("GIT_REFLOG_ACTION", name));
        Ok(self)
    }

    /// Lets Git write into the log of `HEAD`, also when somebody switched that off.
    pub(crate) fn logged(mut self) -> Self {
        let words = [Word::fixed("-c"), Word::fixed("core.logAllRefUpdates=true")];
        self.words.splice(0..0, words);
        self
    }

    /// Sets a variable for the command.
    pub(crate) fn with(mut self, name: &'static str, value: Word) -> Self {
        self.environment.push((name, value));
        self
    }

    /// Gives the command something to read.
    pub(crate) fn input(mut self, input: Vec<u8>) -> Self {
        self.input = input;
        self
    }

    /// Limits the answer. The command ends when there is more.
    pub(crate) const fn most(mut self, bytes: usize) -> Self {
        self.most = bytes;
        self
    }

    /// Lets the command work on another index than that of the user.
    ///
    /// <https://git-scm.com/docs/git#Documentation/git.txt-GITINDEXFILE>
    pub(crate) fn with_index(mut self, file: &Path) -> Result<Self, RequestError> {
        self.environment.push(("GIT_INDEX_FILE", Word::path(file)?));
        Ok(self)
    }
}
