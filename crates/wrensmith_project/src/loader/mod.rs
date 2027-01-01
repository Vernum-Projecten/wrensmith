// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The library that reads the scenes in a game, until Bevy does that itself.
//!
//! A game gets one line in its `Cargo.toml`, and one that adds the plugin. [`propose`] finds where both
//! go and changes nothing. Show the person the [`Proposal`], and call [`Proposal::write`] after a yes.
//!
//! [`library`] says whether the line of a game fits this Wrensmith, and what a newer one would change.

mod change;
mod code;
pub(crate) mod dependency;
mod lines;
#[cfg(test)]
mod tests;
mod version;

use std::io;
use std::path::{Path, PathBuf};

use semver::Version;

use crate::look::budget::{Budget, TIME};
use crate::look::read::{self, FileProblemKind};
use crate::look::{Game, Support};
use crate::save::{Access, SaveError, Saving, save_if};
use wrensmith_place::ProjectRoot;

pub use lines::{ChangedLine, LineKind};
pub use version::{Library, library};

/// The name of the crate.
pub const CRATE: &str = "wrensmith_loader";

/// The line that a game has for it, without the space before it.
pub const PLUGIN: &str = ".add_plugins(wrensmith_loader::BsnPlugin)";

/// The repository with it, until it is on crates.io.
const REPOSITORY: &str = "https://github.com/Vernum-Projecten/wrensmith";

/// No file of code that a person writes is larger.
const LARGEST: u64 = 4 * 1024 * 1024;

/// Where a game gets the library from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoaderSource {
    /// The repository, as it was at a version of Wrensmith.
    Release(Version),
    /// The newest state of the repository, for a Wrensmith that is not released.
    Newest,
    /// A folder on this computer, for tests.
    Folder(PathBuf),
}

impl LoaderSource {
    /// Returns the one that belongs to this Wrensmith.
    #[must_use]
    pub fn of_this_version() -> Self {
        let version: Option<Version> = env!("CARGO_PKG_VERSION").parse().ok();
        match version {
            Some(version) if version != Version::new(0, 0, 0) => Self::Release(version),
            _ => Self::Newest,
        }
    }
}

/// What a game needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wish {
    /// Its Bevy cannot read scenes, so it needs the library.
    Add,
    /// Its Bevy reads them itself, so the library goes.
    Remove,
}

impl Wish {
    /// Returns what the Bevy of a game asks for, or nothing when nobody can say it.
    #[must_use]
    pub const fn of(game: &Game) -> Option<Self> {
        match game.bevy.support {
            Support::Supported | Support::TestVersion | Support::NotPublished => Some(Self::Add),
            Support::TooNew => Some(Self::Remove),
            Support::TooOld | Support::PartsOnly | Support::Unknown => None,
        }
    }
}

/// What would change in a project.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Proposal {
    /// The files, in the order in which they are written.
    pub changes: Vec<TextChange>,
    /// What the person has to do, because the place in the code is not clear.
    pub by_hand: Vec<ByHand>,
}

/// A file with its text of now and its new one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextChange {
    /// The file, seen from the folder of the project.
    pub file: PathBuf,
    /// What it says now.
    pub before: String,
    /// What it would say.
    pub after: String,
}

/// Something that only the person can do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ByHand {
    /// Add [`PLUGIN`] behind the plugins of Bevy.
    AddPlugin,
    /// Take the plugin out of the code. These files name the library.
    RemovePlugin(Vec<PathBuf>),
}

/// Why nothing can be proposed.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ProposeError {
    /// A file of the project cannot be read.
    #[error("{} cannot be read: {problem}", .file.display())]
    File {
        /// The file, seen from the folder of the project.
        file: PathBuf,
        /// What is wrong with it.
        problem: FileProblemKind,
    },
    /// The project has too much code to look at.
    #[error("there is too much code to look at")]
    TooMuch,
}

/// Why a proposal was not written, or only a part of it.
#[derive(Debug, thiserror::Error)]
#[error("{} was not written", .file.display())]
pub struct WriteError {
    /// The file, seen from the folder of the project.
    pub file: PathBuf,
    /// The files that have their new text already.
    pub written: Vec<PathBuf>,
    /// The reason.
    #[source]
    pub reason: WriteProblem,
}

/// Why a file was not written.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteProblem {
    /// It says something else than when the person saw the proposal. Propose again.
    #[error("it changed in the meantime")]
    Changed,
    /// The place is no longer in the project.
    #[error("its place is not in the project")]
    Place,
    /// The system did not save it.
    #[error(transparent)]
    Save(#[from] SaveError),
}

/// Finds what has to change so that a game has the library, or no longer has it.
///
/// It reads the code of the game, so call it in a background task. A proposal without changes and
/// without something for the person says that everything is right already.
///
/// # Errors
///
/// Returns a [`ProposeError`] when a file cannot be read.
pub fn propose(
    root: &ProjectRoot,
    game: &Game,
    wish: Wish,
    source: &LoaderSource,
) -> Result<Proposal, ProposeError> {
    let manifest = game.manifest.relative();
    let folder = manifest.parent().unwrap_or(Path::new(""));
    let code = read_code(root, folder)?;
    let mut proposal = Proposal::default();
    let text = read_text(root, manifest)?.ok_or_else(|| ProposeError::File {
        file: manifest.to_owned(),
        problem: FileProblemKind::Missing,
    })?;
    let change_manifest = |change: Option<String>| {
        change.map(|after| TextChange {
            file: manifest.to_owned(),
            before: text.clone(),
            after,
        })
    };
    let broken = |problem| ProposeError::File {
        file: manifest.to_owned(),
        problem,
    };
    let library = dependency::name_in_code(&text);
    match wish {
        Wish::Add => {
            let added = dependency::add(&text, source).map_err(broken)?;
            proposal.changes.extend(change_manifest(added));
            match code::add(&code, &library) {
                code::Added::Already => {}
                code::Added::Here(change) => proposal.changes.push(change),
                code::Added::Unclear => proposal.by_hand.push(ByHand::AddPlugin),
            }
        }
        Wish::Remove => {
            // The code first. While it names the library, the game does not build without it.
            let (changes, left) = code::remove(&code, &library);
            proposal.changes = changes;
            if left.is_empty() {
                let removed = dependency::remove(&text).map_err(broken)?;
                proposal.changes.extend(change_manifest(removed));
            } else {
                proposal.by_hand.push(ByHand::RemovePlugin(left));
            }
        }
    }
    // The places in the code were found, and the reader keeps each text until then.
    proc_macro2::extra::invalidate_current_thread_spans();
    Ok(proposal)
}

impl Proposal {
    /// Writes the files, when each of them still says what it said.
    ///
    /// # Errors
    ///
    /// Returns a [`WriteError`] with the file that stayed as it was. Nothing is written when a file
    /// changed before this began.
    pub fn write(&self, root: &ProjectRoot) -> Result<(), WriteError> {
        let mut written = Vec::new();
        let fail = |change: &TextChange, written: &[PathBuf], reason| WriteError {
            file: change.file.clone(),
            written: written.to_owned(),
            reason,
        };
        for change in &self.changes {
            if !change.is_as_before(root) {
                return Err(fail(change, &written, WriteProblem::Changed));
            }
        }
        for change in &self.changes {
            let place = root.resolve(&change.file);
            let place = place.map_err(|_outside| fail(change, &written, WriteProblem::Place))?;
            let saved = save_if(
                place.absolute(),
                change.after.as_bytes(),
                Access::LikeOtherFiles,
                || Ok::<_, SaveError>(change.is_as_before(root)),
            );
            match saved {
                Ok(Saving::Saved) => written.push(change.file.clone()),
                Ok(Saving::Stopped) => return Err(fail(change, &written, WriteProblem::Changed)),
                Err(error) => return Err(fail(change, &written, error.into())),
            }
        }
        Ok(())
    }
}

impl TextChange {
    fn is_as_before(&self, root: &ProjectRoot) -> bool {
        read_text(root, &self.file).is_ok_and(|text| text.as_ref() == Some(&self.before))
    }
}

/// A file with code, seen from the folder of the project.
pub(super) struct Code {
    file: PathBuf,
    text: String,
    /// Whether the game starts here, and no other program of the package.
    is_the_game: bool,
}

pub(crate) fn read_text(root: &ProjectRoot, file: &Path) -> Result<Option<String>, ProposeError> {
    let absolute = root.folder().join(file);
    read::exact(root, root.folder(), &absolute, LARGEST).map_err(|problem| ProposeError::File {
        file: file.to_owned(),
        problem,
    })
}

/// Reads the code in `src`. The files that start a game come first.
fn read_code(root: &ProjectRoot, folder: &Path) -> Result<Vec<Code>, ProposeError> {
    let budget = Budget::new(TIME, &|| true);
    let mut files = Vec::new();
    let mut waiting = vec![folder.join("src")];
    while let Some(folder) = waiting.pop() {
        let entries = match root.folder().join(&folder).read_dir() {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                let problem = FileProblemKind::Unreadable(error.kind());
                return Err(ProposeError::File {
                    file: folder,
                    problem,
                });
            }
        };
        for entry in entries.flatten() {
            if !budget.step() {
                return Err(ProposeError::TooMuch);
            }
            // A link can lead around in a circle, and code behind one is the code of something else.
            let kind = entry.file_type();
            let path = folder.join(entry.file_name());
            if kind.as_ref().is_ok_and(std::fs::FileType::is_dir) {
                waiting.push(path);
            } else if kind.is_ok_and(|kind| !kind.is_symlink())
                && path.extension().is_some_and(|ending| ending == "rs")
            {
                files.push(path);
            }
        }
    }
    let src = folder.join("src");
    files.sort_by_key(|file| {
        let first = ["main.rs", "lib.rs"].map(|name| *file == src.join(name));
        (!first[0], !first[1], file.clone())
    });
    let code = files.into_iter().map(|file| {
        let text = read_text(root, &file)?.unwrap_or_default();
        let is_the_game = ["main.rs", "lib.rs"]
            .iter()
            .any(|name| file == src.join(name));
        Ok(Code {
            file,
            text,
            is_the_game,
        })
    });
    code.collect()
}
