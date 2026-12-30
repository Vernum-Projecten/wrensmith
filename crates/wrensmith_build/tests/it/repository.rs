// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Git repository of a new project.

use std::fs;
use std::path::PathBuf;

use wrensmith_build::computer::Places;
use wrensmith_build::{Repository, RepositoryError, files_of_git, start_repository};
use wrensmith_project::trust::OwnFolders;

use crate::support::{Answer, App};

#[test]
fn a_project_gets_a_repository_once() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() {}")?;
    let project = app.trust(&folder)?;
    let programs = app.open()?;
    let places = Places::usual(app.path("home"));
    let first = start_repository(&programs, &project, &places)?;
    assert_eq!(first, Repository::Started);
    assert!(folder.join(".git/HEAD").is_file());
    // The one of the user stays as it is, also when the project lies deeper in it.
    let head = fs::read(folder.join(".git/HEAD"))?;
    let inner = app.trust(&folder.join("bevy"))?;
    let real = wrensmith_project::readable(&folder.canonicalize()?).into_owned();
    for project in [&project, &inner] {
        let again = start_repository(&programs, project, &places)?;
        assert_eq!(again, Repository::AlreadyIn(real.clone()));
    }
    assert_eq!(fs::read(folder.join(".git/HEAD"))?, head);
    assert!(!folder.join("bevy/.git").exists());
    Ok(())
}

#[test]
fn without_git_the_project_stays_whole() -> Answer {
    let mut app = App::new()?;
    app.set("PATH", app.path("empty"));
    let project = app.trust(&app.game("fn main() {}")?)?;
    let answer = start_repository(
        &*app.open_alone()?,
        &project,
        &Places::usual(app.path("home")),
    );
    assert_eq!(answer, Err(RepositoryError::NoGit));
    Ok(())
}

#[test]
fn a_folder_of_somebody_else_gets_no_repository() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() {}")?;
    let project = app.trust_as(&folder, &OwnFolders::default().owning_nothing())?;
    let answer = start_repository(&*app.open()?, &project, &Places::usual(app.path("home")));
    assert_eq!(answer, Err(RepositoryError::AnotherOwner));
    assert!(!folder.join(".git").exists());
    Ok(())
}

#[test]
fn git_says_where_the_settings_of_the_user_are() -> Answer {
    let mut app = App::new()?;
    app.set("GIT_CONFIG_NOSYSTEM", "1");
    let places = Places::usual(app.path("home"));
    let ours = app.path("settings of the user");
    let plain = |path: &PathBuf| path.display().to_string().replace('\\', "/");
    app.set("GIT_CONFIG_GLOBAL", &ours);
    let files = files_of_git(&*app.open_alone()?, &places).ok_or("Git does not say")?;
    assert_eq!(files.iter().map(plain).collect::<Vec<_>>(), [plain(&ours)]);
    // Git takes this as no file at all.
    app.set(
        "GIT_CONFIG_GLOBAL",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
    );
    let files = files_of_git(&*app.open_alone()?, &places).ok_or("Git does not say")?;
    assert_eq!(files, Vec::<PathBuf>::new());
    Ok(())
}
