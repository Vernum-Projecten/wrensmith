// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use super::ai_files::{self, AiFile};
use super::git::{GitPlace, Repository};
use super::id::{self, FoundId, hex};
use super::origin::Origin;
use super::programs::{self, ProgramSetting};
use super::{ADAPTERS, git, identity};
use crate::Foreign;
use crate::folders::Folders;
use crate::look::budget::{Budget, TIME};
use crate::look::read::{self, WRITTEN};
use crate::look::{FileProblem, LocalCode, Look};
use crate::path::ProjectRoot;

/// The folders of the user whose settings do not belong to a project.
///
/// Many projects lie in the home folder, and Cargo reads `~/.cargo/config.toml` for them all.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OwnFolders {
    pub(super) home: Option<PathBuf>,
    cargo: Option<PathBuf>,
    /// Files with settings of Git for every project on this computer. A missing one is no problem.
    pub(super) git: Vec<PathBuf>,
}

impl OwnFolders {
    /// Takes the home folder of the user, and `CARGO_HOME` when that variable is set.
    #[must_use]
    pub fn of(folders: &Folders, cargo_home: Option<&Path>) -> Self {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_missing| path.into());
        let home = folders.home().map(real);
        let cargo = cargo_home
            .map(real)
            .or_else(|| Some(real(&home.as_ref()?.join(".cargo"))));
        // https://git-scm.com/docs/git-config#FILES
        let mut git = Vec::new();
        if cfg!(unix) {
            git.push("/etc/gitconfig".into());
        }
        if let Some(home) = &home {
            git.push(home.join(".gitconfig"));
            git.push(home.join(".config/git/config"));
        }
        Self { home, cargo, git }
    }

    /// Adds a file with settings of Git, such as the one that `GIT_CONFIG_GLOBAL` names, or
    /// `git/config` in the folder that `XDG_CONFIG_HOME` names.
    ///
    /// Its folder for hooks can lie in a project, and then the question about trust shows them.
    #[must_use]
    pub fn with_settings_of_git(mut self, file: PathBuf) -> Self {
        self.git.push(file);
        self
    }

    pub(super) fn is_the_users_cargo(&self, folder: &Path) -> bool {
        self.cargo.as_deref().is_some_and(|cargo| {
            cargo == folder || folder.canonicalize().is_ok_and(|folder| cargo == folder)
        })
    }
}

/// What the user sees before the answer.
///
/// All texts in it come from the project. Show their [`Display`](std::fmt::Display) form, and never
/// as a link or a format.
#[derive(Clone, Debug)]
pub struct TrustQuestion {
    /// The folder.
    pub root: ProjectRoot,
    /// Where it came from, as far as it says.
    pub origin: Origin,
    /// The code of the project that runs while Cargo builds it. Ask [`LocalCode::runs`] before you say
    /// that there is none.
    pub code: LocalCode,
    /// Settings that Cargo, `rustup` or `rust-analyzer` would read and we cannot. As long as there is
    /// one, the project cannot be trusted, so say which and why.
    pub unreadable: Vec<FileProblem>,
    /// Every other file that could not be read.
    pub problems: Vec<FileProblem>,
    /// Whether there was too much to look at, so that something is missing from the lists.
    pub incomplete: bool,
    /// Settings of Cargo, `rustup` and `rust-analyzer` that decide which programs start.
    pub program_settings: Vec<ProgramSetting>,
    /// Settings and hooks of Git that start programs.
    pub git_settings: Vec<ProgramSetting>,
    /// Files that AI tools read by themselves.
    pub ai_files: Vec<AiFile>,
    /// Adapters for AI tools, from [`ADAPTERS`]. Show the command of each.
    pub adapters: Vec<Foreign<PathBuf>>,
    /// The toolchain that the project asks `rustup` for, such as `1.97` or `nightly`.
    pub toolchain: Option<Foreign<String>>,
    pub(super) own: OwnFolders,
    pub(super) id: FoundId,
    pub(super) fingerprint: String,
    /// The same for the settings of Git, or nothing when one of them cannot be read.
    pub(super) git: Option<String>,
    pub(super) folder: Option<String>,
}

impl TrustQuestion {
    /// Gathers everything that the user has to know. It reads files and runs nothing.
    ///
    /// After ten seconds it stops. What it did not reach counts as a file that cannot be read.
    #[must_use]
    pub fn about(look: &Look, own: &OwnFolders) -> Self {
        Self::within(look, own, &Budget::new(TIME, &|| true))
    }

    /// Gathers the same as [`TrustQuestion::about`], for at most this time and only as long as
    /// `goes_on` says so.
    ///
    /// It asks `goes_on` before each file and setting, so that has to answer at once. Nothing comes
    /// back when it said no.
    #[must_use]
    pub fn about_while(
        look: &Look,
        own: &OwnFolders,
        time: Duration,
        goes_on: &dyn Fn() -> bool,
    ) -> Option<Self> {
        let budget = Budget::new(time, goes_on);
        let question = Self::within(look, own, &budget);
        (!budget.is_stopped()).then_some(question)
    }

    fn within(look: &Look, own: &OwnFolders, budget: &Budget<'_>) -> Self {
        let root = look.root.clone();
        let programs = programs::read(&root, own, budget);
        let adapters = adapters(&root);
        let repository = git::look(&root, own, budget);
        let (ai_files, all_of_them) = ai_files::find(look, budget);
        Self {
            folder: identity::of(root.folder()),
            git: fingerprint_of_git(&repository),
            problems: look.problems.clone(),
            incomplete: look.incomplete || !all_of_them || budget.is_spent(),
            unreadable: programs.unreadable,
            origin: repository.origin,
            git_settings: repository.programs,
            code: look.code.clone(),
            ai_files,
            fingerprint: fingerprint(&programs.files, &adapters),
            program_settings: programs.settings,
            adapters: adapters
                .into_iter()
                .map(|adapter| adapter.path.into())
                .collect(),
            toolchain: programs.toolchain.map(Foreign::from),
            id: id::read(&root),
            own: own.clone(),
            root,
        }
    }
}

/// More adapters than this are not read, so the folder counts as one that cannot be read.
const MOST_ADAPTERS: usize = 100;

struct Adapter {
    path: PathBuf,
    /// The text, or nothing when it cannot be read.
    text: Option<String>,
}

fn adapters(root: &ProjectRoot) -> Vec<Adapter> {
    let folder = root.folder().join(ADAPTERS);
    if folder.symlink_metadata().is_err() {
        return Vec::new();
    }
    let entries = root.resolve(ADAPTERS).ok();
    let entries = entries.and_then(|folder| folder.absolute().read_dir().ok());
    let files: Option<Vec<PathBuf>> = entries.map(|entries| {
        entries
            .flatten()
            .map(|entry| Path::new(ADAPTERS).join(entry.file_name()))
            .filter(|path| path.extension().is_some_and(|end| end == "toml"))
            .take(MOST_ADAPTERS)
            .collect()
    });
    let Some(files) = files.filter(|files| files.len() < MOST_ADAPTERS) else {
        return vec![Adapter {
            path: ADAPTERS.into(),
            text: None,
        }];
    };
    let mut adapters: Vec<Adapter> = files
        .into_iter()
        .map(|path| Adapter {
            text: read::text(root, &path, WRITTEN).ok().flatten(),
            path,
        })
        .collect();
    adapters.sort_by(|one, other| one.path.cmp(&other.path));
    adapters
}

/// Calculates one value for everything that asks again when it changes, or says that a part of it
/// cannot be read.
pub(super) fn current_fingerprint(root: &ProjectRoot, own: &OwnFolders) -> Option<String> {
    let programs = programs::read(root, own, &Budget::new(TIME, &|| true));
    programs
        .unreadable
        .is_empty()
        .then(|| fingerprint(&programs.files, &adapters(root)))
}

/// Calculates one value for everything that Git would start now, and says in which repository. Nothing
/// comes back when a part of it cannot be read.
pub(super) fn current_fingerprint_of_git(
    root: &ProjectRoot,
    own: &OwnFolders,
) -> Option<(String, Option<GitPlace>)> {
    let repository = git::look(root, own, &Budget::new(TIME, &|| true));
    Some((fingerprint_of_git(&repository)?, repository.place))
}

/// Joins texts to one value. The length keeps two texts apart from one that has both.
struct Joined(Sha256);

impl Joined {
    fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes.len().to_string());
        self.0.update(b":");
        self.0.update(bytes);
    }
}

fn fingerprint(files: &[(PathBuf, String)], adapters: &[Adapter]) -> String {
    let mut all = Joined(Sha256::new());
    for (path, text) in files {
        all.add(b"file");
        all.add(path.as_os_str().as_encoded_bytes());
        all.add(text.as_bytes());
    }
    for adapter in adapters {
        all.add(b"adapter");
        all.add(adapter.path.as_os_str().as_encoded_bytes());
        match &adapter.text {
            Some(text) => all.add(text.as_bytes()),
            None => all.add(b"unreadable"),
        }
    }
    hex(&all.0.finalize())
}

fn fingerprint_of_git(repository: &Repository) -> Option<String> {
    if !repository.is_known() {
        return None;
    }
    let mut all = Joined(Sha256::new());
    // The system lists the files of a folder in any order.
    let mut settings: Vec<&ProgramSetting> = repository.programs.iter().collect();
    settings.sort();
    for setting in settings {
        all.add(b"setting");
        all.add(setting.file.raw().as_os_str().as_encoded_bytes());
        all.add(setting.key.raw().as_bytes());
        all.add(setting.value.raw().as_bytes());
    }
    let mut outside: Vec<_> = repository.outside.iter().collect();
    outside.sort();
    for (path, text) in outside {
        all.add(b"outside");
        all.add(path.as_os_str().as_encoded_bytes());
        all.add(text.as_bytes());
    }
    Some(hex(&all.0.finalize()))
}
