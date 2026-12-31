// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Several commits that are copied, undone or moved: going on, leaving, and Git that was ended in between.

use std::fs;
use std::time::Duration;

use wrensmith_git::{GoingOn, Leaving, OpenStep, Problem, Repository, StepIs, WentOn};

use crate::support::{
    Answer, App, Game, file, leave, listed, new_commit, problem, quiet, told, whole,
};
use crate::throwing::Everything;

/// Makes a branch `other` with three commits. The first one has a conflict with the open branch.
pub(crate) fn three_to_pick(game: &Game<'_>) -> Answer {
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.save("One")?;
    game.write("two", "2\n")?;
    game.save("Two")?;
    game.write("three", "3\n")?;
    game.save("Three")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    assert!(game.git(&["cherry-pick", "other~3..other"]).is_err());
    Ok(())
}

#[test]
fn several_picked_commits_are_not_done_after_the_first() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    let repository = game.open()?;
    game.write("src/main.rs", "both\n")?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let committed = repository.commit(&new_commit("One", what), &quiet());
    committed.map_err(|error| told(&error))?;
    let going_on = repository
        .state(&quiet())?
        .going_on
        .ok_or("two are missing")?;
    assert_eq!(
        going_on,
        GoingOn::MoreToCome {
            undoes: false,
            left: 2,
            unsure: None,
        }
    );
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "One");
    let went_on = repository.go_on(&[], false, &quiet());
    assert_eq!(
        went_on.map_err(|error| told(&error))?,
        WentOn::ToTheEnd(vec![])
    );
    assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "Three\nTwo\nOne");
    assert_eq!(repository.state(&quiet())?.going_on, None);
    Ok(())
}

/// Leaving in between keeps the commits that are done.
#[test]
fn the_rest_of_the_picked_commits_can_be_left_out() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    let repository = game.open()?;
    game.write("src/main.rs", "both\n")?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    repository.commit(&new_commit("One", what), &quiet())?;
    let what = repository.to_leave(Leaving::KeepWhatIsDone, false, &quiet())?;
    assert_eq!((what.goes().count(), what.commits().len()), (0, 0));
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;
    assert_eq!(repository.state(&quiet())?.going_on, None);
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "One");
    Ok(())
}

/// The person takes the own side everywhere, and then nothing of the picked commit is left.
#[test]
fn a_picked_commit_without_anything_is_passed_over() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    let repository = game.open()?;
    game.write("src/main.rs", "ours\n")?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let empty = problem(repository.go_on(&solved, false, &quiet()))?;
    assert!(matches!(empty, Problem::NothingToCommit), "{empty:?}");
    let went_on = repository.skip(false, &Everything, &quiet());
    let went_on = went_on.map_err(|error| told(&error))?;
    assert_eq!(missed(&went_on)?, ["One"]);
    assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "Three\nTwo\nOurs");
    Ok(())
}

/// A later commit brings a file that Git ignores, and somebody has one of their own there.
#[test]
fn going_on_writes_over_no_file() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    game.write(".git/info/exclude", "three\n")?;
    game.write("three", "mine\n")?;
    game.write("src/main.rs", "both\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let went_on = problem(repository.go_on(&solved, false, &quiet()))?;
    assert!(matches!(went_on, Problem::WouldOverwrite(files) if files.len() == 1));
    assert_eq!(game.read("three")?, "mine\n");
    fs::remove_file(game.folder.join("three"))?;
    assert_eq!(
        repository.go_on(&solved, false, &quiet())?,
        WentOn::ToTheEnd(vec![])
    );
    Ok(())
}

/// Commits the files as the app does it.
pub(crate) fn commit(repository: &Repository, title: &str, names: &[&str]) -> Answer {
    let what = whole(&repository.state(&quiet())?, names)?;
    let made = repository.commit(&new_commit(title, what), &quiet());
    made.map_err(|error| told(&error))?;
    Ok(())
}

fn titles(commits: &[wrensmith_git::NamedCommit]) -> Vec<&str> {
    let titles = commits.iter().map(|commit| commit.title.raw().as_str());
    titles.collect()
}

pub(crate) fn go_on(repository: &Repository) -> Result<WentOn, Box<dyn std::error::Error>> {
    let went_on = repository.go_on(&[], false, &quiet());
    Ok(went_on.map_err(|error| told(&error))?)
}

#[test]
fn an_own_commit_between_two_picks_is_named_before_it_goes() -> Answer {
    for how in [Leaving::GoBack, Leaving::KeepWhatIsDone] {
        let app = App::new()?;
        let game = app.game()?;
        three_to_pick(&game)?;
        let repository = game.open()?;
        game.write("src/main.rs", "both\n")?;
        commit(&repository, "One", &["src/main.rs"])?;
        game.write("my work", "a day of work\n")?;
        let before = repository.to_leave(Leaving::GoBack, false, &quiet())?;
        assert_eq!(titles(before.commits()), ["One"]);
        commit(&repository, "My own work", &["my work"])?;
        // The person said yes to something else.
        let left = problem(repository.leave(&before, &Everything, &quiet()))?;
        assert!(matches!(left, Problem::ChangedMeanwhile(_)), "{left:?}");
        assert!(game.folder.join("my work").exists());

        let what = repository.to_leave(how, false, &quiet())?;
        let goes_back = how == Leaving::GoBack;
        let named: &[&str] = if goes_back {
            &["My own work", "One"]
        } else {
            &[]
        };
        assert_eq!(titles(what.commits()), named);
        let left = repository.leave(&what, &Everything, &quiet());
        left.map_err(|error| told(&error))?;
        assert_eq!(repository.state(&quiet())?.going_on, None);
        let last = if goes_back { "Ours" } else { "My own work" };
        assert_eq!(game.git(&["log", "-1", "--format=%s"])?, last);
    }
    Ok(())
}

/// The next commit has a conflict too, and only that one is left out.
#[test]
fn the_present_pick_can_go_alone() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("two", "base\n")?;
    game.save("Base")?;
    three_to_pick(&game)?;
    let repository = game.open()?;
    game.write("src/main.rs", "both\n")?;
    game.write("two", "mine\n")?;
    commit(&repository, "One", &["src/main.rs", "two"])?;
    assert!(matches!(go_on(&repository)?, WentOn::Conflicts(files) if files.len() == 1));
    let what = repository.to_leave(Leaving::KeepWhatIsDone, false, &quiet())?;
    assert_eq!(what.goes().count(), 1);
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert_eq!((state.going_on, state.files), (None, Vec::new()));
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "One");
    assert_eq!(game.read("two")?, "mine\n");
    Ok(())
}

#[test]
fn an_own_commit_in_a_bisect_or_a_rebase_is_named() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for number in 1..5 {
        game.write("number", format!("{number}\n"))?;
        game.save(&format!("Number {number}"))?;
    }
    let repository = game.open()?;
    game.git(&["bisect", "start", "HEAD", "HEAD~4"])?;
    game.write("mine", "m\n")?;
    commit(&repository, "A repair", &["mine"])?;
    let what = repository.to_leave(Leaving::GoBack, false, &quiet())?;
    assert_eq!(titles(what.commits()), ["A repair"]);
    // With a branch it stays, and nothing has to be said.
    game.git(&["branch", "repair"])?;
    let what = repository.to_leave(Leaving::GoBack, false, &quiet())?;
    assert_eq!(what.commits(), []);
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;

    game.git(&["switch", "--quiet", "--create", "other", "HEAD~1"])?;
    game.write("number", "another\n")?;
    game.save("Other")?;
    game.git(&["switch", "--quiet", "main"])?;
    assert!(game.git(&["rebase", "other"]).is_err());
    game.write("extra", "x\n")?;
    game.git(&["add", "extra"])?;
    game.git(&["commit", "--quiet", "--message", "Extra", "--only", "extra"])
        .or_else(|_conflict| {
            game.write("number", "both\n")?;
            game.git(&["add", "--all"])?;
            game.git(&["commit", "--quiet", "--message", "Extra"])
        })?;
    let what = repository.to_leave(Leaving::GoBack, false, &quiet())?;
    assert_eq!(titles(what.commits()), ["Extra"]);
    let kept = repository.to_leave(Leaving::KeepWhatIsDone, false, &quiet());
    assert!(matches!(problem(kept)?, Problem::GoingOn(_)));
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Number 4");
    Ok(())
}

/// Git says that all went well then, and leaves the conflict where it is.
#[test]
fn a_commit_of_another_program_does_not_stop_leaving() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    let words = ["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "Not mine"];
    let other = game.git(&words)?;
    game.git(&["update-ref", "HEAD", &other])?;
    let repository = game.open()?;
    let what = repository.to_leave(Leaving::GoBack, false, &quiet())?;
    assert_eq!(titles(what.commits()), ["Not mine"]);
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert_eq!((state.going_on, state.files), (None, Vec::new()));
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Ours");
    assert_eq!(game.read("src/main.rs")?, "ours\n");
    Ok(())
}

/// Git itself refuses to go back then, and forgets the patches.
#[test]
fn patches_with_a_commit_in_between_can_be_left() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
    let patches = app.path("patches").display().to_string();
    game.git(&["format-patch", "--quiet", "-o", &patches, "other~3..other"])?;
    let mut words = Vec::new();
    for patch in fs::read_dir(&patches)? {
        words.push(patch?.path().display().to_string());
    }
    words.sort();
    let words: Vec<&str> = ["am"]
        .into_iter()
        .chain(words.iter().map(String::as_str))
        .collect();
    assert!(game.git(&words).is_err());
    game.write("mine", "m\n")?;
    game.save("Mine")?;
    let repository = game.open()?;
    let refused = repository.to_leave(Leaving::GoBack, false, &quiet());
    assert!(matches!(problem(refused)?, Problem::HeadMoved));
    let what = repository.to_leave(Leaving::KeepWhatIsDone, false, &quiet())?;
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;
    assert_eq!(repository.state(&quiet())?.going_on, None);
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Mine");
    Ok(())
}

#[test]
fn a_commit_that_a_reset_took_away_is_made_again() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    game.git(&["reset", "--quiet", "--hard"])?;
    let repository = game.open()?;
    let all = GoingOn::MoreToCome {
        undoes: false,
        left: 3,
        unsure: None,
    };
    assert_eq!(repository.state(&quiet())?.going_on, Some(all));
    assert!(matches!(go_on(&repository)?, WentOn::Conflicts(files) if files.len() == 1));
    game.write("src/main.rs", "both\n")?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let went_on = repository.go_on(&solved, false, &quiet());
    assert_eq!(
        went_on.map_err(|error| told(&error))?,
        WentOn::ToTheEnd(vec![])
    );
    assert_eq!(
        game.git(&["log", "-4", "--format=%s"])?,
        "Three\nTwo\nOne\nOurs"
    );
    Ok(())
}

/// The person gives the commit another title, or undoes commits. Neither is made twice.
#[test]
fn a_commit_that_is_there_is_not_made_again() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    // Two commits of one second are told apart by their titles.
    std::thread::sleep(Duration::from_millis(1100));
    let repository = game.open()?;
    game.write("src/main.rs", "both\n")?;
    commit(&repository, "Another title", &["src/main.rs"])?;
    assert_eq!(go_on(&repository)?, WentOn::ToTheEnd(vec![]));
    let titles = game.git(&["log", "-4", "--format=%s"])?;
    assert_eq!(titles, "Three\nTwo\nAnother title\nOurs");

    game.write("three", "changed\n")?;
    game.save("Changed")?;
    let undone = game.git(&["revert", "--no-edit", "HEAD~1", "HEAD~2"]);
    assert!(undone.is_err());
    game.write("three", "solved\n")?;
    let message = repository.proposed_message()?.ok_or("Git proposes one")?;
    commit(&repository, message.raw(), &["three"])?;
    let one = GoingOn::MoreToCome {
        undoes: true,
        left: 1,
        unsure: None,
    };
    assert_eq!(repository.state(&quiet())?.going_on, Some(one));
    assert_eq!(go_on(&repository)?, WentOn::ToTheEnd(vec![]));
    assert_eq!(game.read("three")?, "solved\n");
    assert!(!game.folder.join("two").exists());
    Ok(())
}

/// It is the app, in a program of its own. Without the variables it does nothing.
#[test]
fn the_app_that_is_killed() -> Answer {
    let Some(computer) = std::env::var_os("WRENSMITH_PICKS_ON") else {
        return Ok(());
    };
    let app = App::again(computer.into());
    let folder = app.path("game");
    let repository = Game { app: &app, folder }.open()?;
    let reached = app.path("reached");
    drop(fs::remove_file(&reached));
    std::thread::spawn(move || {
        while !reached.exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        std::process::abort()
    });
    let state = repository.state(&quiet())?;
    if std::env::var_os("WRENSMITH_PICKS_SKIP").is_some() {
        repository.skip(true, &Everything, &quiet())?;
    } else {
        let solved = [file(&state, "src/main.rs")?.path];
        repository.go_on(&solved, false, &quiet())?;
    }
    Ok(())
}

/// The app is killed while Git writes the files of the commit `Two`. Git alone would pass over that one.
#[test]
#[expect(
    clippy::disallowed_types,
    reason = "the test itself starts the app, to kill it"
)]
fn no_commit_is_missing_after_a_kill() -> Answer {
    for (rebases, skips) in [(false, false), (false, true), (true, false), (true, true)] {
        let app = App::new()?;
        let reached = app.path("reached").display().to_string();
        app.settings(&format!(
            "[filter \"slow\"]\n\tclean = cat\n\tsmudge = \"touch '{}'; sleep 2; cat\"",
            reached.replace('\\', "/")
        ))?;
        let game = app.game()?;
        game.write(".gitattributes", "two filter=slow\n")?;
        game.save("Slow")?;
        three_to_pick(&game)?;
        if rebases {
            leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
            game.git(&["switch", "--quiet", "other"])?;
            assert!(game.git(&["rebase", "main"]).is_err());
        }
        game.write("src/main.rs", "both\n")?;
        let mut child = std::process::Command::new(std::env::current_exe()?);
        child.args(["--exact", "picks::the_app_that_is_killed"]);
        child.env("WRENSMITH_PICKS_ON", app.path(""));
        if skips {
            child.env("WRENSMITH_PICKS_SKIP", "1");
        }
        assert!(!child.output()?.status.success());
        // The filter that was asleep ends too.
        std::thread::sleep(Duration::from_secs(2));

        let repository = game.open()?;
        let state = repository.state(&quiet())?;
        assert!(
            state.going_on.is_some(),
            "{rebases} {skips}: {:?}",
            listed(&state)
        );
        // A Git that was ended hard leaves its lock, and the person agrees to remove it.
        for lock in repository.locks()? {
            // An older Git does not say who held it, and then a minute has to go by.
            let file = fs::File::options().write(true).open(&lock.file)?;
            file.set_modified(lock.since - Duration::from_mins(2))?;
        }
        for lock in repository.locks()? {
            let removed = repository.remove_lock(&lock);
            removed.map_err(|error| format!("{lock:?}: {}", told(&error)))?;
        }
        // What Git had written of `Two` can stand in the way.
        drop(fs::remove_file(game.folder.join("two")));
        let went_on = match repository.go_on(&[], false, &quiet()) {
            Err(error) => {
                // Something was committed since Git looked last, so only the person knows it.
                let Problem::IsItDone(step) = error.problem() else {
                    return Err(format!("{rebases} {skips}: {}", told(&error)).into());
                };
                assert_eq!(step.title, "Two");
                assert!(!rebases && !skips, "{step:?}");
                repository.go_on_after(step, StepIs::Missing, &quiet())
            }
            went_on => went_on,
        };
        let went_on = went_on.map_err(|error| told(&error))?;
        // A rebase leaves nothing of the branch as it was, so the end names what was passed over.
        let expected: &[&str] = if rebases && skips { &["One"] } else { &[] };
        assert_eq!(missed(&went_on)?, expected, "{rebases} {skips}");
        let made = if skips {
            "Three\nTwo\nOurs"
        } else {
            "Three\nTwo\nOne\nOurs"
        };
        let titles = game.git(&["log", "-5", "--format=%s"])?;
        assert!(titles.starts_with(made), "{rebases} {skips}: {titles}");
    }
    Ok(())
}

/// Returns the titles of the commits that the end names.
pub(crate) fn missed(went_on: &WentOn) -> Result<Vec<&str>, Box<dyn std::error::Error>> {
    match went_on {
        WentOn::ToTheEnd(left_out) => {
            let titles = left_out.iter().map(|one| one.commit.title.raw().as_str());
            Ok(titles.collect())
        }
        other => Err(format!("{other:?}").into()),
    }
}

/// Returns the question whether a step is done.
pub(crate) fn question(repository: &Repository) -> Result<OpenStep, Box<dyn std::error::Error>> {
    match problem(repository.go_on(&[], false, &quiet()))? {
        Problem::IsItDone(step) => Ok(step),
        other => Err(format!("{other:?}").into()),
    }
}

/// The person undoes two commits, and keeps a part of the first one. Undoing it again would take that away.
#[test]
fn what_the_person_kept_is_not_undone_a_second_time() -> Answer {
    // In the app the commit has the name of its step in the log, and in a terminal nobody knows.
    for in_the_app in [true, false] {
        let app = App::new()?;
        let game = app.game()?;
        for name in ["a", "keep", "b"] {
            game.write(name, "0\n")?;
        }
        game.save("Base")?;
        game.write("b", "1\n")?;
        game.save("B")?;
        game.write("a", "1\n")?;
        game.write("keep", "1\n")?;
        game.save("A")?;
        game.write("a", "2\n")?;
        game.save("Later")?;
        let undone = game.git(&["revert", "--no-edit", "HEAD~1", "HEAD~2"]);
        assert!(undone.is_err());
        game.write("a", "0\n")?;
        game.write("keep", "1\n")?;
        game.git(&["add", "keep"])?;
        let repository = game.open()?;
        let went_on = if in_the_app {
            commit(&repository, "Undo A, but keep one part of it", &["a"])?;
            repository.go_on(&[], false, &quiet())
        } else {
            game.git(&["commit", "--quiet", "--all", "--message", "My own"])?;
            let step = question(&repository)?;
            assert_eq!(step.title, "A");
            let one = GoingOn::MoreToCome {
                undoes: true,
                left: 1,
                unsure: Some(step.clone()),
            };
            assert_eq!(repository.state(&quiet())?.going_on, Some(one));
            repository.go_on_after(&step, StepIs::Done, &quiet())
        };
        assert_eq!(
            went_on.map_err(|error| told(&error))?,
            WentOn::ToTheEnd(vec![])
        );
        assert_eq!(game.read("keep")?, "1\n");
        assert_eq!(game.read("b")?, "0\n");
        assert_eq!(game.git(&["rev-list", "--count", "HEAD~2..HEAD"])?, "2");
    }
    Ok(())
}

/// An agent commits several times in one second with one title. After a kill, the first of them looks like
/// the second one.
#[test]
fn a_twin_of_a_commit_does_not_stand_for_it() -> Answer {
    let mut app = App::new()?;
    app.set("GIT_AUTHOR_DATE", "1700000000 +0000");
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    for name in ["src/main.rs", "two", "three"] {
        game.write(name, "theirs\n")?;
        game.save("Same")?;
    }
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    assert!(game.git(&["cherry-pick", "other~3..other"]).is_err());
    game.write("src/main.rs", "both\n")?;
    let date = game.git(&["log", "-1", "--format=%ad", "other~2"])?;
    game.git(&["commit", "--quiet", "--all", "--no-edit", "--date", &date])?;
    // Git writes the list for the next one, and is killed.
    let list = game.read(".git/sequencer/todo")?;
    let rest = list.split_once('\n').ok_or("three lines")?.1;
    game.write(".git/sequencer/todo", rest)?;
    // The changes of the step can lie in the folder then, and the person throws them away.
    game.git(&["reset", "--quiet", "--hard"])?;
    let repository = game.open()?;
    let step = question(&repository)?;
    let went_on = repository.go_on_after(&step, StepIs::Missing, &quiet());
    assert_eq!(
        went_on.map_err(|error| told(&error))?,
        WentOn::ToTheEnd(vec![])
    );
    assert_eq!(game.read("two")?, "theirs\n");
    assert_eq!(game.read("three")?, "theirs\n");
    Ok(())
}

/// Three commits of one second with one title. Copying them to `main` stops at the second one, with a conflict.
/// The person throws the changes of that step away.
fn stopped_at_the_second_twin(
    app: &mut App,
    rebases: bool,
) -> Result<Game<'_>, Box<dyn std::error::Error>> {
    app.set("GIT_AUTHOR_DATE", "1700000000 +0000");
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    for name in ["one", "two", "three"] {
        game.write(name, "theirs\n")?;
        game.save("Same")?;
    }
    game.git(&["switch", "--quiet", "main"])?;
    game.write("two", "ours\n")?;
    game.save("Ours")?;
    if rebases {
        game.git(&["switch", "--quiet", "other"])?;
        assert!(game.git(&["rebase", "main"]).is_err());
    } else {
        assert!(game.git(&["cherry-pick", "other~3..other"]).is_err());
    }
    game.git(&["reset", "--quiet", "--hard"])?;
    Ok(game)
}

/// A changed commit keeps its author and gets a new time. That says nothing about the step after it.
#[test]
fn a_changed_twin_does_not_stand_for_the_next_commit() -> Answer {
    let ways: [&[&str]; 4] = [
        &["--amend", "--no-edit"],
        &["--amend", "--message", "Better title"],
        &["--amend", "--no-edit", "--signoff"],
        &["--reuse-message", "ORIG_HEAD"],
    ];
    for rebases in [false, true] {
        for way in ways {
            let mut app = App::new()?;
            let game = stopped_at_the_second_twin(&mut app, rebases)?;
            if !way.contains(&"--amend") {
                game.git(&["reset", "--quiet", "--soft", "HEAD~1"])?;
            }
            // Within the same second Git makes the same commit again.
            let before = game.git(&["rev-parse", "ORIG_HEAD"])?;
            game.git(&[&["commit", "--quiet"], way].concat())?;
            if game.git(&["rev-parse", "HEAD"])? == before {
                std::thread::sleep(std::time::Duration::from_secs(1));
                game.git(&["commit", "--quiet", "--amend", "--no-edit"])?;
            }
            if !rebases {
                // Some disks write a time that is up to two seconds old, and a clock can be wrong.
                let list = fs::File::options()
                    .append(true)
                    .open(game.folder.join(".git/sequencer/todo"))?;
                list.set_modified(
                    std::time::SystemTime::now() - std::time::Duration::from_secs(60),
                )?;
            }
            let repository = game.open()?;
            let step =
                question(&repository).map_err(|error| format!("{rebases} {way:?}: {error}"))?;
            let files: Vec<String> = step.files.iter().map(ToString::to_string).collect();
            assert_eq!(files, ["two"], "{rebases} {way:?}");
            let went_on = repository.go_on_after(&step, StepIs::Missing, &quiet());
            assert!(
                matches!(went_on, Ok(WentOn::Conflicts(_))),
                "{rebases} {way:?}"
            );
        }
    }
    Ok(())
}

/// Making the step once more would change nothing, whoever made the commit.
#[test]
fn a_step_with_its_files_in_the_history_is_done() -> Answer {
    for rebases in [false, true] {
        let mut app = App::new()?;
        let game = stopped_at_the_second_twin(&mut app, rebases)?;
        game.git(&["checkout", "--quiet", "other~1", "--", "two"])?;
        game.git(&[
            "commit",
            "--quiet",
            "--message",
            "By hand",
            "--author=B <b@example.org>",
        ])?;
        let went_on = go_on(&game.open()?)?;
        assert!(matches!(went_on, WentOn::ToTheEnd(_)), "{went_on:?}");
        let titles = game.git(&["log", "-4", "--format=%s"])?;
        assert_eq!(titles, "Same\nBy hand\nSame\nOurs", "{rebases}");
    }
    Ok(())
}

/// Nothing is left of the commit then, and that can be a mistake or the wish of the person.
#[test]
fn a_reset_in_a_rebase_is_asked_about() -> Answer {
    for answer in [StepIs::Missing, StepIs::Done] {
        let app = App::new()?;
        let game = app.game()?;
        three_to_pick(&game)?;
        leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
        game.git(&["switch", "--quiet", "other"])?;
        assert!(game.git(&["rebase", "main"]).is_err());
        game.git(&["reset", "--quiet", "--hard"])?;
        let repository = game.open()?;
        let step = question(&repository)?;
        assert_eq!(step.title, "One");
        let went_on = repository.go_on_after(&step, answer, &quiet());
        let went_on = went_on.map_err(|error| told(&error))?;
        if answer == StepIs::Done {
            // The answer was wrong, so the end names the commit.
            assert_eq!(missed(&went_on)?, ["One"]);
            continue;
        }
        assert!(matches!(went_on, WentOn::Conflicts(files) if files.len() == 1));
        game.write("src/main.rs", "both\n")?;
        let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
        let went_on = repository.go_on(&solved, false, &quiet());
        assert_eq!(
            went_on.map_err(|error| told(&error))?,
            WentOn::ToTheEnd(vec![])
        );
        let titles = game.git(&["log", "-4", "--format=%s"])?;
        assert_eq!(titles, "Three\nTwo\nOne\nOurs");
    }
    Ok(())
}

/// Another program commits after our last look, right before Git goes back.
#[cfg(unix)]
#[test]
fn a_commit_of_the_last_moment_is_named_after_leaving() -> Answer {
    let mut app = App::new()?;
    let folder = {
        let game = app.game()?;
        three_to_pick(&game)?;
        leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
        game.git(&["switch", "--quiet", "other"])?;
        assert!(game.git(&["rebase", "main"]).is_err());
        game.folder
    };
    let flag = app.path("now").display().to_string();
    app.between(&format!(
        "case \" $* \" in *' rebase '*) if [ -f '{flag}' ]; then rm '{flag}'\n\
         new=$(\"$git\" commit-tree 'HEAD^{{tree}}' -p HEAD -m Late < /dev/null)\n\
         \"$git\" update-ref HEAD $new; fi;; esac"
    ))?;
    let game = Game { app: &app, folder };
    let repository = game.open()?;
    let what = repository.to_leave(Leaving::GoBack, false, &quiet())?;
    assert_eq!(what.commits(), []);
    app.write("now", "")?;
    let late = repository.leave(&what, &Everything, &quiet());
    assert_eq!(titles(&late.map_err(|error| told(&error))?), ["Late"]);
    assert_eq!(game.git(&["branch", "--show-current"])?, "other");
    Ok(())
}

/// Git writes over no change of the person, and says so in its own way.
#[test]
fn changed_files_in_the_way_of_going_on_are_named() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("two", "base\n")?;
    game.save("Base")?;
    three_to_pick(&game)?;
    game.write("src/main.rs", "both\n")?;
    game.write("two", "mine\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let stopped = problem(repository.go_on(&solved, false, &quiet()))?;
    let Problem::HasChanges(files) = stopped else {
        return Err(format!("{stopped:?}").into());
    };
    assert_eq!(
        files.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["two"]
    );
    assert_eq!(game.read("two")?, "mine\n");
    Ok(())
}

/// The commit is undone in the history already, so nothing is left to commit.
#[test]
fn undoing_a_commit_again_leaves_nothing() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("a", "0\n")?;
    game.save("Base")?;
    game.write("a", "1\n")?;
    game.save("A")?;
    game.write("b", "1\n")?;
    game.save("B")?;
    game.write("a", "2\n")?;
    game.save("Later")?;
    assert!(
        game.git(&["revert", "--no-edit", "HEAD~2", "HEAD~1"])
            .is_err()
    );
    game.write("a", "2\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "a")?.path];
    let stopped = problem(repository.go_on(&solved, false, &quiet()))?;
    assert!(matches!(stopped, Problem::NothingToCommit), "{stopped:?}");
    let went_on = repository.skip(false, &Everything, &quiet());
    let went_on = went_on.map_err(|error| told(&error))?;
    assert_eq!(missed(&went_on)?, ["A"]);
    assert!(!game.folder.join("b").exists());
    Ok(())
}
