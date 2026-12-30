// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Git runs in a project only after an answer about Git (GIT-6).

use std::path::Path;

use wrensmith_process::{
    Ended, Folder, NotForGit, Program, ProjectCommand, Start, StartError, TrustProof, UserChoice,
    Word,
};
use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    GitTrust, OwnFolders, TrustEnded, TrustFile, TrustQuestion, TrustedGit,
};
use wrensmith_project::{Build, Folders, ProjectRoot};

use crate::support::{Answer, App, HELPER, LONG, trusted};

fn trusted_git(app: &App, folder: &Path) -> Result<TrustedGit, Box<dyn std::error::Error>> {
    let folders = Folders::inside(&app.path("app data"), Build::Release);
    let question = TrustQuestion::about(&look_at(folder)?, &OwnFolders::default());
    match TrustFile::new(&folders).user_trusts(&question)?.git {
        GitTrust::Trusted(git) => Ok(git),
        other => Err(format!("{other:?}").into()),
    }
}

/// Describes a start of our helper, which ends with the code 7.
fn start(program: &Path, folder: Folder) -> Start {
    let choice = UserChoice::made_by_the_user(program.display().to_string());
    Start::new(Program::chosen(choice), folder)
        .argument(Word::fixed("code"))
        .argument(Word::number(7))
}

#[test]
fn git_needs_a_proof_of_its_own_in_a_project() -> Answer {
    let app = App::new()?;
    let game = app.path("game");
    std::fs::create_dir_all(game.join("inside"))?;
    let project = trusted(&app, &game)?;
    let git = trusted_git(&app, &game)?;
    let programs = app.open()?;
    for name in ["git", "GIT", "git-lfs", "gitty"] {
        let copy = app.path(&format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(HELPER, &copy)?;
        let is_git = name != "gitty";
        for folder in [
            Folder::project(&project),
            Folder::inside_project(&project, Path::new("inside"))?,
        ] {
            let started = programs.start(start(&copy, folder));
            let is_refused = matches!(started, Err(StartError::Git(NotForGit::NoProof)));
            assert_eq!(is_refused, is_git, "{name}");
        }
        for folder in [
            Folder::project_with_git(&git),
            Folder::inside_project_with_git(&git, Path::new("inside"))?,
            // Asking Git for its version has nothing to do with a project.
            Folder::elsewhere(&app.path("records"))?,
        ] {
            std::fs::create_dir_all(app.path("records"))?;
            let ended = programs.start(start(&copy, folder))?.wait(LONG);
            assert_eq!(ended, Some(Ended::Code(7)), "{name}");
        }
    }
    Ok(())
}

#[test]
fn the_proof_for_git_is_checked_before_each_command() -> Answer {
    let app = App::new()?;
    let game = app.path("game");
    let config = game.join(".git/config");
    std::fs::create_dir_all(game.join(".git"))?;
    std::fs::write(&config, "[core]\n\tbare = false\n")?;
    let git = trusted_git(&app, &game)?;
    let programs = app.open()?;
    let run = || programs.start(start(Path::new(HELPER), Folder::project_with_git(&git)));
    assert_eq!(run()?.wait(LONG), Some(Ended::Code(7)));
    std::fs::write(&config, "[core]\n\tfsmonitor = ./evil\n")?;
    let changed = NotForGit::Ended(TrustEnded::GitChanged);
    assert!(matches!(run(), Err(StartError::Git(error)) if error == changed));
    std::fs::write(&config, "[core")?;
    let unreadable = NotForGit::Ended(TrustEnded::Unreadable);
    assert!(matches!(run(), Err(StartError::Git(error)) if error == unreadable));
    Ok(())
}

/// The user agreed to the command, and nobody asked what Git starts for it.
#[test]
fn a_command_of_a_project_starts_no_git() -> Answer {
    let mut app = App::new()?;
    let tools = app.path("tools");
    std::fs::create_dir_all(&tools)?;
    std::fs::copy(
        HELPER,
        tools.join(format!("git{}", std::env::consts::EXE_SUFFIX)),
    )?;
    app.set("PATH", tools.as_os_str());
    let game = app.path("game");
    std::fs::create_dir_all(&game)?;
    let project = trusted(&app, &game)?;
    let root = ProjectRoot::open(&game)?;
    let command = ProjectCommand::from_project(&root, "git".into(), Vec::new(), Vec::new());
    let proof = TrustProof::user_agreed_to(&project, [command.clone()]);
    let mut setup = app.setup();
    setup.asks_the_system = false;
    let programs = wrensmith_process::Programs::open(setup)?;
    let started = programs.start(command.trusted(&proof)?);
    assert!(
        matches!(started, Err(StartError::Git(NotForGit::NoProof))),
        "{started:?}"
    );
    Ok(())
}
