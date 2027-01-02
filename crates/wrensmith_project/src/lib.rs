// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Safe paths, and the files that Wrensmith keeps for a person and a project.
//!
//! Everything that reads or writes a file of the user starts here. A [`ProjectPath`]
//! cannot point outside its project, [`save`] never leaves half a file, and [`settings`],
//! [`window_place`] and [`layout`] hold what the app remembers. [`look`] says what is in a folder without
//! running anything of it, [`scenes`] finds the scenes of a game, [`loader`] gives a
//! game the library that reads them, [`shapes`] gives it a cube and others, [`colours`] gives a shape a file for its colour, [`trust`] asks for it once, [`recent`] lists what was opened, [`small`] keeps small pictures of its files, and
//! [`create`] makes a new project. All of it works with files, so call it
//! from a background task and not from the interface thread.
//!
//! What a project says comes as [`Foreign`], so a screen cannot show it with signs that mislead.

pub mod assets;
pub mod bevy;
pub mod colours;
pub mod create;
mod document;
pub mod features;
mod kept;
pub mod layout;
pub mod loader;
pub mod look;
mod pairs;
pub mod recent;
mod save;
pub mod scenes;
pub mod settings;
pub mod shapes;
pub mod small;
mod stamp;
pub mod trust;
pub mod used;
pub mod window_place;

pub use document::{BrokenReason, ChangeError, Changed};
pub use kept::ListError;
pub use save::{
    Access, Links, SaveError, Saving, Swapped, copy_to_new_file, create_private_folder, flush_file,
    flush_folder, move_folder, move_into_place, move_to_free_place, numbered, open_real_file, save,
    save_if, save_in_project, swap,
};
pub use stamp::{Stamp, has_numbers_of_files};
pub use wrensmith_place::{
    About, Build, FolderError, Folders, Foreign, Kind, PathError, ProjectPath, ProjectRoot,
    Surroundings, System, WrongFolder, readable,
};
