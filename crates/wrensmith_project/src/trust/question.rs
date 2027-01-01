// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use super::ai_files::{self, AiFile};
use super::git::{GitPlace, GitRefuses, Repository, User};
use super::id::{self, FoundId, hex};
use super::origin::Origin;
use super::programs::{self, ProgramSetting};
use super::proof::TrustEnded;
use super::{ADAPTERS, FolderMark, git};
use crate::Foreign;
use crate::folders::Folders;
use crate::look::budget::{Budget, TIME};
use crate::look::read::{self, WRITTEN};
use crate::look::{FileProblem, FileProblemKind, LocalCode, Look};
use wrensmith_place::{FolderNow, ProjectRoot};

/// The folders of the user whose settings do not belong to a project.
///
/// Many projects lie in the home folder, and Cargo reads `~/.cargo/config.toml` for them all.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OwnFolders {
    pub(super) home: Option<PathBuf>,
    cargo: Option<PathBuf>,
    /// Files with settings of Git for every project on this computer, in the order of Git. A missing
    /// one is no problem.
    pub(super) git: Vec<PathBuf>,
    pub(super) owner: User,
    /// Whether every disk counts as one whose marks say little.
    doubts_disks: bool,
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
            git.push(home.join(".config/git/config"));
            git.push(home.join(".gitconfig"));
        }
        Self {
            home,
            cargo,
            git,
            owner: User::default(),
            doubts_disks: false,
        }
    }

    /// Takes the files with settings of Git that Git itself names, in its order.
    ///
    /// Without this, the usual places count. Git can have others, such as the one that came with it, or
    /// what `GIT_CONFIG_GLOBAL` names. `wrensmith_build::files_of_git` asks Git for them.
    #[must_use]
    pub fn with_settings_of_git(mut self, files: Vec<PathBuf>) -> Self {
        self.git = files;
        self
    }

    /// Says that `sudo` started the app, from the variable `SUDO_UID`.
    ///
    /// Then Git also works in what belongs to that user, when the app runs as the administrator.
    #[must_use]
    pub fn started_with_sudo_by(mut self, user: u32) -> Self {
        self.owner = User::ThroughSudo(user);
        self
    }

    /// Makes everything belong to somebody else, as `GIT_TEST_ASSUME_DIFFERENT_OWNER` does for Git.
    ///
    /// It is for tests, and can only make the app stricter.
    #[must_use]
    pub fn owning_nothing(mut self) -> Self {
        self.owner = User::Nobody;
        self
    }

    /// Makes these files, folders and links belong to somebody else, and nothing below them.
    ///
    /// It is for tests, and can only make the app stricter.
    #[must_use]
    pub fn owning_all_but(mut self, others: Vec<PathBuf>) -> Self {
        if !matches!(self.owner, User::Nobody) {
            self.owner = User::AllBut(others);
        }
        self
    }

    /// Takes every disk for one whose marks say little, as those with FAT are.
    ///
    /// It is for tests, and can only make the app stricter.
    #[must_use]
    pub const fn doubting_disks(mut self) -> Self {
        self.doubts_disks = true;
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
    /// Settings that Cargo, `rustup` or `rust-analyzer` would read and we cannot, and adapters. As long as there is
    /// one, the project cannot be trusted, so say which and why.
    pub unreadable: Vec<FileProblem>,
    /// Every other file that could not be read.
    pub problems: Vec<FileProblem>,
    /// Whether there was too much to look at, so that something is missing from the lists.
    pub incomplete: bool,
    /// Whether the time was over before everything was seen. Nothing has to be wrong with the project then, so look
    /// again with more time.
    pub late: bool,
    /// Settings of Cargo, `rustup` and `rust-analyzer` that decide which programs start.
    pub program_settings: Vec<ProgramSetting>,
    /// Settings and hooks of Git that start programs.
    pub git_settings: Vec<ProgramSetting>,
    /// Why Git itself does not work in the repository of the project, such as another owner. As long as
    /// that is so, there is no proof for Git.
    pub git_refuses: Option<GitRefuses>,
    /// Files that AI tools read by themselves.
    pub ai_files: Vec<AiFile>,
    /// Whether the time was over before all of those were found. They start nothing by themselves, so a project that
    /// is trusted opens all the same. Tell the user.
    pub ai_files_late: bool,
    /// Adapters for AI tools, from [`ADAPTERS`]. Show the command of each.
    pub adapters: Vec<Foreign<PathBuf>>,
    /// The toolchain that the project asks `rustup` for, such as `1.97` or `nightly`.
    pub toolchain: Option<Foreign<String>>,
    /// How long the look could take. The proof gets as much, so what opens on a slow disk also builds there.
    pub(super) time: Duration,
    pub(super) own: OwnFolders,
    pub(super) id: FoundId,
    pub(super) fingerprint: String,
    /// The same for the settings of Git, or nothing when one of them cannot be read.
    pub(super) git: Option<String>,
    pub(super) folder: Option<FolderMark>,
}

/// How long the app can keep an answer about a project. Say so when it is not [`AnswerLasts::Always`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnswerLasts {
    /// Until the user takes it back, or something changes.
    Always,
    /// Until the app ends or the disk goes away. The disk says too little about itself to be known again, as
    /// most with FAT and exFAT, or those of a network.
    UntilTheDiskGoes,
    /// Until the app ends. The disk is one of those, and Linux can watch no more folders. So the app keeps the
    /// folder open, and the disk cannot be removed before.
    WhileItIsHeld,
    /// Not at all, because nothing tells the folder apart from another one. The project cannot be trusted
    /// on this disk. It can on another one.
    Never,
}

impl TrustQuestion {
    /// Says how long an answer would count.
    #[must_use]
    pub fn answer_lasts(&self) -> AnswerLasts {
        match &self.folder {
            Some(mark) if mark.lasts() => AnswerLasts::Always,
            Some(mark) if mark.keeps_the_disk() => AnswerLasts::WhileItIsHeld,
            Some(_) => AnswerLasts::UntilTheDiskGoes,
            None => AnswerLasts::Never,
        }
    }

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
        let is = |mark: &FolderMark| mark.now(root.folder()) == FolderNow::Same;
        let folder = FolderMark::of(root.folder(), own.doubts_disks);
        let programs = programs::read(&root, own, budget);
        let adapters = adapters(&root);
        let repository = git::look(&root, root.folder(), own, budget);
        let (ai_files, all_of_them) = ai_files::find(look, budget);
        // Everything above has to be about one folder, also when somebody moves folders meanwhile.
        let is_one = look.folder.as_ref().is_some_and(is) && folder.as_ref().is_some_and(is);
        Self {
            folder: folder.filter(|_| is_one),
            git: fingerprint_of_git(&repository),
            problems: look.problems.clone(),
            incomplete: look.incomplete || !all_of_them || budget.is_spent(),
            late: look.late || budget.is_late(),
            unreadable: programs
                .unreadable
                .into_iter()
                .chain(adapters.iter().filter_map(Adapter::problem))
                .collect(),
            origin: repository.origin,
            git_refuses: repository.refuses,
            git_settings: repository.programs,
            code: look.code.clone(),
            ai_files_late: !all_of_them && budget.is_late(),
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
            time: budget.time(),
            root,
        }
    }
}

/// More adapters than this are not read, so the folder counts as one that cannot be read.
const MOST_ADAPTERS: usize = 100;

struct Adapter {
    path: PathBuf,
    text: Result<String, FileProblemKind>,
}

impl Adapter {
    fn problem(&self) -> Option<FileProblem> {
        let kind = self.text.as_ref().err()?.clone();
        Some(FileProblem {
            file: self.path.clone().into(),
            kind,
        })
    }
}

fn adapters(root: &ProjectRoot) -> Vec<Adapter> {
    let folder = root.folder().join(ADAPTERS);
    if folder.symlink_metadata().is_err() {
        return Vec::new();
    }
    let mut problem = FileProblemKind::Unreadable(std::io::ErrorKind::Other);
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
    if files
        .as_ref()
        .is_some_and(|files| files.len() >= MOST_ADAPTERS)
    {
        problem = FileProblemKind::TooLarge;
    }
    let Some(files) = files.filter(|files| files.len() < MOST_ADAPTERS) else {
        return vec![Adapter {
            path: ADAPTERS.into(),
            text: Err(problem),
        }];
    };
    let mut adapters: Vec<Adapter> = files
        .into_iter()
        .map(|path| Adapter {
            // One that leads to nothing is none that can be read either.
            text: read::text(root, &path, WRITTEN)
                .and_then(|text| text.ok_or(FileProblemKind::Missing)),
            path,
        })
        .collect();
    adapters.sort_by(|one, other| one.path.cmp(&other.path));
    adapters
}

/// Calculates one value for everything that asks again when it changes.
///
/// It gives an error when a part of it cannot be read, or when the time was over.
pub(super) fn current_fingerprint(
    root: &ProjectRoot,
    own: &OwnFolders,
    time: Duration,
) -> Result<String, TrustEnded> {
    let programs = programs::read(root, own, &Budget::new(time, &|| true));
    let adapters = adapters(root);
    let is_known =
        programs.unreadable.is_empty() && adapters.iter().all(|adapter| adapter.text.is_ok());
    if is_known {
        return Ok(fingerprint(&programs.files, &adapters));
    }
    let kinds = programs.settings.iter().map(|setting| setting.kind);
    Err(if programs::is_only_late(kinds) {
        TrustEnded::TookTooLong
    } else {
        TrustEnded::Unreadable
    })
}

/// Calculates one value for everything that Git would start now, and says in which repository. `asked` is
/// the folder in the project where it would run.
///
/// It gives an error when a part of it cannot be read, or when Git itself would not work there.
pub(super) fn current_fingerprint_of_git(
    root: &ProjectRoot,
    asked: &Path,
    own: &OwnFolders,
    time: Duration,
) -> Result<(String, Option<GitPlace>), TrustEnded> {
    let repository = git::look(root, asked, own, &Budget::new(time, &|| true));
    if repository.refuses.is_some() {
        return Err(TrustEnded::GitRefuses);
    }
    let kinds = repository.programs.iter().map(|setting| setting.kind);
    if programs::is_only_late(kinds) {
        return Err(TrustEnded::TookTooLong);
    }
    let now = fingerprint_of_git(&repository).ok_or(TrustEnded::Unreadable)?;
    Ok((now, repository.place))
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
            Ok(text) => all.add(text.as_bytes()),
            Err(_) => all.add(b"unreadable"),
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
        all.add(text);
    }
    Some(hex(&all.0.finalize()))
}
