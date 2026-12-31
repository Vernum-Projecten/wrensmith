// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A second process opens its project in the app that runs, and that app comes to the front (DSK-14).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Instant;

use wrensmith_project::look::look_at;
use wrensmith_project::recent::RecentFile;
use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion};
use wrensmith_project::{Build, Folders, Surroundings};

use crate::home::Home;
#[cfg(not(windows))]
use crate::wait;
use crate::{App, Checked, LIMIT, STEP, demand};

/// Tells a process of this program to trust the folder that it gets, or to look for it in the list.
pub(crate) const TRUST: &str = "trust";
pub(crate) const IS_OPENED: &str = "is opened";

/// The name of a project that nobody trusted.
#[cfg(windows)]
const STRANGER: &str = "stranger";

pub(crate) fn check(home: &Home, name: &str) -> Checked {
    let project = make_game(home.folder(), name)?;
    let trusted = home.app_as(TRUST).arg(&project).status()?;
    demand(trusted.success(), "the project could not be trusted")?;

    let mut first = App::start(home, "the start before a second one with a project")?;
    start_from_another_program(home, &first, &project)?;
    let start = Instant::now();
    while !home.app_as(IS_OPENED).arg(&project).status()?.success() {
        demand(
            start.elapsed() < LIMIT,
            "the first app did not open the project",
        )?;
        thread::sleep(STEP);
    }
    #[cfg(windows)]
    in_front::a_stranger_gets_a_question(home, &first, &make_game(home.folder(), STRANGER)?)?;
    first.end()
}

#[cfg(not(windows))]
fn start_from_another_program(home: &Home, _: &App, project: &Path) -> Checked {
    let mut second = home.app().arg(project).spawn()?;
    let ended = wait(&mut second, "the second start with a project")?;
    demand(ended, "the second start did not hand its project over")
}

/// Writes a small game. Its Bevy is an empty crate beside it, so a build needs no network.
fn make_game(around: &Path, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let folder = around.join(name);
    let game = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         [dependencies]\nbevy = {{ path = \"bevy\" }}\n[workspace]\n"
    );
    let bevy = "[package]\nname = \"bevy\"\nversion = \"0.20.1\"\nedition = \"2024\"\n";
    for (file, text) in [
        ("Cargo.toml", game.as_str()),
        ("src/main.rs", "fn main() {}\n"),
        ("bevy/Cargo.toml", bevy),
        ("bevy/src/lib.rs", ""),
    ] {
        let file = folder.join(file);
        fs::create_dir_all(file.parent().ok_or("a file without a folder")?)?;
        fs::write(file, text)?;
    }
    Ok(folder)
}

/// Does what one of the two parts says, in the folders of the app.
pub(crate) fn play(part: &str) -> Checked {
    let folder = PathBuf::from(std::env::args_os().nth(1).ok_or("no folder")?);
    let folders = Folders::find(Build::current(), &Surroundings::current())?;
    let looked = look_at(&folder)?;
    if part == TRUST {
        let question = TrustQuestion::about(&looked, &OwnFolders::default());
        TrustFile::new(&folders).user_trusts(&question)?;
        return Ok(());
    }
    let list = RecentFile::new(&folders).read()?;
    let folder = fs::canonicalize(folder)?;
    let is_there = list
        .iter()
        .any(|project| fs::canonicalize(project.folder.raw()).is_ok_and(|other| other == folder));
    demand(is_there, "the project is not in the list")
}

/// Windows says which window is in front and has the keyboard.
#[cfg(windows)]
mod in_front;

#[cfg(windows)]
use in_front::start_from_another_program;
