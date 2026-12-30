// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::ai_files::{self, AiFile};
use super::id::{self, FoundId, hex};
use super::origin::Origin;
use super::programs::{self, ProgramSetting, Programs};
use super::{ADAPTERS, git};
use crate::folders::Folders;
use crate::look::read::{self, WRITTEN};
use crate::look::{LocalCode, Look};
use crate::path::ProjectRoot;

/// The folders of the user whose settings do not belong to a project.
///
/// Many projects lie in the home folder, and Cargo reads `~/.cargo/config.toml` for them all.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OwnFolders {
    pub(super) home: Option<PathBuf>,
    cargo: Option<PathBuf>,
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
        Self { home, cargo }
    }

    pub(super) fn is_the_users_cargo(&self, folder: &Path) -> bool {
        self.cargo.as_deref().is_some_and(|cargo| {
            cargo == folder || folder.canonicalize().is_ok_and(|folder| cargo == folder)
        })
    }
}

/// What the user sees before the answer.
///
/// All texts in it come from the project. Show them as they are and never as a link or a format.
#[derive(Clone, Debug)]
pub struct TrustQuestion {
    /// The folder.
    pub root: ProjectRoot,
    /// Where it came from, as far as it says.
    pub origin: Origin,
    /// The code of the project that runs while Cargo builds it.
    pub code: LocalCode,
    /// Settings of Cargo, `rustup` and `rust-analyzer` that decide which programs start.
    pub program_settings: Vec<ProgramSetting>,
    /// Settings and hooks of Git that start programs.
    pub git_settings: Vec<ProgramSetting>,
    /// Files that AI tools read by themselves.
    pub ai_files: Vec<AiFile>,
    /// Adapters for AI tools, from [`ADAPTERS`]. Show the command of each.
    pub adapters: Vec<PathBuf>,
    /// The toolchain that the project asks `rustup` for, such as `1.97` or `nightly`.
    pub toolchain: Option<String>,
    pub(super) own: OwnFolders,
    pub(super) id: FoundId,
    pub(super) fingerprint: String,
}

impl TrustQuestion {
    /// Gathers everything that the user has to know. It reads files and runs nothing.
    #[must_use]
    pub fn about(look: &Look, own: &OwnFolders) -> Self {
        let root = look.root.clone();
        let programs = programs::read(&root, own);
        let adapters = adapters(&root);
        let repository = git::look(&root, own);
        Self {
            origin: repository.origin,
            git_settings: repository.programs,
            code: look.code.clone(),
            ai_files: ai_files::find(look, &look.packages),
            fingerprint: fingerprint(&programs, &adapters),
            program_settings: programs.settings,
            adapters: adapters.into_iter().map(|adapter| adapter.path).collect(),
            toolchain: programs.toolchain,
            id: id::read(&root),
            own: own.clone(),
            root,
        }
    }
}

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
    let Some(entries) = entries.and_then(|folder| folder.absolute().read_dir().ok()) else {
        return vec![Adapter {
            path: ADAPTERS.into(),
            text: None,
        }];
    };
    let mut adapters: Vec<Adapter> = entries
        .flatten()
        .map(|entry| Path::new(ADAPTERS).join(entry.file_name()))
        .filter(|path| path.extension().is_some_and(|end| end == "toml"))
        .map(|path| Adapter {
            text: read::text(root, &path, WRITTEN).ok().flatten(),
            path,
        })
        .collect();
    adapters.sort_by(|one, other| one.path.cmp(&other.path));
    adapters
}

/// Calculates one value for everything that asks again when it changes.
pub(super) fn current_fingerprint(root: &ProjectRoot, own: &OwnFolders) -> String {
    fingerprint(&programs::read(root, own), &adapters(root))
}

fn fingerprint(programs: &Programs, adapters: &[Adapter]) -> String {
    let mut hash = Sha256::new();
    // The length keeps two texts apart from one that has both.
    let mut add = |bytes: &[u8]| {
        hash.update(bytes.len().to_string());
        hash.update(b":");
        hash.update(bytes);
    };
    for setting in &programs.settings {
        add(b"setting");
        add(setting.file.as_os_str().as_encoded_bytes());
        add(setting.key.as_bytes());
        add(setting.value.as_bytes());
    }
    for adapter in adapters {
        add(b"adapter");
        add(adapter.path.as_os_str().as_encoded_bytes());
        match &adapter.text {
            Some(text) => add(text.as_bytes()),
            None => add(b"unreadable"),
        }
    }
    hex(&hash.finalize())
}
