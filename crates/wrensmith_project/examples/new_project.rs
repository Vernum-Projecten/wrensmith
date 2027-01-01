// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes the project with which a test plays a game in the installed app, or lets the app update itself. It takes the
//! folder in which the project comes.
//!
//! In the settings of this user, "Run the game" gets the key F5 and "Check for updates" F6, and the app becomes dark.
//!
//! The game gets the library for scenes from this source, because a version has no tag before it is released.

use std::error::Error;
use std::path::{Path, absolute};

use wrensmith_project::create::{NewProject, ProjectName, templates};
use wrensmith_project::loader::LoaderSource;
use wrensmith_project::settings::{Place, SettingsFiles, Shortcut, THEME, Theme};
use wrensmith_project::{Build, Folders, Surroundings};

fn main() -> Result<(), Box<dyn Error>> {
    let parent = absolute(std::env::args_os().nth(1).ok_or("no folder")?)?;
    let loader = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("wrensmith_loader");
    let templates = templates()?;
    let template = templates.iter().find(|one| one.id() == "empty-3d");
    NewProject {
        title: "Played",
        name: ProjectName::new("played")?,
        parent: &parent,
        template: template.ok_or("no template")?,
        instructions_for_ai: false,
    }
    .create_with(&LoaderSource::Folder(loader))?;
    // The installed app is a release, and this program is not.
    let folders = Folders::find(Build::Release, &Surroundings::current())?;
    let key = |name: &str| Shortcut::Keys(vec![name.to_owned()]);
    let settings = SettingsFiles::new(&folders);
    settings.set_shortcuts(&[
        ("wrensmith::RunGame", key("f5")),
        ("wrensmith::CheckForUpdates", key("f6")),
    ])?;
    settings.set(Place::User, &THEME, &Theme::Dark)?;
    Ok(())
}
