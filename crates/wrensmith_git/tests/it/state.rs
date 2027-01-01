// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state of a repository (GIT-1).

use std::cell::Cell;
use std::fs;

use wrensmith_git::{Apart, Change, Conflict, GoingOn, Head, InIndex, Problem, Watch};

use crate::support::{Answer, App, file, listed, problem, quiet};

#[test]
fn every_change_shows_as_what_it_is() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for name in ["gone", "moved", "moved with git", "taken out", "changed"] {
        game.write(name, format!("the text of {name}\n").repeat(9))?;
    }
    game.write(".gitignore", "target/\n*.log\n")?;
    game.save("More")?;
    game.write("changed", "something else\n")?;
    fs::remove_file(game.folder.join("gone"))?;
    fs::create_dir_all(game.folder.join("deep"))?;
    fs::rename(game.folder.join("moved"), game.folder.join("deep/moved"))?;
    game.git(&["mv", "moved with git", "deep/with git"])?;
    game.git(&["rm", "--quiet", "--cached", "taken out"])?;
    game.write("new", "new\n")?;
    game.write("staged", "new\n")?;
    game.git(&["add", "staged"])?;
    game.write("only in index", "new\n")?;
    game.git(&["add", "only in index"])?;
    fs::remove_file(game.folder.join("only in index"))?;
    game.write("target/debug/game", "")?;
    game.write("a.log", "")?;

    let index = fs::read(game.folder.join(".git/index"))?;
    let repository = game.open()?;
    let state = repository.state_with_ignored(&quiet())?;
    let expected = [
        "changed Changed",
        "deep/moved moved from moved",
        "deep/with git moved from moved with git",
        "gone Deleted",
        "new New",
        "only in index OnlyInIndex",
        "staged New",
        "taken out TakenOut",
    ];
    assert_eq!(listed(&state), expected);
    assert_eq!(file(&state, "staged")?.index, InIndex::Same);
    assert_eq!(file(&state, "new")?.index, InIndex::Nothing);
    let ignored: Vec<String> = state.ignored.iter().map(ToString::to_string).collect();
    assert_eq!(ignored, ["a.log", "target"]);
    assert_eq!(repository.state(&quiet())?.ignored, []);
    // Looking writes nothing, also not what Git would do on the side.
    assert_eq!(fs::read(game.folder.join(".git/index"))?, index);
    Ok(())
}

#[test]
fn a_project_deep_in_a_repository_shows_all_of_it() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("tools/x", "x")?;
    game.write("games/island/y", "y")?;
    game.save("More")?;
    game.write("tools/x", "other")?;
    game.write("games/island/y", "other")?;
    let git = app.trust(&game.folder.join("games/island"))?;
    let repository = app.program()?.repository(&git)?;
    assert_eq!(
        repository.top().canonicalize()?,
        game.folder.canonicalize()?
    );
    let state = repository.state(&quiet())?;
    assert_eq!(
        listed(&state),
        ["games/island/y Changed", "tools/x Changed"]
    );
    let what = crate::support::whole(&state, &["tools/x"])?;
    repository.commit(&crate::support::new_commit("Tools", what), &quiet())?;
    assert_eq!(game.committed("tools/x")?, "other");
    assert_eq!(game.committed("games/island/y")?, "y");
    Ok(())
}

#[test]
fn a_new_repository_has_a_branch_and_no_commit() -> Answer {
    let app = App::new()?;
    let folder = app.path("game");
    fs::create_dir_all(&folder)?;
    app.git(&folder, &["init", "--quiet"])?;
    app.write("game/a", "a")?;
    let repository = app.program()?.repository(&app.trust(&folder)?)?;
    let state = repository.state(&quiet())?;
    let Head::Branch { name, last: None } = &state.head else {
        return Err(format!("{:?}", state.head).into());
    };
    assert_eq!(name.to_string(), "main");
    assert_eq!(listed(&state), ["a New"]);
    assert_eq!(state.fetched, None);
    Ok(())
}

#[test]
fn a_folder_without_a_repository_says_so() -> Answer {
    let app = App::new()?;
    app.write("game/a", "a")?;
    let git = app.trust(&app.path("game"))?;
    let opened = app.program()?.repository(&git);
    assert!(matches!(problem(opened)?, Problem::NoRepository));
    app.git(&app.path(""), &["init", "--quiet", "--bare", "bare"])?;
    let git = app.trust(&app.path("bare"))?;
    let opened = app.program()?.repository(&git);
    assert!(matches!(problem(opened)?, Problem::NoFiles));
    Ok(())
}

#[test]
fn what_goes_on_is_known() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    let repository = game.open()?;
    let is = || -> Result<Option<GoingOn>, Box<dyn std::error::Error>> {
        Ok(repository.state(&quiet())?.going_on)
    };
    assert_eq!(is()?, None);

    assert!(game.git(&["merge", "--quiet", "other"]).is_err());
    assert_eq!(is()?, Some(GoingOn::Merge));
    let conflict = file(&repository.state(&quiet())?, "src/main.rs")?;
    assert_eq!(conflict.change, Change::Conflict(Conflict::BothChanged));
    let proposed = repository.proposed_message()?.ok_or("no message")?;
    assert_eq!(proposed.raw(), "Merge branch 'other'");
    game.git(&["merge", "--abort"])?;

    assert!(game.git(&["cherry-pick", "other"]).is_err());
    assert_eq!(is()?, Some(GoingOn::CherryPick));
    game.git(&["cherry-pick", "--abort"])?;
    assert!(game.git(&["revert", "--no-edit", "other"]).is_err());
    assert_eq!(is()?, Some(GoingOn::Revert));
    game.git(&["revert", "--abort"])?;

    assert!(game.git(&["rebase", "--quiet", "other"]).is_err());
    let Some(GoingOn::Rebase { branch, at, .. }) = is()? else {
        return Err("no rebase".into());
    };
    assert_eq!(branch.map(|name| name.to_string()).as_deref(), Some("main"));
    assert_eq!(at, Some((1, 1)));
    game.git(&["rebase", "--abort"])?;

    game.git(&["bisect", "start"])?;
    assert_eq!(is()?, Some(GoingOn::Bisect));
    game.git(&["bisect", "reset"])?;
    assert_eq!(is()?, None);
    Ok(())
}

/// Newer versions of Git can keep branches in tables, and then some of these are no files.
#[test]
fn the_newer_way_to_keep_branches_works_too() -> Answer {
    let app = App::new()?;
    let folder = app.path("game");
    fs::create_dir_all(&folder)?;
    if app
        .git(&folder, &["init", "--quiet", "--ref-format=reftable"])
        .is_err()
    {
        // This Git does not have it.
        return Ok(());
    }
    let game = crate::support::Game { app: &app, folder };
    game.write("a", "a\n")?;
    game.save("The start")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("a", "theirs\n")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("a", "ours\n")?;
    game.save("Ours")?;
    let repository = game.open()?;
    assert!(game.git(&["cherry-pick", "other"]).is_err());
    let state = repository.state(&quiet())?;
    assert_eq!(state.going_on, Some(GoingOn::CherryPick));
    assert_eq!(repository.branches(&quiet())?.here.len(), 2);
    game.git(&["cherry-pick", "--abort"])?;
    for number in ["one", "two"] {
        game.write(number, number)?;
        let what = crate::support::whole(&repository.state(&quiet())?, &[number])?;
        let new = crate::support::new_commit(number, what);
        let committed = repository.commit(&new, &quiet());
        let committed = committed.map_err(|error| crate::support::told(&error))?;
        assert_eq!(game.git(&["rev-parse", "HEAD"])?, committed.commit.as_str());
        assert!(committed.left.is_none(), "{committed:?}");
    }
    Ok(())
}

#[test]
fn a_commit_without_a_branch_is_no_branch() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    game.git(&["switch", "--quiet", "--detach"])?;
    let state = repository.state(&quiet())?;
    assert!(matches!(&state.head, Head::Commit(_)), "{:?}", state.head);
    // Git shows this name for no branch, and somebody can still take it.
    game.git(&["switch", "--quiet", "--create", "(detached)"])?;
    let state = repository.state(&quiet())?;
    let branch = state.head.branch().ok_or("no branch")?;
    assert_eq!(branch.to_string(), "(detached)");
    Ok(())
}

#[test]
fn the_distance_to_the_server_is_told() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    game.somebody_pushes("theirs", "x")?;
    game.write("mine", "x")?;
    game.save("Mine")?;
    game.write("mine", "y")?;
    game.save("Mine too")?;
    let repository = game.open()?;
    let apart = |ahead, behind| Some(Apart { ahead, behind });
    let upstream = repository.state(&quiet())?.upstream.ok_or("no upstream")?;
    assert_eq!(upstream.name.raw(), "origin/main");
    assert_eq!(upstream.apart, apart(2, 0));
    game.git(&["fetch", "--quiet"])?;
    let state = repository.state(&quiet())?;
    let upstream = state.upstream.ok_or("no upstream")?;
    assert_eq!(upstream.apart, apart(2, 1));
    assert!(state.fetched.is_some());
    game.git(&["update-ref", "-d", "refs/remotes/origin/main"])?;
    let upstream = repository.state(&quiet())?.upstream.ok_or("no upstream")?;
    assert_eq!(upstream.apart, None);
    Ok(())
}

#[test]
fn a_look_can_be_stopped() -> Answer {
    let app = App::new()?;
    let repository = app.game()?.open()?;
    let stopped = Watch::new(&|_| {}, &|| false);
    assert!(matches!(
        problem(repository.state(&stopped))?,
        Problem::Stopped
    ));
    // Git runs already when this one says no.
    let asked = Cell::new(0);
    let goes_on = || {
        asked.set(asked.get() + 1);
        asked.get() < 2
    };
    let stopped = Watch::new(&|_| {}, &goes_on);
    assert!(matches!(
        problem(repository.state(&stopped))?,
        Problem::Stopped
    ));
    assert!(!repository.top().join(".git/index.lock").exists());
    repository.state(&quiet())?;
    Ok(())
}
