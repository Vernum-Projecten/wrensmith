// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Other repositories inside the project can name programs in their settings, and nobody was asked about
//! them (T-29).

use std::fs;

use wrensmith_git::{
    BranchName, Change, Choice, Gone, Join, Place, Problem, Pulled, Repository, WithoutBranch,
};

use crate::support::{
    Answer, App, Game, file, listed, new_commit, problem, quiet, throw, told, whole,
};
use crate::throwing::Everything;

/// Makes a repository whose settings name a program for everything that Git starts by itself.
fn evil(game: &Game<'_>, name: &str) -> Answer {
    let nested = Game {
        app: game.app,
        folder: game.folder.join(name),
    };
    fs::create_dir_all(&nested.folder)?;
    nested.git(&["init", "--quiet"])?;
    nested.write("file", "one\n")?;
    nested.save("Inside")?;
    let alarm = game.app.alarm();
    let program = game
        .app
        .path("alarm program")
        .display()
        .to_string()
        .replace('\\', "/");
    game.app
        .write("alarm program", format!("#!/bin/sh\n{alarm}\nexit 1\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(
            game.app.path("alarm program"),
            fs::Permissions::from_mode(0o755),
        )?;
    }
    for setting in ["core.fsmonitor", "diff.external"] {
        nested.git(&["config", setting, &format!("'{program}'")])?;
    }
    for setting in ["filter.x.clean", "filter.x.smudge", "diff.x.textconv"] {
        nested.git(&["config", setting, &alarm])?;
    }
    nested.write(".gitattributes", "* filter=x diff=x\n")?;
    nested.write("file", "two\n")?;
    for hook in [
        "post-checkout",
        "pre-commit",
        "post-index-change",
        "reference-transaction",
    ] {
        nested.hook(hook, &alarm)?;
    }
    Ok(())
}

/// The alarm works, so its silence means something.
#[test]
fn git_itself_starts_the_program_of_a_nested_repository() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    evil(&game, "nested")?;
    fs::remove_file(app.path("alarm")).or_else(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })?;
    game.git(&["add", "--all"])?;
    game.git(&["add", "--all"])?;
    assert!(app.alarm_rang());
    Ok(())
}

/// Makes a repository with a server, and two others inside it. Only one of them is in the index.
fn with_nested(app: &App) -> Result<Game<'_>, Box<dyn std::error::Error>> {
    let game = app.game()?;
    game.with_server()?;
    evil(&game, "loose")?;
    evil(&game, "deep/linked")?;
    // The project can ask Git to look into a submodule, against our own setting.
    game.write(
        ".gitmodules",
        "[submodule \"linked\"]\n\tpath = deep/linked\n\turl = ./linked\n\tignore = none\n",
    )?;
    game.git(&["add", ".gitmodules"])?;
    // This one is in the index, as `git add` puts it there, and no `.gitmodules` names it.
    game.git(&["update-index", "--add", "deep/linked"])?;
    app.git(
        &game.folder,
        &[
            "-c",
            "diff.ignoreSubmodules=dirty",
            "commit",
            "--quiet",
            "--message",
            "A link",
        ],
    )?;
    game.git(&["push", "--quiet"])?;
    if app.alarm_rang() {
        fs::remove_file(app.path("alarm"))?;
    }
    Ok(game)
}

fn is_silent(app: &App, what: &str) -> Answer {
    if app.alarm_rang() {
        return Err(format!("{what} started a program of a nested repository").into());
    }
    Ok(())
}

fn commit(repository: &Repository, names: &[&str]) -> Answer {
    let state = repository.state(&quiet())?;
    let new = new_commit("Files", whole(&state, names)?);
    let committed = repository
        .commit(&new, &quiet())
        .map_err(|error| told(&error))?;
    assert!(committed.left.is_none());
    Ok(())
}

#[test]
fn looking_and_committing_starts_no_program_of_a_nested_repository() -> Answer {
    let app = App::new()?;
    let game = with_nested(&app)?;
    let repository = game.open()?;
    game.write("src/main.rs", "changed\n")?;
    game.write("new", "new\n")?;
    let state = repository.state_with_ignored(&quiet())?;
    is_silent(&app, "the state")?;
    assert_eq!(listed(&state), ["new New", "src/main.rs Changed"]);
    let nested: Vec<String> = state.repositories.iter().map(ToString::to_string).collect();
    assert_eq!(nested, ["loose"]);
    let chosen = new_commit("No", vec![Choice::Whole(state.repositories[0].clone())]);
    let refused = problem(repository.commit(&chosen, &quiet()))?;
    assert!(matches!(refused, Problem::AnotherRepository(_)));

    for changed in &state.files {
        repository
            .changes(changed, &quiet())
            .map_err(|error| told(&error))?;
    }
    is_silent(&app, "looking at changes")?;
    commit(&repository, &["src/main.rs", "new"])?;
    is_silent(&app, "a commit")?;

    // Another commit of the linked repository is a change of this one.
    let linked = Game {
        app: &app,
        folder: game.folder.join("deep/linked"),
    };
    linked.git(&[
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/nowhere",
        "commit",
        "--quiet",
        "--allow-empty",
        "--message",
        "x",
    ])?;
    if app.alarm_rang() {
        fs::remove_file(app.path("alarm"))?;
    }
    let state = repository.state(&quiet())?;
    let link = file(&state, "deep/linked")?;
    assert_eq!(link.change, Change::Changed);
    assert!(matches!(
        problem(repository.changes(&link, &quiet()))?,
        Problem::AnotherRepository(_)
    ));
    commit(&repository, &["deep/linked"])?;
    is_silent(&app, "a commit of a link")?;
    Ok(())
}

#[test]
fn branches_and_servers_start_no_program_of_a_nested_repository() -> Answer {
    let app = App::new()?;
    let game = with_nested(&app)?;
    let repository = game.open()?;
    let side = BranchName::new("side")?;
    repository.make_and_open_branch(&side, &Place::Here, WithoutBranch::Refuse, &quiet())?;
    game.write("src/main.rs", "side\n")?;
    commit(&repository, &["src/main.rs"])?;
    let main = Place::Branch(BranchName::new("main")?);
    repository
        .switch(&main, WithoutBranch::Refuse, &quiet())
        .map_err(|error| told(&error))?;
    repository.delete_branch(&side, true, &quiet())?;
    game.write("mine", "x\n")?;
    commit(&repository, &["mine"])?;
    is_silent(&app, "work on branches")?;

    game.somebody_pushes("theirs", "x")?;
    let pulled = repository
        .pull(Join::Merge, &quiet())
        .map_err(|error| told(&error))?;
    assert_eq!(pulled, Pulled::Joined);
    is_silent(&app, "a merge")?;
    game.somebody_pushes("more", "x")?;
    let pulled = repository
        .pull(Join::Rebase, &quiet())
        .map_err(|error| told(&error))?;
    assert_eq!(pulled, Pulled::Joined);
    is_silent(&app, "a rebase")?;
    let target = repository.push_target(&BranchName::new("main")?, &quiet())?;
    repository
        .push(&target, &wrensmith_git::Force::No, &quiet())
        .map_err(|error| told(&error))?;
    repository.fetch(None, Gone::Forget, &quiet())?;
    is_silent(&app, "a push and a fetch")?;

    game.somebody_pushes("src/main.rs", "theirs\n")?;
    game.write("src/main.rs", "ours\n")?;
    commit(&repository, &["src/main.rs"])?;
    for join in [Join::Merge, Join::Rebase] {
        let pulled = repository
            .pull(join, &quiet())
            .map_err(|error| told(&error))?;
        assert!(matches!(pulled, Pulled::Conflicts(_)), "{pulled:?}");
        is_silent(&app, "a conflict")?;
        repository
            .leave(false, &Everything, &quiet())
            .map_err(|error| told(&error))?;
        is_silent(&app, "leaving a merge or a rebase")?;
    }
    repository.pull(Join::Rebase, &quiet())?;
    game.write("src/main.rs", "both\n")?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let done = repository.go_on(&solved, false, &quiet());
    assert_eq!(
        done.map_err(|error| told(&error))?,
        wrensmith_git::WentOn::ToTheEnd
    );
    is_silent(&app, "going on with a rebase")?;

    game.write("src/main.rs", "bad\n")?;
    game.write("bad", "bad\n")?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs", "bad"])?;
    throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
    is_silent(&app, "throwing away")?;
    repository.tidy(&quiet()).map_err(|error| told(&error))?;
    is_silent(&app, "tidying")?;
    Ok(())
}
