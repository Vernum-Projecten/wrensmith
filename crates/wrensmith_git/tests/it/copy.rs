// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Getting a project from an address (GIT-4), with the sign-in that the computer has.

use std::cell::Cell;
use std::fs;
use std::num::NonZeroU32;

use wrensmith_git::ask::Secret;
use wrensmith_git::{Address, BranchName, GitError, NewCopy, NextStep, NoGit, Problem, Watch};

use crate::support::{Answer, App, Ears, problem, quiet, told};
use crate::web::{NAME, PASSWORD, Web};

fn copy_to(app: &App, address: &str) -> Result<NewCopy, Box<dyn std::error::Error>> {
    Ok(NewCopy {
        address: Address::typed(address)?,
        folder: app.path("games/island"),
        branch: None,
        newest: None,
    })
}

/// Makes a server with two branches in a folder, also for a web server that gives out its files.
fn server(app: &App) -> Result<String, Box<dyn std::error::Error>> {
    let game = app.game()?;
    let server = game.with_server()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("other", "x")?;
    game.save("Other")?;
    game.git(&["push", "--quiet", "origin", "other"])?;
    app.git(&server, &["update-server-info"])?;
    Ok(server.display().to_string())
}

/// Lists what is in the folder for the games, also hidden things.
fn left(app: &App) -> std::io::Result<Vec<String>> {
    let Ok(entries) = fs::read_dir(app.path("games")) else {
        return Ok(Vec::new());
    };
    let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
    names.collect()
}

#[test]
fn a_project_comes_as_a_whole_and_nobody_trusts_it() -> Answer {
    let app = App::new()?;
    let address = server(&app)?;
    let program = app.program()?;
    let mut new = copy_to(&app, &address)?;
    let there = program
        .look_at(&new.address, &quiet())
        .map_err(|error| told(&error))?;
    let names: Vec<String> = there.branches.iter().map(ToString::to_string).collect();
    assert_eq!(names, ["main", "other"]);
    assert_eq!(
        there.main.map(|main| main.to_string()).as_deref(),
        Some("main")
    );

    let folder = program.copy(&new, &quiet()).map_err(|error| told(&error))?;
    assert!(folder.join("src/main.rs").is_file());
    assert_eq!(left(&app)?, ["island"]);
    let own = wrensmith_project::trust::OwnFolders::default();
    let look = wrensmith_project::look::look_at(&folder)?;
    let question = wrensmith_project::trust::TrustQuestion::about(&look, &own);
    let trust = wrensmith_project::trust::TrustFile::new(&app.folders()).look_up(&question)?;
    assert!(matches!(trust, wrensmith_project::trust::Trust::Ask(_)));
    assert!(matches!(
        problem(program.copy(&new, &quiet()))?,
        Problem::FolderTaken(_)
    ));

    // One branch, with its last commit only.
    new.folder = app.path("games/small");
    new.address = Address::typed(&format!(
        "file://{}{}",
        if cfg!(windows) { "/" } else { "" },
        address.replace('\\', "/").replace(' ', "%20")
    ))
    .or_else(|_| Address::typed(&address))?;
    new.branch = Some(BranchName::new("other")?);
    new.newest = NonZeroU32::new(1);
    // An empty folder may be there.
    fs::create_dir_all(&new.folder)?;
    let folder = program.copy(&new, &quiet()).map_err(|error| told(&error))?;
    assert_eq!(app.git(&folder, &["branch", "--show-current"])?, "other");
    assert_eq!(app.git(&folder, &["rev-list", "--count", "HEAD"])?, "1");
    Ok(())
}

#[test]
fn what_does_not_work_leaves_nothing_behind() -> Answer {
    let app = App::new()?;
    let address = server(&app)?;
    let program = app.program()?;
    let mut new = copy_to(&app, &app.path("nowhere").display().to_string())?;
    assert!(matches!(
        problem(program.look_at(&new.address, &quiet()))?,
        Problem::NotThere
    ));
    assert!(matches!(
        problem(program.copy(&new, &quiet()))?,
        Problem::NotThere
    ));
    new.address = Address::typed(&address)?;
    new.branch = Some(BranchName::new("no-such-branch")?);
    assert!(program.copy(&new, &quiet()).is_err());
    new.branch = None;
    let count = Cell::new(0);
    let goes_on = || {
        count.set(count.get() + 1);
        count.get() < 3
    };
    let stopped = program.copy(&new, &Watch::new(&|_| {}, &goes_on));
    assert!(matches!(problem(stopped)?, Problem::Stopped));
    assert!(left(&app)?.is_empty(), "{:?}", left(&app)?);
    // The port of nobody.
    let closed = Address::typed("http://127.0.0.1:1/x")?;
    let Err(error) = program.look_at(&closed, &quiet()) else {
        return Err("nobody is there".into());
    };
    assert!(
        matches!(error.problem(), Problem::Unreachable),
        "{}",
        told(&error)
    );
    assert_eq!(error.problem().next_step(), NextStep::CheckNetwork);
    Ok(())
}

/// Everything of the app that could keep a secret by mistake.
fn holds(folder: &std::path::Path, text: &str) -> std::io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let holds = if entry.file_type()?.is_dir() {
            holds(&entry.path(), text)?
        } else {
            let content = fs::read(entry.path()).unwrap_or_default();
            content
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        };
        if holds {
            return Ok(true);
        }
    }
    Ok(false)
}

#[test]
fn a_private_project_asks_for_the_sign_in_and_keeps_none() -> Answer {
    let app = App::new()?;
    server(&app)?;
    let web = Web::open(&app.path(""))?;
    let program = app.program()?;
    let new = copy_to(&app, &web.address("server.git"))?;
    let ears = Ears::new(&|question| {
        let text = if question.is_secret() { PASSWORD } else { NAME };
        // The person takes some time, and Git waits for the answer.
        std::thread::spawn(move || question.answer(Secret::typed(text.to_owned())));
    });
    let hear = |news| ears.hear(news);
    let folder = program.copy(&new, &Watch::new(&hear, &|| true));
    let folder = folder.map_err(|error| told(&error))?;
    assert!(folder.join("src/main.rs").is_file());
    let questions = ears.questions.borrow();
    assert_eq!(questions.len(), 2, "{questions:?}");
    assert!(questions[0].starts_with("UserName") && questions[1].starts_with("Password"));
    assert!(web.requests().0 > 0);
    assert!(!questions.iter().any(|question| question.contains(PASSWORD)));
    for place in ["games", "app", "home"] {
        assert!(!holds(&app.path(place), PASSWORD)?, "{place}");
    }
    Ok(())
}

#[test]
fn a_wrong_or_missing_sign_in_ends_with_a_reason() -> Answer {
    let app = App::new()?;
    server(&app)?;
    let web = Web::open(&app.path(""))?;
    let program = app.program()?;
    let address = Address::typed(&web.address("server.git"))?;
    let look = |answer: &dyn Fn(wrensmith_git::ask::Question)| -> Result<GitError, Box<dyn std::error::Error>> {
        let ears = Ears::new(answer);
        let hear = |news| ears.hear(news);
        match program.look_at(&address, &Watch::new(&hear, &|| true)) {
            Ok(there) => Err(format!("{there:?}").into()),
            Err(error) => Ok(error),
        }
    };
    let wrong = look(&|question| question.answer(Secret::typed("wrong!password".into())))?;
    assert!(
        matches!(wrong.problem(), Problem::SignIn),
        "{}",
        told(&wrong)
    );
    assert!(!told(&wrong).contains("wrong!password"), "{}", told(&wrong));
    let refused = look(&|question| question.refuse())?;
    assert!(
        matches!(refused.problem(), Problem::NotAnswered),
        "{}",
        told(&refused)
    );
    assert_eq!(refused.problem().next_step(), NextStep::CheckSignIn);
    // The person stops while the question is open. Nothing hangs.
    let open = Cell::new(None);
    let asked = Cell::new(false);
    let hear = |news| {
        if let wrensmith_git::News::Question(question) = news {
            open.set(Some(question));
            asked.set(true);
        }
    };
    let goes_on = || !asked.get();
    let stopped = program.look_at(&address, &Watch::new(&hear, &goes_on));
    assert!(matches!(problem(stopped)?, Problem::Stopped));
    // An answer that comes too late goes nowhere.
    if let Some(question) = open.take() {
        question.answer(Secret::typed(PASSWORD.into()));
    }
    Ok(())
}

/// A credential helper of the person has the sign-in, so nobody is asked.
#[test]
fn the_sign_in_of_the_computer_is_used() -> Answer {
    let app = App::new()?;
    server(&app)?;
    app.settings(&format!(
        "[credential]\n\thelper = \"!f() {{ cat >/dev/null; echo username={NAME}; echo password={PASSWORD}; }}; f\""
    ))?;
    let web = Web::open(&app.path(""))?;
    let program = app.program()?;
    let ears = Ears::new(&|question| question.refuse());
    let hear = |news| ears.hear(news);
    let address = Address::typed(&web.address("server.git"))?;
    let there = program.look_at(&address, &Watch::new(&hear, &|| true));
    assert_eq!(there.map_err(|error| told(&error))?.branches.len(), 2);
    assert_eq!(*ears.questions.borrow(), [""; 0]);
    Ok(())
}

/// Stands for SSH: it asks as SSH does, and then starts what the server would start.
#[cfg(unix)]
#[test]
fn ssh_asks_about_a_new_server_and_a_key() -> Answer {
    let mut app = App::new()?;
    let address = server(&app)?;
    app.write(
        "ssh",
        "#!/bin/sh\n[ \"$SSH_ASKPASS_REQUIRE\" = force ] || exit 9\n\
         SSH_ASKPASS_PROMPT=none \"$SSH_ASKPASS\" 'Confirm user presence for key'\n\
         yes=$(\"$SSH_ASKPASS\" \"The authenticity of host 'a.b (10.0.0.1)' can't be established.\n\
         ED25519 key fingerprint is SHA256:abc.\nAre you sure you want to continue connecting (yes/no/[fingerprint])? \")\n\
         [ \"$yes\" = yes ] || { echo 'Host key verification failed.' >&2; exit 255; }\n\
         words=$(\"$SSH_ASKPASS\" \"Enter passphrase for key '/home/ann/.ssh/id': \")\n\
         [ \"$words\" = 'open sesame' ] || { echo 'git@a.b: Permission denied (publickey).' >&2; exit 255; }\n\
         for last; do :; done\neval \"$last\"\n",
    )?;
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(app.path("ssh"), fs::Permissions::from_mode(0o755))?;
    }
    app.set("GIT_SSH", app.path("ssh"));
    let program = app.program()?;
    let there = Address::typed(&format!(
        "ssh://git@a.b{}",
        address.replace(' ', "%20").replace('ü', "%C3%BC")
    ))?;
    let look = |words: &'static str, agrees: bool| {
        let answer = move |question: wrensmith_git::ask::Question| match question.is_yes_or_no() {
            true if agrees => question.agree(),
            true => question.answer(Secret::typed("no".into())),
            false => question.answer(Secret::typed(words.into())),
        };
        let ears = Ears::new(&answer);
        let hear = |news| ears.hear(news);
        let looked = program.look_at(&there, &Watch::new(&hear, &|| true));
        (looked, ears.questions.take())
    };
    let (looked, questions) = look("open sesame", true);
    assert_eq!(looked.map_err(|error| told(&error))?.branches.len(), 2);
    assert_eq!(questions.len(), 3, "{questions:?}");
    assert!(questions[0].starts_with("Notice"), "{questions:?}");
    assert!(questions[1].starts_with("NewServer") && questions[1].contains("SHA256:abc"));
    assert!(questions[2].starts_with("Passphrase") && questions[2].contains("/home/ann/.ssh/id"));
    assert!(matches!(
        problem(look("wrong words", true).0)?,
        Problem::SignIn
    ));
    assert!(matches!(problem(look("", false).0)?, Problem::ServerKey));
    Ok(())
}

/// The reason is another one than for a slow start, and trying again does not help. Only macOS starts every
/// program through the app, so only there it cannot start any.
#[cfg(target_os = "macos")]
#[test]
fn a_git_that_cannot_be_started_is_told_with_the_reason() -> Answer {
    use wrensmith_git::GitProgram;
    let app = App::new()?;
    let mut setup = app.setup()?;
    // Every program starts through the file of the app, and this one is gone.
    app.write("gone", "")?;
    let mut programs =
        wrensmith_process::Setup::new(app.variables(), app.path("gone"), app.path("gone records"));
    programs.asks_the_system = false;
    setup.programs = std::sync::Arc::new(wrensmith_process::Programs::open(programs)?);
    let Err(error) = GitProgram::open(setup) else {
        return Err("it cannot start".into());
    };
    let NoGit::NotStarted(why) = &error else {
        return Err(format!("{error:?}").into());
    };
    assert_ne!(why, "");
    assert_eq!(error.help(), []);
    Ok(())
}

/// On macOS the app becomes each program, and something can hold it up there for long.
#[cfg(target_os = "macos")]
#[test]
fn a_git_that_starts_slowly_is_waited_for_and_never_missing() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::{Duration, Instant};
    use wrensmith_git::{GitProgram, News};
    let app = App::new()?;
    let game = app.game()?;
    let hangs = app.path("hangs");
    app.write(
        "slow-app",
        format!(
            "#!/bin/sh\n[ -f '{}' ] && exec sleep 1000\nexec '{}' \"$@\"\n",
            hangs.display(),
            env!("CARGO_BIN_EXE_wrensmith_git_helper")
        ),
    )?;
    fs::set_permissions(app.path("slow-app"), fs::Permissions::from_mode(0o755))?;
    let environment = app.variables();
    let mut slow =
        wrensmith_process::Setup::new(environment, app.path("slow-app"), app.path("slow"));
    slow.asks_the_system = false;
    slow.start_limit = Duration::from_secs(6);
    let programs = std::sync::Arc::new(wrensmith_process::Programs::open(slow)?);
    let setup = || -> Result<wrensmith_git::Setup, Box<dyn std::error::Error>> {
        let mut setup = app.setup()?;
        setup.programs = std::sync::Arc::clone(&programs);
        Ok(setup)
    };
    let repository = GitProgram::open(setup()?)?.repository(&app.trust(&game.folder)?)?;
    repository.state(&quiet())?;

    fs::write(&hangs, "")?;
    let Err(error) = GitProgram::open(setup()?) else {
        return Err("it cannot start".into());
    };
    assert!(matches!(error, NoGit::NoAnswer), "{error:?}");
    assert_eq!(error.help(), []);
    let slowly = Cell::new(0);
    let hear = |news| {
        if matches!(news, News::StartsSlowly) {
            slowly.set(slowly.get() + 1);
        }
    };
    let late = repository.state(&Watch::new(&hear, &|| true));
    let Err(error) = late else {
        return Err("it cannot start".into());
    };
    assert_eq!(error.problem().next_step(), NextStep::TryAgain, "{error:?}");
    assert_eq!(slowly.get(), 1);
    // The person stops the wait after the app told it.
    slowly.set(0);
    let begin = Instant::now();
    let stopped = repository.state(&Watch::new(&hear, &|| slowly.get() == 0));
    assert!(matches!(problem(stopped)?, Problem::Stopped));
    assert!(
        begin.elapsed() < Duration::from_secs(5),
        "{:?}",
        begin.elapsed()
    );
    fs::remove_file(&hangs)?;
    repository.state(&quiet())?;
    Ok(())
}

#[test]
fn without_git_the_app_says_how_to_get_it() -> Answer {
    use wrensmith_build::computer::{Help, State};
    use wrensmith_project::System;
    let mut app = App::new()?;
    fs::create_dir_all(app.path("empty"))?;
    app.set("PATH", app.path("empty"));
    let mut pages = Vec::new();
    for system in [System::Windows, System::MacOs, System::Linux] {
        let mut setup = app.setup()?;
        setup.places.system = system;
        let Err(NoGit::Computer(checked)) = wrensmith_git::GitProgram::open(setup) else {
            return Err("there is no Git".into());
        };
        assert!(matches!(checked.state, State::Missing(_)), "{checked:?}");
        pages.extend(NoGit::Computer(checked).help().to_vec());
    }
    let page = |system| Help::Page(system);
    let expected = [
        "https://git-scm.com/install/windows",
        "https://git-scm.com/install/mac",
        "https://git-scm.com/install/linux",
    ];
    assert_eq!(pages, expected.map(page));
    Ok(())
}

/// The usual Git is there, and it is not the one that the person wants.
#[test]
fn a_chosen_git_that_is_gone_is_told_by_its_place() -> Answer {
    use wrensmith_build::computer::{State, WhyUnknown};
    use wrensmith_process::UserChoice;
    let app = App::new()?;
    let setup = app.setup()?;
    let programs = std::sync::Arc::clone(&setup.programs);
    let git = wrensmith_git::GitProgram::open(setup)?;
    let gone = app.path("gone/git");
    programs.choose("git", Some(UserChoice::made_by_the_user(gone.clone())))?;
    let Err(error) = git.large_files(&Watch::new(&|_| {}, &|| true)) else {
        return Err("another Git was started".into());
    };
    let problem = error.into_problem();
    assert_eq!(problem.next_step(), wrensmith_git::NextStep::ChooseGit);
    let is_told =
        matches!(&problem, wrensmith_git::Problem::ChosenGitIsNotThere(place) if *place == gone);
    assert!(is_told, "{problem:?}");
    let mut setup = app.setup()?;
    setup.programs = programs;
    let Err(NoGit::Computer(checked)) = wrensmith_git::GitProgram::open(setup) else {
        return Err("another Git was started".into());
    };
    let why = WhyUnknown::ChosenDoesNotStart(gone);
    assert_eq!(checked.state, State::Unknown(why));
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_old_git_is_too_old() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    use wrensmith_build::computer::State;
    let mut app = App::new()?;
    for (version, works) in [("2.33.9", false), ("2.34.0", true), ("2.55", true)] {
        app.write(
            "tools/git",
            format!("#!/bin/sh\necho git version {version}\n"),
        )?;
        fs::set_permissions(app.path("tools/git"), fs::Permissions::from_mode(0o755))?;
        app.set("PATH", app.path("tools"));
        match wrensmith_git::GitProgram::open(app.setup()?) {
            Ok(_) => assert!(works, "{version}"),
            Err(NoGit::Computer(checked)) => {
                assert!(
                    !works && matches!(checked.state, State::TooOld { .. }),
                    "{checked:?}"
                );
                assert_eq!(checked.help.len(), 1);
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
