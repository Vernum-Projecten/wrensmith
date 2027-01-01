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

/// The licence of Xcode is one reason. The tools of Apple are there then, and Git with them.
#[cfg(unix)]
#[test]
fn a_git_that_nobody_knows_about_is_not_missing() -> Answer {
    use wrensmith_build::FilesUnknown;
    let mut app = App::new()?;
    let project = app.trust(&app.game("fn main() {}")?)?;
    for (tool, text) in [
        ("apple/git", "exit 1"),
        ("apple/xcode-select", "echo /"),
        ("apple/xcrun", "exit 69"),
    ] {
        app.script(tool, text)?;
    }
    app.set("PATH", app.path("apple"));
    let mut places = Places::usual(app.path("home"));
    places.system = wrensmith_project::System::MacOs;
    places.apple = app.path("apple");
    let programs = app.open()?;
    let started = start_repository(&programs, &project, &places);
    assert_eq!(started, Err(RepositoryError::NoAnswer));
    let files = files_of_git(&programs, &places);
    assert_eq!(files, Err(FilesUnknown::NoAnswer));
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
    let files = files_of_git(&*app.open_alone()?, &places)?;
    assert_eq!(files.iter().map(plain).collect::<Vec<_>>(), [plain(&ours)]);
    // Git takes this as no file at all.
    app.set(
        "GIT_CONFIG_GLOBAL",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
    );
    let files = files_of_git(&*app.open_alone()?, &places)?;
    assert_eq!(files, Vec::<PathBuf>::new());
    Ok(())
}

/// Taking a failure for "turned off" would lose what the computer says about bare repositories.
#[cfg(unix)]
#[test]
fn a_failed_question_about_the_settings_of_git_is_no_answer() -> Answer {
    use wrensmith_build::FilesUnknown;
    let ours = "echo /of/the/user";
    let mut wrong = Vec::new();
    for (computer, user, expected) in [
        (
            "echo /of/the/computer",
            ours,
            Ok(vec!["/of/the/computer", "/of/the/user"]),
        ),
        ("exit 1", ours, Ok(vec!["/of/the/user"])),
        ("echo no >&2; exit 1", ours, Err(FilesUnknown::NoAnswer)),
        ("kill -9 $$", ours, Err(FilesUnknown::NoAnswer)),
        ("exit 128", ours, Err(FilesUnknown::NoAnswer)),
        (
            "echo usage >&2; exit 129",
            "exit 129",
            Err(FilesUnknown::TooOld),
        ),
        (
            "echo /of/the/computer",
            "kill -9 $$",
            Err(FilesUnknown::NoAnswer),
        ),
    ] {
        let mut app = App::new()?;
        let text = format!("case $2 in GIT_CONFIG_SYSTEM) {computer};; *) {user};; esac");
        app.script("tools/git", &text)?;
        app.set(
            "PATH",
            format!("{}:/usr/bin:/bin", app.path("tools").display()),
        );
        let files = files_of_git(&*app.open_alone()?, &Places::usual(app.path("home")));
        let expected = expected.map(|files| files.into_iter().map(PathBuf::from).collect());
        if files != expected {
            wrong.push(format!("{computer:?} and {user:?}: {files:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}
