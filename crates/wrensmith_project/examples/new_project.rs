// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes the project with which a test plays a game in the installed app, and gives "Run the game" the key F5 in the
//! settings of this user. It takes the folder in which the project comes.
//!
//! The game gets the library for scenes from this source, because a version has no tag before it is released.

use std::error::Error;
use std::path::{Path, absolute};

use wrensmith_project::create::{NewProject, ProjectName, templates};
use wrensmith_project::loader::LoaderSource;
use wrensmith_project::settings::{SettingsFiles, Shortcut};
use wrensmith_project::{Build, Folders, Surroundings};

fn main() -> Result<(), Box<dyn Error>> {
    let parent = absolute(std::env::args_os().nth(1).ok_or("no folder")?)?;
    let loader = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("wrensmith_loader");
    let templates = templates()?;
    let template = templates.iter().find(|one| one.id() == "empty-3d");
    NewProject {
        name: ProjectName::new("played")?,
        parent: &parent,
        template: template.ok_or("no template")?,
        instructions_for_ai: false,
    }
    .create_with(&LoaderSource::Folder(loader))?;
    // The installed app is a release, and this program is not.
    let folders = Folders::find(Build::Release, &Surroundings::current())?;
    let run = ("wrensmith::RunGame", Shortcut::Keys(vec!["f5".to_owned()]));
    SettingsFiles::new(&folders).set_shortcuts(&[run])?;
    Ok(())
}
