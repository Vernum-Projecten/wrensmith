// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks once whether a project is trusted, remembers the answer, and hands out the proof.
//!
//! Nothing of a project runs before the user trusts it (PRJ-4, GIT-6). A [`TrustedProject`] is
//! the proof, and only [`TrustFile`] makes one. What runs something in a project asks for it,
//! so without trust that does not compile.
//!
//! ```
//! use wrensmith_project::look::look_at;
//! use wrensmith_project::trust::{OwnFolders, Trust, TrustFile, TrustQuestion};
//! # use wrensmith_project::{Build, Folders};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let around = tempfile::tempdir()?;
//! # let folder = around.path().join("game");
//! # std::fs::create_dir_all(&folder)?;
//! # let folders = Folders::inside(around.path(), Build::Release);
//! let file = TrustFile::new(&folders);
//! let look = look_at(&folder)?;
//! let question = TrustQuestion::about(&look, &OwnFolders::of(&folders, None));
//! let project = match file.look_up(&question)? {
//!     Trust::Trusted(trusted) => trusted.project,
//!     // Show the question. This line stands for the button "Trust and open".
//!     Trust::Ask(_reason) => file.user_trusts(&question)?.project,
//! };
//! # drop(project);
//! # Ok(())
//! # }
//! ```
//!
//! What changes after the answer:
//!
//! - **Which programs start** without being code of the game: every settings file that Cargo,
//!   `rustup` or `rust-analyzer` reads, and adapters for AI tools. A change in one asks again. When
//!   we cannot read one of them, there is no proof and nothing starts.
//! - **The folder itself.** Another folder in the same place asks again, also with the same id. A folder
//!   that is away asks nothing, and nothing starts until it is back. Some disks say too
//!   little to be known again, such as those with FAT. There the answer counts until the app ends or the disk
//!   goes away, see [`AnswerLasts`].
//! - **The code** of the project, with its build scripts and macros. It changes all the time, and
//!   a build script can do nothing that the game itself cannot do. A change asks nothing.
//! - **Files for AI tools.** Those tools write them while they work and ask themselves. A new
//!   file that can start programs is reported in [`Trusted::new_ai_files`], without a question.
//! - **Settings and hooks of Git.** A pull can change them too, in a file that the settings include or
//!   in a folder for hooks. [`Trusted::git`] says when they are others now, and that question belongs
//!   before the first command of Git. A [`TrustedGit`] is the proof for it.
//!
//! The app keeps the last ten answers about a folder. Going back to a state that the user saw, for
//! example with another branch, asks nothing.
//!
//! The parts:
//!
//! - `question`: what the user sees before the answer
//! - `origin`: where the project came from
//! - `git`: finds the Git folder and reads its settings and hooks, without Git
//! - `programs`: settings that name programs
//! - `ai_files`: files for AI tools
//! - `id`: the id of a project in `wrensmith.toml`
//! - `file`: the remembered answers
//! - `book`: where they stand, in a file or until the app ends
//! - `proof`: the proof of an answer

mod ai_files;
mod book;
mod file;
mod git;
pub(crate) mod id;
mod origin;
mod programs;
mod proof;
mod question;

use std::path::Path;

pub use ai_files::AiFile;
pub use file::{
    AskBecause, CannotTrust, GitTrust, Granted, GrantedGit, NewTrust, NoId, NotRemembered, Trust,
    TrustFile, Trusted,
};
pub use git::{GitPlace, GitRefuses, GitTree, IgnoreRules, Owner, Stranger, both_sides};
pub use origin::{Origin, Remote};
pub use programs::{ProgramSetting, SettingKind};
pub use proof::{TrustEnded, TrustedGit, TrustedProject};
pub use question::{AnswerLasts, OwnFolders, TrustQuestion};
pub use wrensmith_place::{FolderMark, FolderNow, NotAMark};

use wrensmith_place::ProjectRoot;

/// The folder of a project with adapters for AI tools, one `.toml` file for each.
pub const ADAPTERS: &str = "wrensmith-adapters";

/// What tells a project apart from another one, for what the app keeps about it outside its folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Marks {
    /// The number of the folder on its disk, with the moment when it was made and the UUID of the disk. It
    /// stays the same when the folder moves on that disk, and a copy or a new clone has another one.
    pub folder: Option<String>,
    /// Whether no other disk can have the same mark. Some disks say too little on macOS and Linux, such as
    /// those with FAT, and then the mark has no UUID. A copy of a whole disk has the same marks everywhere,
    /// and nothing can tell it apart when only one of the two is connected.
    pub is_sure: bool,
    /// The id in `wrensmith.toml`, which a copy has too. Everyone can write it.
    pub id: Option<String>,
}

/// Says whether a place would lie on the same disk as a folder. The place does not have to be there, and
/// then the last folder above it that is there counts.
#[must_use]
pub fn is_on_the_disk_of(place: &Path, folder: &ProjectRoot) -> bool {
    let there = place.ancestors().find_map(wrensmith_place::number_of_disk);
    there.is_some() && there == wrensmith_place::number_of_disk(folder.folder())
}

/// Returns what tells the folder of a project from every other one, now and later, for what the app keeps about it
/// outside that folder. Returns nothing when its disk says too little for that.
#[must_use]
pub fn identity(root: &ProjectRoot) -> Option<String> {
    let found = wrensmith_place::identity(root.folder());
    found.and_then(|(folder, is_sure)| is_sure.then_some(folder))
}

impl Marks {
    /// Reads the marks of a project.
    #[must_use]
    pub fn of(root: &ProjectRoot) -> Self {
        let found = wrensmith_place::identity(root.folder());
        Self {
            is_sure: found.as_ref().is_some_and(|(_, is_sure)| *is_sure),
            folder: found.map(|(folder, _)| folder),
            id: match id::read(root) {
                id::FoundId::Known(id) => Some(id.as_str().to_owned()),
                id::FoundId::None | id::FoundId::Unreadable => None,
            },
        }
    }
}
