// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fetch, pull and push (GIT-1), with a server in a folder.

use std::cell::Cell;
use std::fs;

use wrensmith_git::{
    AddressProblem, BranchName, Force, GoingOn, Gone, Join, NextStep, Problem, Pulled, Pushed,
    Step, Watch,
};

use crate::support::{Answer, App, Ears, Game, listed, problem, quiet, told};

fn main_branch() -> Result<BranchName, Box<dyn std::error::Error>> {
    Ok(BranchName::new("main")?)
}

#[test]
fn commits_go_to_the_server_and_come_from_there() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let server = game.with_server()?;
    let repository = game.open()?;
    let [remote] =
        <[_; 1]>::try_from(repository.remotes(&quiet())?).map_err(|_other| "one server")?;
    assert_eq!(remote.name.to_string(), "origin");
    assert_eq!(remote.address?.folder(), Some("server"));

    let target = repository.push_target(&main_branch()?, &quiet())?;
    assert!(!target.becomes_upstream && target.at.is_some());
    assert_eq!(
        repository.push(&target, &Force::No, &quiet())?,
        Pushed::Nothing
    );
    game.write("mine", "x")?;
    game.save("Mine")?;
    let ears = Ears::new(&|question| question.refuse());
    let hear = |news| ears.hear(news);
    let watch = Watch::new(&hear, &|| true);
    let target = repository.push_target(&main_branch()?, &quiet())?;
    let pushed = repository
        .push(&target, &Force::No, &watch)
        .map_err(|error| told(&error))?;
    assert_eq!(pushed, Pushed::Done);
    assert!(
        ears.progress
            .borrow()
            .iter()
            .any(|progress| progress.step == Step::Sending)
    );
    assert_eq!(
        app.git(&server, &["rev-parse", "main"])?,
        game.git(&["rev-parse", "main"])?
    );

    game.somebody_pushes("theirs", "x")?;
    repository.fetch(None, Gone::Keep, &quiet())?;
    assert!(!game.folder.join("theirs").exists());
    assert_eq!(repository.pull(Join::AsSet, &quiet())?, Pulled::Forward);
    assert!(game.folder.join("theirs").exists());
    assert_eq!(repository.pull(Join::AsSet, &quiet())?, Pulled::Nothing);
    Ok(())
}

#[test]
fn a_new_branch_gets_one_on_the_server() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    let pushed = repository.push_target(&main_branch()?, &quiet());
    assert!(matches!(problem(pushed)?, Problem::NoRemote));
    assert!(matches!(
        problem(repository.pull(Join::AsSet, &quiet()))?,
        Problem::NoUpstream
    ));
    assert!(matches!(
        problem(repository.fetch(None, Gone::Keep, &quiet()))?,
        Problem::NoRemote
    ));
    let server = game.with_server()?;
    game.git(&["switch", "--quiet", "--create", "feature/night"])?;
    let night = BranchName::new("feature/night")?;
    let target = repository.push_target(&night, &quiet())?;
    assert!(target.becomes_upstream && target.at.is_none());
    repository
        .push(&target, &Force::No, &quiet())
        .map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert_eq!(
        state.upstream.ok_or("no upstream")?.name.raw(),
        "origin/feature/night"
    );
    app.git(&server, &["branch", "--delete", "--force", "feature/night"])?;
    repository.fetch(None, Gone::Keep, &quiet())?;
    assert_eq!(repository.branches(&quiet())?.on_servers.len(), 2);
    repository.fetch(None, Gone::Forget, &quiet())?;
    let branches = repository.branches(&quiet())?;
    assert_eq!(branches.on_servers.len(), 1);
    let night = branches
        .here
        .iter()
        .find(|branch| branch.name == night)
        .ok_or("no branch")?;
    assert_eq!(
        night.upstream.as_ref().and_then(|upstream| upstream.apart),
        None
    );
    assert!(matches!(
        problem(repository.pull(Join::AsSet, &quiet()))?,
        Problem::NoUpstream | Problem::NotThere | Problem::Other
    ));
    Ok(())
}

/// Both have a new commit in another file.
fn apart(app: &App) -> Result<Game<'_>, Box<dyn std::error::Error>> {
    let game = app.game()?;
    game.with_server()?;
    game.somebody_pushes("theirs", "x")?;
    game.write("mine", "x")?;
    game.save("Mine")?;
    Ok(game)
}

#[test]
fn the_person_chooses_how_two_ways_come_together() -> Answer {
    let app = App::new()?;
    let game = apart(&app)?;
    let repository = game.open()?;
    let target = repository.push_target(&main_branch()?, &quiet())?;
    let Err(refused) = repository.push(&target, &Force::No, &quiet()) else {
        return Err("the server has more".into());
    };
    assert!(
        matches!(refused.problem(), Problem::ServerHasMore),
        "{}",
        told(&refused)
    );
    assert_eq!(refused.problem().next_step(), NextStep::Pull);
    let before = game.git(&["rev-parse", "HEAD"])?;
    let pulled = problem(repository.pull(Join::AsSet, &quiet()))?;
    assert!(
        matches!(
            pulled,
            Problem::Diverged {
                ahead: 1,
                behind: 1
            }
        ),
        "{pulled:?}"
    );
    assert_eq!(game.git(&["rev-parse", "HEAD"])?, before);

    let parents = || -> Result<usize, Box<dyn std::error::Error>> {
        Ok(game.git(&["log", "-1", "--format=%p"])?.split(' ').count())
    };
    assert_eq!(repository.pull(Join::Merge, &quiet())?, Pulled::Joined);
    assert_eq!(parents()?, 2);
    let title = game.git(&["log", "-1", "--format=%s"])?;
    assert!(title.contains("origin/main"), "{title}");
    game.git(&["reset", "--quiet", "--hard", &before])?;
    app.settings("[pull]\n\trebase = true")?;
    assert_eq!(repository.pull(Join::AsSet, &quiet())?, Pulled::Joined);
    assert_eq!(parents()?, 1);
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Mine");
    let target = repository.push_target(&main_branch()?, &quiet())?;
    repository.push(&target, &Force::No, &quiet())?;
    Ok(())
}

#[test]
fn a_pull_writes_over_no_file() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    game.somebody_pushes("theirs.log", "from the server")?;
    game.write(".git/info/exclude", "*.log\n")?;
    game.write("theirs.log", "mine")?;
    let repository = game.open()?;
    let check = |join| -> Answer {
        let Problem::WouldOverwrite(files) = problem(repository.pull(join, &quiet()))? else {
            return Err(format!("{join:?} has a file in the way").into());
        };
        assert_eq!(files.len(), 1);
        assert_eq!(game.read("theirs.log")?, "mine");
        assert_eq!(repository.state(&quiet())?.going_on, None);
        Ok(())
    };
    // Forward, and then both real ways to join.
    check(Join::AsSet)?;
    game.write("mine", "x")?;
    game.save("Mine")?;
    check(Join::Merge)?;
    check(Join::Rebase)?;
    fs::remove_file(game.folder.join("theirs.log"))?;

    game.somebody_pushes("src/main.rs", "from the server")?;
    game.write("src/main.rs", "not committed")?;
    let Problem::WouldOverwrite(files) = problem(repository.pull(Join::Merge, &quiet()))? else {
        return Err("a changed file is in the way".into());
    };
    assert_eq!(
        files.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["src/main.rs"]
    );
    let rebased = problem(repository.pull(Join::Rebase, &quiet()))?;
    assert!(matches!(rebased, Problem::HasChanges(files) if files.len() == 1));
    assert_eq!(game.read("src/main.rs")?, "not committed");
    Ok(())
}

/// A rebase makes each own commit again, also one with a file that a later commit deleted.
#[test]
fn a_rebase_writes_over_no_file_on_its_way() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    game.somebody_pushes("theirs", "x")?;
    game.write("notes.log", "in a commit")?;
    game.save("Notes")?;
    game.git(&["rm", "--quiet", "notes.log"])?;
    game.save("No notes")?;
    game.write(".git/info/exclude", "*.log\n")?;
    game.write("notes.log", "mine")?;
    let repository = game.open()?;
    let pulled = problem(repository.pull(Join::Rebase, &quiet()))?;
    assert!(matches!(pulled, Problem::WouldOverwrite(files) if files.len() == 1));
    assert_eq!(game.read("notes.log")?, "mine");
    Ok(())
}

#[test]
fn conflicts_are_told_and_a_rebase_goes_on() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    game.somebody_pushes("src/main.rs", "theirs\n")?;
    game.write("src/main.rs", "mine\n")?;
    game.save("Mine")?;
    let repository = game.open()?;
    for join in [Join::Merge, Join::Rebase] {
        let pulled = repository
            .pull(join, &quiet())
            .map_err(|error| told(&error))?;
        let Pulled::Conflicts(files) = pulled else {
            return Err(format!("{join:?}: {pulled:?}").into());
        };
        assert_eq!(files.len(), 1);
        let again = problem(repository.pull(join, &quiet()))?;
        assert!(matches!(again, Problem::GoingOn(_)));
        if join == Join::Merge {
            assert_eq!(repository.state(&quiet())?.going_on, Some(GoingOn::Merge));
            game.git(&["merge", "--abort"])?;
            continue;
        }
        let unsolved = problem(repository.go_on(&[], false, &quiet()))?;
        assert!(matches!(unsolved, Problem::Conflicts(_)));
        let marked = problem(repository.go_on(&files, false, &quiet()))?;
        assert!(matches!(marked, Problem::HasMarks(_)));
        game.write("src/main.rs", "both\n")?;
        let done = repository.go_on(&files, false, &quiet());
        assert_eq!(
            done.map_err(|error| told(&error))?,
            wrensmith_git::WentOn::ToTheEnd(vec![])
        );
    }
    let state = repository.state(&quiet())?;
    assert!(
        state.going_on.is_none() && listed(&state).is_empty(),
        "{state:?}"
    );
    assert_eq!(game.committed("src/main.rs")?, "both");
    Ok(())
}

#[test]
fn commits_on_the_server_are_replaced_only_when_the_person_saw_them() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let server = game.with_server()?;
    let repository = game.open()?;
    game.git(&["commit", "--quiet", "--amend", "--message", "Another start"])?;
    let target = repository.push_target(&main_branch()?, &quiet())?;
    let seen = target.at.clone().ok_or("the server has it")?;
    game.somebody_pushes("theirs", "x")?;
    let theirs = app.git(&server, &["rev-parse", "main"])?;
    let force = Force::WhileItIsAt(seen);
    let refused = problem(repository.push(&target, &force, &quiet()))?;
    assert!(matches!(refused, Problem::ServerMoved), "{refused:?}");
    assert_eq!(app.git(&server, &["rev-parse", "main"])?, theirs);
    repository.fetch(None, Gone::Keep, &quiet())?;
    let target = repository.push_target(&main_branch()?, &quiet())?;
    let force = Force::WhileItIsAt(target.at.clone().ok_or("the server has it")?);
    repository
        .push(&target, &force, &quiet())
        .map_err(|error| told(&error))?;
    assert_eq!(
        app.git(&server, &["log", "-1", "--format=%s", "main"])?,
        "Another start"
    );
    Ok(())
}

#[test]
fn a_no_of_a_hook_and_of_the_server_are_two_things() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let server = game.with_server()?;
    game.write("mine", "x")?;
    game.save("Mine")?;
    game.hook("pre-push", "echo 'run the tests first' >&2; exit 1")?;
    let repository = game.open()?;
    let target = repository.push_target(&main_branch()?, &quiet())?;
    let push = |repository: &wrensmith_git::Repository| match repository.push(
        &target,
        &Force::No,
        &quiet(),
    ) {
        Ok(pushed) => Err(format!("{pushed:?}")),
        Err(error) => Ok(error),
    };
    let error = push(&repository)?;
    assert!(
        matches!(error.problem(), Problem::Hook(name) if *name == "pre-push"),
        "{}",
        told(&error)
    );
    assert!(error.words().shown().contains("run the tests first"));
    fs::remove_file(game.folder.join(".git/hooks/pre-push"))?;

    let on_server = Game {
        app: &app,
        folder: server.clone(),
    };
    on_server.write(
        "hooks/pre-receive",
        "#!/bin/sh\necho 'main is protected' >&2\nexit 1\n",
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(
            server.join("hooks/pre-receive"),
            fs::Permissions::from_mode(0o755),
        )?;
    }
    // A hook less is a change that the person agrees to again.
    let error = push(&game.open()?)?;
    assert!(
        matches!(error.problem(), Problem::ServerRefused(_)),
        "{}",
        told(&error)
    );
    assert!(
        error.words().shown().contains("main is protected"),
        "{}",
        told(&error)
    );
    Ok(())
}

/// An address that Git would hand to a program runs nothing, wherever it stands.
#[test]
fn an_address_starts_no_program() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let evil = format!("ext::sh -c {}", app.alarm().replace(' ', "% "));
    let main = main_branch()?;
    for settings in [
        format!(
            "[remote \"origin\"]\n\turl = \"{evil}\"\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n"
        ),
        format!("[remote \"origin\"]\n\turl = https://a.invalid/b\n\tpushurl = \"{evil}\"\n"),
        format!(
            "[remote \"origin\"]\n\turl = https://a.invalid/b\n[url \"{evil}\"]\n\tinsteadOf = https://a.invalid/b\n"
        ),
    ] {
        let config = game.folder.join(".git/config");
        let before = fs::read_to_string(&config)?;
        fs::write(
            &config,
            format!("{before}[protocol \"ext\"]\n\tallow = always\n{settings}"),
        )?;
        // The person agreed to these settings, and it runs nothing all the same.
        let repository = game.open()?;
        let target = repository.push_target(&main, &quiet())?;
        let pushed = problem(repository.push(&target, &Force::No, &quiet()))?;
        assert!(
            matches!(pushed, Problem::Address(AddressProblem::NamesAProgram)),
            "{pushed:?}"
        );
        if !settings.contains("pushurl") {
            let fetched = problem(repository.fetch(None, Gone::Keep, &quiet()))?;
            assert!(matches!(
                fetched,
                Problem::Address(AddressProblem::NamesAProgram)
            ));
        }
        fs::write(&config, before)?;
    }
    assert!(!app.alarm_rang());
    Ok(())
}

/// A program that a pull brings is not run before the person agrees again.
#[test]
fn new_settings_of_git_ask_the_person_first() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    game.git(&["config", "core.fsmonitor", &app.alarm()])?;
    let Err(error) = repository.state(&quiet()) else {
        return Err("nobody agreed to that program".into());
    };
    assert!(
        matches!(error.problem(), Problem::AskAboutTrust(_)),
        "{}",
        told(&error)
    );
    assert_eq!(error.problem().next_step(), NextStep::AskAboutTrust);
    assert!(!app.alarm_rang());
    Ok(())
}

/// The server of this test never ends its work, so only the stop ends the fetch.
#[test]
fn a_fetch_can_be_stopped() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    let waits = app.path("waits").display().to_string().replace('\\', "/");
    game.git(&[
        "config",
        "remote.origin.uploadpack",
        &format!("echo > '{waits}'; sleep 1000; git-upload-pack"),
    ])?;
    let repository = game.open()?;
    let asked = Cell::new(0_u32);
    let goes_on = || {
        asked.set(asked.get() + 1);
        !app.path("waits").exists()
    };
    let fetched = repository.fetch(None, Gone::Keep, &Watch::new(&|_| {}, &goes_on));
    assert!(matches!(problem(fetched)?, Problem::Stopped));
    assert!(asked.get() > 1);
    repository.state(&quiet())?;
    Ok(())
}

#[test]
fn a_rebase_keeps_merges_when_the_settings_say_so() -> Answer {
    let app = App::new()?;
    app.settings("[pull]\n\trebase = merges")?;
    let game = app.game()?;
    game.with_server()?;
    game.git(&["switch", "--quiet", "--create", "side"])?;
    game.write("side", "x")?;
    game.save("Side")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("mine", "x")?;
    game.save("Mine")?;
    game.git(&[
        "merge",
        "--quiet",
        "--no-ff",
        "--message",
        "Join side",
        "side",
    ])?;
    game.somebody_pushes("theirs", "x")?;
    let repository = game.open()?;
    let pulled = repository.pull(Join::AsSet, &quiet());
    assert_eq!(pulled.map_err(|error| told(&error))?, Pulled::Joined);
    assert_eq!(game.git(&["log", "--merges", "--format=%s"])?, "Join side");
    Ok(())
}

#[test]
fn only_the_commit_that_the_person_saw_is_pushed() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let server = game.with_server()?;
    let repository = game.open()?;
    game.write("mine", "x")?;
    game.save("Mine")?;
    let target = repository.push_target(&main_branch()?, &quiet())?;
    assert_eq!(target.commit.as_str(), game.git(&["rev-parse", "HEAD"])?);
    game.write("agent", "x")?;
    game.save("Agent")?;
    let pushed = problem(repository.push(&target, &Force::No, &quiet()))?;
    assert!(matches!(pushed, Problem::ChangedMeanwhile(_)));
    assert_eq!(
        app.git(&server, &["log", "--format=%s", "main"])?,
        "The start"
    );
    Ok(())
}
