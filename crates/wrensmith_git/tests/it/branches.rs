// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Branches, without losing anything (GIT-5).

use std::fs;

use wrensmith_git::{Branch, BranchName, CommitId, Place, Problem, WithoutBranch};

use crate::support::{Answer, App, Game, listed, problem, quiet, told};

fn branch(name: &str) -> Result<Place, Box<dyn std::error::Error>> {
    Ok(Place::Branch(BranchName::new(name)?))
}

fn names(branches: &[Branch]) -> Vec<String> {
    branches
        .iter()
        .map(|branch| branch.name.to_string())
        .collect()
}

#[test]
fn a_branch_is_made_opened_renamed_and_deleted() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "changed")?;
    let repository = game.open()?;
    let open = || -> Result<String, Box<dyn std::error::Error>> {
        game.git(&["branch", "--show-current"])
    };
    let night = BranchName::new("feature/night")?;
    repository.make_branch(&night, &Place::Here, &quiet())?;
    assert_eq!(open()?, "main");
    let again = repository.make_branch(&night, &Place::Here, &quiet());
    assert!(matches!(problem(again)?, Problem::NameTaken));
    // To Git a branch cannot be a folder too.
    let below = BranchName::new("feature/night/sky")?;
    let below = repository.make_branch(&below, &Place::Here, &quiet());
    assert!(matches!(problem(below)?, Problem::NameTaken));

    repository.switch(&branch("feature/night")?, WithoutBranch::Refuse, &quiet())?;
    assert_eq!(open()?, "feature/night");
    // Changes come along.
    assert_eq!(game.read("src/main.rs")?, "changed");
    let deleted = repository.delete_branch(&night, true, &quiet());
    assert!(matches!(problem(deleted)?, Problem::BranchInUse(name) if name == night));

    let evening = BranchName::new("feature/evening")?;
    repository.rename_branch(&night, &evening, &quiet())?;
    assert_eq!(open()?, "feature/evening");
    let taken = repository.rename_branch(&evening, &BranchName::new("main")?, &quiet());
    assert!(matches!(problem(taken)?, Problem::NameTaken));
    let gone = repository.rename_branch(&night, &BranchName::new("x")?, &quiet());
    assert!(matches!(problem(gone)?, Problem::NoSuchPlace));

    game.git(&["commit", "--quiet", "--all", "--message", "Only here"])?;
    repository.switch(&branch("main")?, WithoutBranch::Refuse, &quiet())?;
    let last = game.git(&["rev-parse", "feature/evening"])?;
    let refused = repository.delete_branch(&evening, false, &quiet());
    assert!(
        matches!(problem(refused)?, Problem::NotMerged { last: tip, .. } if tip.as_str() == last)
    );
    let deleted = repository.delete_branch(&evening, true, &quiet())?;
    assert_eq!(names(&repository.branches(&quiet())?.here), ["main"]);
    // What is deleted can come back.
    repository.make_branch(&evening, &Place::Commit(deleted.last), &quiet())?;
    assert_eq!(game.git(&["rev-parse", "feature/evening"])?, last);
    Ok(())
}

#[test]
fn a_new_branch_can_start_anywhere() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["tag", "--annotate", "--message", "One", "v1"])?;
    game.write("two", "x")?;
    game.save("Two")?;
    game.with_server()?;
    game.git(&["push", "--quiet", "origin", "main:feature/theirs"])?;
    game.git(&["fetch", "--quiet"])?;
    let repository = game.open()?;
    let on_server = |name: &str| BranchName::new(name).map(Place::OnServer);
    let old = BranchName::new("old")?;
    repository
        .make_and_open_branch(
            &old,
            &Place::Tag("v1".into()),
            WithoutBranch::Refuse,
            &quiet(),
        )
        .map_err(|error| told(&error))?;
    assert!(!game.folder.join("two").exists());

    // A new branch from `origin/main` is not `main`, so a push must not go there.
    let own = BranchName::new("own")?;
    repository.make_branch(&own, &on_server("origin/main")?, &quiet())?;
    let target = repository.push_target(&own, &quiet())?;
    assert_eq!(
        (target.there.to_string(), target.at),
        ("own".to_owned(), None)
    );

    repository
        .switch(
            &on_server("origin/feature/theirs")?,
            WithoutBranch::Refuse,
            &quiet(),
        )
        .map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    let open = state.head.branch().ok_or("no branch")?;
    assert_eq!(open.to_string(), "feature/theirs");
    assert_eq!(
        state.upstream.ok_or("no upstream")?.name.raw(),
        "origin/feature/theirs"
    );
    let twice = repository.switch(
        &on_server("origin/feature/theirs")?,
        WithoutBranch::Refuse,
        &quiet(),
    );
    assert!(matches!(problem(twice)?, Problem::NameTaken));
    for nowhere in [
        branch("feature")?,
        Place::Tag("v2".into()),
        on_server("origin/no")?,
    ] {
        let switched = repository.switch(&nowhere, WithoutBranch::Refuse, &quiet());
        assert!(
            matches!(problem(switched)?, Problem::NoSuchPlace),
            "{nowhere:?}"
        );
    }
    Ok(())
}

#[test]
fn no_work_is_written_over_by_another_branch() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write(".gitignore", ".env\nsecret/\n")?;
    game.save("Ignore")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.write("untracked", "theirs\n")?;
    game.write(".env", "theirs\n")?;
    game.write("secret", "a file where a folder is\n")?;
    game.git(&["add", "--force", "."])?;
    game.git(&["commit", "--quiet", "--message", "Theirs"])?;
    game.git(&["switch", "--quiet", "main"])?;
    let repository = game.open()?;
    let other = branch("other")?;
    for (name, text) in [
        ("src/main.rs", "mine"),
        ("untracked", "mine"),
        // Git itself writes over this one without a word.
        (".env", "mine"),
        ("secret/key", "mine"),
    ] {
        let before = game.read(name).ok();
        game.write(name, text)?;
        let switched = repository.switch(&other, WithoutBranch::Refuse, &quiet());
        let Problem::WouldOverwrite(files) = problem(switched)? else {
            return Err(format!("{name} is in the way").into());
        };
        let files: Vec<String> = files.iter().map(ToString::to_string).collect();
        assert_eq!(files, [name]);
        assert_eq!(game.read(name)?, text);
        assert_eq!(game.git(&["branch", "--show-current"])?, "main");
        match before {
            Some(before) => game.write(name, before)?,
            None => fs::remove_file(game.folder.join(name))?,
        }
    }
    fs::remove_dir(game.folder.join("secret"))?;
    repository
        .switch(&other, WithoutBranch::Refuse, &quiet())
        .map_err(|error| told(&error))?;
    assert_eq!(game.read(".env")?, "theirs\n");
    // Back again, a folder of another branch is no obstacle.
    repository
        .switch(&branch("main")?, WithoutBranch::Refuse, &quiet())
        .map_err(|error| told(&error))?;
    assert_eq!(listed(&repository.state(&quiet())?), [""; 0]);
    Ok(())
}

#[test]
fn a_folder_that_becomes_a_file_is_no_obstacle() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("rock/one", "1")?;
    game.write("Tree.glb", "tree")?;
    game.save("A folder")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.git(&["rm", "--quiet", "-r", "rock"])?;
    game.write("rock", "a file")?;
    game.git(&["mv", "Tree.glb", "tree.glb"])?;
    game.save("A file")?;
    let repository = game.open()?;
    for name in ["main", "other", "main"] {
        repository
            .switch(&branch(name)?, WithoutBranch::Refuse, &quiet())
            .map_err(|error| told(&error))?;
        assert!(listed(&repository.state(&quiet())?).is_empty(), "{name}");
    }
    assert_eq!(game.read("rock/one")?, "1");
    Ok(())
}

#[test]
fn commits_without_a_branch_do_not_get_out_of_sight() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let start = game.git(&["rev-parse", "HEAD"])?;
    let repository = game.open()?;
    let start = CommitId::read(&start).ok_or("a commit")?;
    repository.switch(&Place::Commit(start), WithoutBranch::Refuse, &quiet())?;
    // A branch leads here, so nothing gets lost.
    repository.switch(&branch("main")?, WithoutBranch::Refuse, &quiet())?;
    game.git(&["switch", "--quiet", "--detach"])?;
    game.write("alone", "x")?;
    game.save("Alone")?;
    let switched = repository.switch(&branch("main")?, WithoutBranch::Refuse, &quiet());
    assert!(matches!(
        problem(switched)?,
        Problem::NoBranchLeadsHere { .. }
    ));
    // A new branch here keeps them.
    let kept = BranchName::new("kept")?;
    repository.make_and_open_branch(&kept, &Place::Here, WithoutBranch::Refuse, &quiet())?;
    game.git(&["switch", "--quiet", "--detach"])?;
    game.write("alone", "y")?;
    game.save("Alone again")?;
    repository.switch(&branch("main")?, WithoutBranch::Leave, &quiet())?;
    Ok(())
}

#[test]
fn nothing_opens_in_the_middle_of_a_merge() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    assert!(game.git(&["merge", "other"]).is_err());
    let repository = game.open()?;
    let switched = repository.switch(&branch("other")?, WithoutBranch::Refuse, &quiet());
    assert!(matches!(problem(switched)?, Problem::GoingOn(_)));
    Ok(())
}

#[test]
fn a_branch_in_another_worktree_is_in_use() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let there = app.path("there").display().to_string();
    game.git(&["worktree", "add", "--quiet", "-b", "other", &there])?;
    let repository = game.open()?;
    let switched = repository.switch(&branch("other")?, WithoutBranch::Refuse, &quiet());
    assert!(matches!(problem(switched)?, Problem::BranchInUse(_)));
    let other = BranchName::new("other")?;
    let deleted = repository.delete_branch(&other, true, &quiet());
    assert!(matches!(problem(deleted)?, Problem::BranchInUse(_)));
    let listed = repository.branches(&quiet())?.here;
    let listed = listed
        .iter()
        .find(|branch| branch.name == other)
        .ok_or("no branch")?;
    let folder = listed.open_in.as_ref().ok_or("it is open there")?;
    assert_eq!(
        folder.raw().canonicalize()?,
        app.path("there").canonicalize()?
    );
    // The worktree itself is a project too.
    let there = Game {
        app: &app,
        folder: app.path("there"),
    };
    there.write("src/main.rs", "changed")?;
    let state = there.open()?.state(&quiet())?;
    assert_eq!(state.head.branch(), Some(&other));
    Ok(())
}

/// This hook runs when everything is done, and Git still ends with its code.
#[test]
fn a_hook_after_a_switch_cannot_undo_it() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["branch", "other"])?;
    game.hook("post-checkout", "echo 'cannot install' >&2; exit 1")?;
    let repository = game.open()?;
    let words = repository.switch(&branch("other")?, WithoutBranch::Refuse, &quiet());
    assert_eq!(
        words.map_err(|error| told(&error))?.shown(),
        "cannot install"
    );
    assert_eq!(game.git(&["branch", "--show-current"])?, "other");
    Ok(())
}

#[test]
fn merged_branches_are_cleaned_up_and_no_others() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    for number in 0..60 {
        game.git(&["branch", &format!("done/{number}")])?;
    }
    game.git(&["switch", "--quiet", "--create", "work"])?;
    game.write("work", "x")?;
    game.save("Work")?;
    // The server is ahead of the copy of `main` here, and that one counts.
    game.git(&["push", "--quiet", "origin", "work:main"])?;
    game.git(&["switch", "--quiet", "--create", "open"])?;
    game.write("open", "x")?;
    game.save("Not merged")?;
    game.git(&["branch", "not merged".replace(' ', "-").as_str()])?;
    let repository = game.open()?;
    let branches = repository.branches(&quiet())?;
    assert_eq!(
        branches.main,
        Some(Place::OnServer(BranchName::new("origin/main")?))
    );
    let merged: Vec<Branch> = branches
        .here
        .iter()
        .filter(|branch| branch.is_merged)
        .cloned()
        .collect();
    assert_eq!(merged.len(), 62, "{:?}", names(&merged));
    // One gets a new commit after the person saw the list.
    game.git(&["branch", "--force", "done/7", "open"])?;
    let cleaned = repository.clean_up(&branches.here, &quiet())?;
    assert_eq!(cleaned.deleted.len(), 61);
    let mut kept: Vec<String> = cleaned.kept.iter().map(ToString::to_string).collect();
    kept.sort();
    assert_eq!(kept, ["done/7", "not-merged", "open"]);
    let mut left = names(&repository.branches(&quiet())?.here);
    left.sort();
    assert_eq!(left, ["done/7", "not-merged", "open"]);
    Ok(())
}
