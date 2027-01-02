// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder of a project, safe paths in it, and the folders of the app.
//!
//! A [`ProjectPath`] cannot point outside its project. When the project has the [`FolderMark`] of the
//! folder that a person trusted, a file is opened from that folder itself, whatever stands in its place
//! at that moment ([`ProjectRoot::trusted`]).
//!
//! [`Folders`] says where Wrensmith keeps its files, and [`app`] has the folders that it makes for itself, which nobody
//! has to trust. What a project says comes as [`Foreign`], so a screen cannot show it with signs that mislead.
//!
//! It is a crate of its own because the engine needs it and becomes a part of a game. The app takes all of
//! it from `wrensmith_project`.

mod again;
mod folder;
mod folders;
mod foreign;
mod mark;
mod nearby;
mod path;
mod readable;
mod trusted;

pub use again::look_again;
pub use folder::{OpenFolder, app};
pub use folders::{Build, FolderError, Folders, Surroundings, System};
pub use foreign::Foreign;
pub use mark::{FolderMark, FolderNow, NotAMark, identity, number_of_disk};
pub use nearby::leads_to_another_computer;
pub use path::{PathError, ProjectPath, ProjectRoot};
pub use readable::{is_clear, readable, without};
pub use trusted::{About, Kind, WrongFolder};
