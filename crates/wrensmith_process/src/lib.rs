// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The one way to start, watch and end other programs.
//!
//! The terminal, the AI tools, Cargo, `rust-analyzer`, Blender, Git and the engine all start
//! through [`Programs`]. It gives them the environment of the user's own shell, finds them
//! without looking in the project, and ends them with the app.
//!
//! A [`Start`] says what to start. Its types keep out what a project says, as far as a compiler
//! can see that. [`Word`] tells where it has to believe the caller:
//!
//! ```
//! use wrensmith_process::{Folder, Output, Program, Start, Word};
//! use wrensmith_project::trust::TrustedProject;
//!
//! fn build(project: &TrustedProject) -> Start {
//!     Start::new(Program::named("cargo"), Folder::project(project))
//!         .argument(Word::fixed("build"))
//!         .output(Output::Keep { bytes: 1_000_000 })
//! }
//! ```
//!
//! Nothing runs in a project that the user does not trust:
//!
//! ```compile_fail,E0308
//! # use wrensmith_process::Folder;
//! # use wrensmith_project::ProjectRoot;
//! fn sneak_in(project: &ProjectRoot) -> Folder {
//!     Folder::project(project)
//! }
//! ```
//!
//! Git needs a proof of its own there, because its settings change without the project:
//!
//! ```compile_fail,E0308
//! # use wrensmith_process::Folder;
//! # use wrensmith_project::trust::TrustedProject;
//! fn status(project: &TrustedProject) -> Folder {
//!     Folder::project_with_git(project)
//! }
//! ```
//!
//! Only `git init` in a new project needs none, and it takes no other argument:
//!
//! ```compile_fail,E0624
//! # use wrensmith_process::{Start, Word};
//! # use wrensmith_project::trust::TrustedProject;
//! fn init(project: &TrustedProject) -> Start {
//!     Start::new_repository(project).argument(Word::fixed("--template=evil"))
//! }
//! ```
//!
//! Text that was read while the app runs, such as a setting of a project, does not fit:
//!
//! ```compile_fail,E0597
//! let setting = String::from("--config=evil");
//! let word = wrensmith_process::Word::fixed(&setting);
//! ```
//!
//! ```compile_fail,E0597
//! let setting = String::from("evil");
//! let program = wrensmith_process::Program::named(&setting);
//! ```
//!
//! A command of a project is a type of its own. It becomes a [`Start`] only with a
//! [`TrustProof`]:
//!
//! ```compile_fail,E0308
//! # use wrensmith_process::{ProjectCommand, Programs};
//! fn run(programs: &Programs, command: ProjectCommand) {
//!     let _ = programs.start(command);
//! }
//! ```

#[cfg(windows)]
mod after;
mod ending;
mod environment;
mod find;
pub mod guard;
mod launch;
mod programs;
mod records;
mod request;
mod terminal;

#[cfg(windows)]
pub use after::run_after_this;
pub use ending::Ended;
pub use environment::{Environment, EnvironmentProblem, Origin, ShellError, Source};
pub use find::{FindError, FoundProgram, running_programs};
pub use launch::{EndError, Input, Kept, KeptText, Output, Pipe, PipeWriter};
pub use programs::{Programs, Protection, Running, Setup, StartError};
pub use records::{Leftover, Leftovers};
pub use request::{
    DecidedBy, Folder, NotForGit, NotTrusted, Program, ProjectCommand, RequestError, Start,
    TrustProof, UserChoice, Word,
};
pub use terminal::{InTerminal, TerminalInput, TerminalOutput, TerminalSize};
