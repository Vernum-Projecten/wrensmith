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
//!     Trust::Ask(_reason) => file.user_trusts(&question).project,
//! };
//! # drop(project);
//! # Ok(())
//! # }
//! ```
//!
//! What changes after the answer:
//!
//! - **Which programs start** without being code of the game: settings of Cargo, `rustup` and
//!   `rust-analyzer`, and adapters for AI tools. A change there asks again.
//! - **The code** of the project, with its build scripts and macros. It changes all the time, and
//!   a build script can do nothing that the game itself cannot do. A change asks nothing.
//! - **Files for AI tools.** Those tools write them while they work and ask themselves. A new
//!   file that can start programs is reported in [`Trusted::new_ai_files`], without a question.
//! - **Settings and hooks of Git.** They never come with a pull, only with a copied folder, and
//!   a copy is asked about because it is another folder. A change asks nothing.
//!
//! The parts:
//!
//! - `question`: what the user sees before the answer
//! - `origin`: where the project came from
//! - `git`: finds the Git folder and reads its settings, without Git
//! - `programs`: settings that name programs
//! - `ai_files`: files for AI tools
//! - `id`: the id of a project in `wrensmith.toml`
//! - `file`: the remembered answers
//! - `proof`: the proof of an answer

mod ai_files;
mod file;
mod git;
pub(crate) mod id;
mod origin;
mod programs;
mod proof;
mod question;

pub use ai_files::AiFile;
pub use file::{AskBecause, Granted, NewTrust, NotRemembered, Trust, TrustFile, Trusted};
pub use origin::{Origin, Remote};
pub use programs::{ProgramSetting, SettingKind};
pub use proof::{ProgramsChanged, TrustedProject};
pub use question::{OwnFolders, TrustQuestion};

/// The folder of a project with adapters for AI tools, one `.toml` file for each.
pub const ADAPTERS: &str = "wrensmith-adapters";
