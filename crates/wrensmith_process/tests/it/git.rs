// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Git runs in a project only after an answer about Git (GIT-6).

use std::path::Path;

use wrensmith_process::{
    Ended, Folder, NotForGit, Output, Program, Programs, ProjectCommand, Start, StartError,
    TrustProof, UserChoice, Word,
};
use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    GitTrust, OwnFolders, TrustEnded, TrustFile, TrustQuestion, TrustedGit,
};
use wrensmith_project::{Build, Folders, ProjectRoot};

use crate::support::{Answer, App, HELPER, LONG, said, trusted};

fn trusted_git(app: &App, folder: &Path) -> Result<TrustedGit, Box<dyn std::error::Error>> {
    let folders = Folders::inside(&app.path("app data"), Build::Release);
    let question = TrustQuestion::about(&look_at(folder)?, &OwnFolders::default());
    match TrustFile::new(&folders).user_trusts(&question)?.git {
        GitTrust::Trusted(git) => Ok(*git),
        other => Err(format!("{other:?}").into()),
    }
}

/// The proofs of somebody whose repository belongs to somebody else since then.
#[test]
fn git_does_not_run_for_a_repository_of_somebody_else() -> Answer {
    let app = App::new()?;
    let game = app.path("game");
    std::fs::create_dir_all(&game)?;
    let settings = app.path("settings of git");
    let own = OwnFolders::default()
        .with_settings_of_git(vec![settings.clone()])
        .owning_nothing();
    let folders = Folders::inside(&app.path("app data"), Build::Release);
    let question = TrustQuestion::about(&look_at(&game)?, &own);
    let granted = TrustFile::new(&folders).user_trusts(&question)?;
    let GitTrust::Trusted(git) = granted.git else {
        return Err(format!("{:?}", granted.git).into());
    };
    let programs = app.open()?;
    let refused = NotForGit::Ended(TrustEnded::GitRefuses);
    // There is no repository yet, and Git would not work in a new one.
    let made = programs.make_repository(&granted.project);
    assert!(matches!(made, Err(StartError::Git(error)) if error == refused));
    std::fs::create_dir_all(game.join(".git/objects"))?;
    std::fs::create_dir_all(game.join(".git/refs"))?;
    std::fs::write(game.join(".git/HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(game.join(".git/config"), "[core]\nbare = false\n")?;
    let run = || programs.start(start(Path::new(HELPER), Folder::project_with_git(&git)));
    assert!(matches!(run(), Err(StartError::Git(error)) if error == refused));
    std::fs::write(&settings, "[safe]\ndirectory = *\n")?;
    assert_eq!(run()?.wait(LONG), Some(Ended::Code(7)));
    Ok(())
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
        // Some disks take `GIT` and `git` for one file, and macOS ends a program whose file changes.
        let tools = app.path(&format!(
            "tools of {}",
            name.replace("GIT", "large letters")
        ));
        std::fs::create_dir_all(&tools)?;
        let copy = tools.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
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

/// Asks the real Git which repository it uses, in a folder of a project.
fn asked(programs: &Programs, folder: Folder) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let start = Start::new(Program::named("git"), folder)
        .arguments(["rev-parse", "--absolute-git-dir", "--show-toplevel"].map(Word::fixed))
        .output(Output::Keep { bytes: 10_000 });
    let running = programs.start(start)?;
    let ended = running.wait(LONG);
    let said = said(running.output());
    if ended != Some(Ended::Code(0)) {
        return Err(format!("{ended:?}: {said}").into());
    }
    Ok(said.lines().map(ToOwned::to_owned).collect())
}

/// Git is told where to work. A variable of the user, or a repository that comes in the last moment,
/// leads it nowhere else.
#[test]
fn git_works_in_the_repository_that_was_checked() -> Answer {
    let app = App::new()?;
    let (game, other) = (app.path("game"), app.path("other"));
    for folder in [game.join("inside"), other.clone()] {
        std::fs::create_dir_all(folder)?;
    }
    let project = trusted(&app, &game)?;
    let mut setup = app.setup();
    setup.asks_the_system = false;
    setup.environment = std::env::vars_os()
        .filter(|(name, _)| !name.to_string_lossy().starts_with("GIT_"))
        .chain([
            ("GIT_DIR".into(), other.join(".git").into()),
            // With this, Git finds nothing from a folder inside the project when it looks by itself.
            ("GIT_CEILING_DIRECTORIES".into(), game.clone().into()),
        ])
        .collect();
    let programs = Programs::open(setup)?;
    let none = trusted_git(&app, &game)?;
    assert!(asked(&programs, Folder::project_with_git(&none)).is_err());
    for folder in [&game, &other] {
        let init = programs.make_repository(&trusted(&app, folder)?)?;
        assert_eq!(init.wait(LONG), Some(Ended::Code(0)));
        assert!(folder.join(".git/HEAD").is_file());
    }
    let git = trusted_git(&app, project.root().folder())?;
    let real = |path: &str| Path::new(path).canonicalize();
    for folder in [
        Folder::project_with_git(&git),
        Folder::inside_project_with_git(&git, Path::new("inside"))?,
    ] {
        let said = asked(&programs, folder)?;
        let [dir, tree] = said.as_slice() else {
            return Err(format!("{said:?}").into());
        };
        assert_eq!(real(dir)?, game.join(".git").canonicalize()?);
        assert_eq!(real(tree)?, game.canonicalize()?);
    }
    Ok(())
}

/// Git takes the nearest repository, and the user saw the one of the project.
#[test]
fn git_does_not_run_where_another_repository_lies() -> Answer {
    let app = App::new()?;
    let game = app.path("game");
    for folder in [
        "assets/.git",
        "assets/deep",
        "plain",
        "bare/deep",
        ".git/hooks",
    ] {
        std::fs::create_dir_all(game.join(folder))?;
    }
    std::fs::write(game.join(".git/config"), "[core]\n\tbare = false\n")?;
    std::fs::write(game.join(".git/HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(game.join("bare/HEAD"), "ref: refs/heads/main\n")?;
    let git = trusted_git(&app, &game)?;
    let programs = app.open()?;
    for (folder, may_run) in [
        ("", true),
        ("plain", true),
        ("assets", false),
        ("assets/deep", false),
        ("bare/deep", false),
        (".git/hooks", false),
    ] {
        let inside = Folder::inside_project_with_git(&git, Path::new(folder))?;
        let started = programs.start(start(Path::new(HELPER), inside));
        assert_eq!(started.is_ok(), may_run, "{folder}: {started:?}");
    }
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
    let programs = Programs::open(setup)?;
    let started = programs.start(command.trusted(&proof)?);
    assert!(
        matches!(started, Err(StartError::Git(NotForGit::NoProof))),
        "{started:?}"
    );
    Ok(())
}
