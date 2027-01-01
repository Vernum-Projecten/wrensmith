// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Steps of a rebase whose changes the person or a setting took away. Git goes on without a word.

use std::fs;

use wrensmith_git::{OpenStep, Problem, StepIs, WentOn, WhyLeftOut};

use crate::picks::{commit, go_on, question};
use crate::steps::{left_out, rebase_onto};
use crate::support::{Answer, App, Game, new_commit, problem, quiet, throw, whole};

pub(crate) fn waits(game: &Game<'_>) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    match problem(game.open()?.go_on(&[], false, &quiet()))? {
        Problem::HasChanges(files) => Ok(files.iter().map(ToString::to_string).collect()),
        other => Err(format!("{other:?}").into()),
    }
}

fn is_of_the_step(step: &OpenStep) {
    let files: Vec<String> = step.files.iter().map(ToString::to_string).collect();
    assert_eq!(files, ["src/main.rs", "two"]);
}

/// The person says that the step is missing, and solves its conflict after that.
pub(crate) fn makes_it_again(game: &Game<'_>, step: &OpenStep, titles: &str) -> Answer {
    is_of_the_step(step);
    let repository = game.open()?;
    let went_on = repository.go_on_after(step, StepIs::Missing, &quiet());
    assert!(matches!(went_on, Ok(WentOn::Conflicts(_))), "{went_on:?}");
    game.write("src/main.rs", "both\n")?;
    game.git(&["add", "--all"])?;
    assert_eq!(go_on(&repository)?, WentOn::ToTheEnd(vec![]));
    assert_eq!(game.git(&["log", "-4", "--format=%s"])?, titles);
    assert_eq!(game.committed("two")?, "2");
    Ok(())
}

/// For a step that joins commits, Git writes the same file at a conflict as after a commit. Git 2.34 would write
/// a wrong message for it the second time.
#[test]
fn a_step_that_was_thrown_away_is_never_passed_over() -> Answer {
    for (what, titles, message) in [
        ("pick", "Last\nStep\nFirst\nOurs", "Step"),
        ("squash", "Last\nFirst\nOurs\nThe start", "First\n\nStep"),
        ("fixup", "Last\nFirst\nOurs\nThe start", "First"),
    ] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_onto(&game, what)?;
        game.git(&["reset", "--quiet", "--hard"])?;
        let step = question(&game.open()?)?;
        makes_it_again(&game, &step, titles)?;
        let made = game.git(&["log", "-1", "--skip=1", "--format=%B"])?;
        assert_eq!(made.trim(), message);
    }
    Ok(())
}

/// After the first answer Git notes that the step has a copy, and makes it only then.
#[test]
fn a_step_that_was_thrown_away_twice_is_asked_about_twice() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_onto(&game, "pick")?;
    let repository = game.open()?;
    for _time in 0..2 {
        game.git(&["reset", "--quiet", "--hard"])?;
        let step = question(&repository)?;
        let went_on = repository.go_on_after(&step, StepIs::Missing, &quiet());
        assert!(matches!(went_on, Ok(WentOn::Conflicts(_))), "{went_on:?}");
    }
    game.git(&["reset", "--quiet", "--hard"])?;
    let step = question(&repository)?;
    makes_it_again(&game, &step, "Last\nStep\nFirst\nOurs")
}

/// Git would commit them with the message of the step, and note that as its copy.
#[test]
fn other_changes_do_not_stand_for_a_step_that_was_thrown_away() -> Answer {
    for (what, titles) in [
        ("reword", "Last\nStep\nMine\nFirst"),
        ("squash", "Last\nMine\nFirst\nOurs"),
    ] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_onto(&game, what)?;
        game.git(&["reset", "--quiet", "--hard"])?;
        game.write("mine", "1\n")?;
        game.git(&["add", "mine"])?;
        assert_eq!(waits(&game)?, ["mine"]);
        let repository = game.open()?;
        commit(&repository, "Mine", &["mine"])?;
        let step = question(&repository)?;
        makes_it_again(&game, &step, titles)?;
        assert_eq!(game.committed("mine")?, "1");
    }
    Ok(())
}

/// The person can also change files that are in no index while the question is open.
#[test]
fn an_answer_waits_until_nothing_else_would_go_into_the_step() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_onto(&game, "pick")?;
    game.git(&["reset", "--quiet", "--hard"])?;
    let repository = game.open()?;
    let step = question(&repository)?;
    game.write("mine", "1\n")?;
    game.git(&["add", "mine"])?;
    for answer in [StepIs::Done, StepIs::Missing] {
        let refused = problem(repository.go_on_after(&step, answer, &quiet()))?;
        assert!(matches!(refused, Problem::HasChanges(_)), "{refused:?}");
    }
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "First");
    Ok(())
}

/// Solving a conflict is the ordinary way, and needs no question. The commit is the one of Git then.
#[test]
fn a_solved_conflict_goes_on_by_itself() -> Answer {
    for what in ["pick", "squash"] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_onto(&game, what)?;
        game.write("src/main.rs", "both\n")?;
        game.git(&["add", "--all"])?;
        let repository = game.open()?;
        let new = new_commit("Mine", whole(&repository.state(&quiet())?, &["two"])?);
        let refused = problem(repository.commit(&new, &quiet()))?;
        assert!(matches!(refused, Problem::GoingOn(_)), "{refused:?}");
        assert_eq!(go_on(&repository)?, WentOn::ToTheEnd(vec![]), "{what}");
        assert_eq!(game.committed("two")?, "2");
        assert_eq!(game.committed("src/main.rs")?, "both");
    }
    Ok(())
}

/// The files of the step stand in the history, and its message does not.
#[test]
fn a_step_with_a_message_is_not_done_with_its_files() -> Answer {
    for what in ["squash", "reword"] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_onto(&game, what)?;
        game.git(&["reset", "--quiet", "--hard"])?;
        game.git(&["checkout", "other", "--", "src/main.rs", "two"])?;
        game.git(&["commit", "--quiet", "--message", "By hand"])?;
        is_of_the_step(&question(&game.open()?)?);
    }
    Ok(())
}

/// Nobody can see at the files whether this one is there.
#[test]
fn a_step_without_files_is_not_done_by_that() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    crate::picks::three_to_pick(&game)?;
    game.git(&["cherry-pick", "--abort"])?;
    game.git(&["switch", "--quiet", "other"])?;
    game.git(&["commit", "--quiet", "--allow-empty", "--message", "A note"])?;
    game.git(&["switch", "--quiet", "main"])?;
    let range = "other~4..other";
    assert!(game.git(&["cherry-pick", "--allow-empty", range]).is_err());
    // Git began with the note, and somebody made another commit since.
    game.write("src/main.rs", "both\n")?;
    game.git(&["commit", "--quiet", "--all", "--no-edit"])?;
    let list = game.read(".git/sequencer/todo")?;
    let note = list.lines().last().ok_or("four lines")?;
    game.write(".git/sequencer/todo", format!("{note}\n"))?;
    let step = question(&game.open()?)?;
    assert_eq!((step.title.raw().as_str(), step.files.len()), ("A note", 0));
    Ok(())
}

/// The project hides a submodule with `ignore = all`. The step on the other branch can give it another version.
fn with_a_hidden_submodule(
    app: &App,
    in_the_step: bool,
) -> Result<Game<'_>, Box<dyn std::error::Error>> {
    let game = app.game()?;
    let version = |game: &Game<'_>, number: char| {
        let id = format!("160000,{},sub", number.to_string().repeat(40));
        game.git(&["update-index", "--add", "--cacheinfo", &id])
    };
    game.write(
        ".gitmodules",
        "[submodule \"sub\"]\n\tpath = sub\n\turl = ../sub\n\tignore = all\n",
    )?;
    game.write("two", "1\n")?;
    game.git(&["add", ".gitmodules", "two"])?;
    version(&game, 'a')?;
    game.git(&["commit", "--quiet", "--message", "Before"])?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    if in_the_step {
        version(&game, 'b')?;
    }
    game.write("two", "theirs\n")?;
    game.git(&["add", "two"])?;
    game.git(&["commit", "--quiet", "--message", "Step"])?;
    game.write("three", "3\n")?;
    game.git(&["add", "three"])?;
    game.git(&["commit", "--quiet", "--message", "Last"])?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("two", "ours\n")?;
    game.git(&["add", "two"])?;
    game.git(&["commit", "--quiet", "--message", "Ours"])?;
    Ok(game)
}

/// The person commits only the other file of the step by hand.
#[test]
fn a_hidden_submodule_of_a_step_is_missed() -> Answer {
    for rebases in [false, true] {
        let app = App::new()?;
        let game = with_a_hidden_submodule(&app, true)?;
        if rebases {
            game.git(&["switch", "--quiet", "other"])?;
            assert!(game.git(&["rebase", "main"]).is_err());
        } else {
            assert!(game.git(&["cherry-pick", "other~2..other"]).is_err());
        }
        game.git(&["reset", "--quiet", "--hard"])?;
        game.write("two", "theirs\n")?;
        game.git(&["add", "two"])?;
        game.git(&["commit", "--quiet", "--message", "By hand"])?;
        let step = question(&game.open()?)?;
        let files: Vec<String> = step.files.iter().map(ToString::to_string).collect();
        assert_eq!(files, ["sub", "two"], "{rebases}");
    }
    Ok(())
}

/// Git takes two commits for the same one when they differ only in the version of a hidden submodule. A rebase
/// that began in a terminal leaves ours out then.
#[test]
fn a_commit_with_only_a_hidden_submodule_is_named() -> Answer {
    let app = App::new()?;
    let game = with_a_hidden_submodule(&app, false)?;
    let only = |game: &Game<'_>, number: &str, title: &str| -> Answer {
        let id = format!("160000,{},sub", number.repeat(40));
        game.git(&["update-index", "--cacheinfo", &id])?;
        game.git(&["commit", "--quiet", "--message", title])?;
        Ok(())
    };
    only(&game, "c", "Theirs")?;
    game.git(&["switch", "--quiet", "other"])?;
    only(&game, "d", "Hidden")?;
    assert!(game.git(&["rebase", "main"]).is_err());
    game.write("two", "both\n")?;
    game.git(&["add", "two"])?;
    let found = left_out(go_on(&game.open()?)?)?;
    assert_eq!(found, [("Hidden".to_owned(), WhyLeftOut::Unknown)]);
    Ok(())
}

/// Another program has the file open, and writes as much as before in the same moment.
#[test]
fn what_is_written_into_a_file_that_goes_stays() -> Answer {
    struct Written;
    impl wrensmith_git::InCheckpoint for Written {
        fn holds(&self, file: &std::path::Path, now: &std::path::Path) -> bool {
            let is_held = fs::read(now).is_ok_and(|content| content == b"mine\n");
            if is_held && file != now {
                let write = || -> std::io::Result<()> {
                    let time = now.symlink_metadata()?.modified()?;
                    fs::write(now, "late\n")?;
                    fs::File::options()
                        .write(true)
                        .open(now)?
                        .set_modified(time)
                };
                assert!(write().is_ok());
            }
            is_held
        }
    }
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "mine\n")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    let thrown = throw(&repository, &what, false, &Written);
    let Problem::KeptElsewhere(folder) = problem(thrown)? else {
        return Err("the file is gone".into());
    };
    let kept = fs::read_to_string(folder.join("files/src/main.rs"))?;
    assert_eq!(kept, "late\n");
    Ok(())
}
