// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Git is ended at any change of a branch while it copies, undoes or moves commits. In the end the history
//! has each commit once.

use std::error::Error;
use std::fs;

use proptest::prelude::*;
use wrensmith_git::{Change, GitError, GoingOn, Problem, RepoPath, Repository, StepIs, WentOn};

use crate::support::{Answer, App, Game, leave, quiet, time_is_over, told};
use crate::throwing::Everything;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Does {
    Copies,
    Undoes,
    Moves,
    /// It moves commits and joins the second one with the first.
    Joins,
    /// It moves commits with a joined branch among them.
    MovesJoined,
}

const ALL: [Does; 5] = [
    Does::Copies,
    Does::Undoes,
    Does::Moves,
    Does::Joins,
    Does::MovesJoined,
];

const NAMES: [&str; 3] = ["one", "two", "three"];

/// Begins with three commits, of which the first one has a conflict.
fn begin(game: &Game<'_>, does: Does) -> Answer {
    for name in NAMES {
        game.write(name, "0\n")?;
    }
    game.save("Base")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    for name in NAMES {
        game.write(name, "1\n")?;
        if name == "one" {
            game.write("src/main.rs", "theirs\n")?;
        }
        game.save("Same")?;
    }
    if does == Does::MovesJoined {
        game.git(&["switch", "--quiet", "--create", "side", "HEAD~1"])?;
        game.write("side", "s\n")?;
        game.save("Side")?;
        game.git(&["switch", "--quiet", "other"])?;
        game.git(&["merge", "--quiet", "--no-edit", "side"])?;
    }
    if does != Does::Undoes {
        game.git(&["switch", "--quiet", "main"])?;
    }
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    if matches!(does, Does::Moves | Does::Joins | Does::MovesJoined) {
        game.git(&["switch", "--quiet", "other"])?;
    }
    let words: &[&str] = match does {
        Does::Copies => &["cherry-pick", "other~3..other"],
        Does::Undoes => &["revert", "--no-edit", "HEAD~3", "HEAD~2", "HEAD~1"],
        Does::Moves => &["rebase", "main"],
        Does::Joins => &[
            "-c",
            "sequence.editor=sed -i.old -e '2s/^pick/fixup/'",
            "rebase",
            "--interactive",
            "main",
        ],
        Does::MovesJoined => &["rebase", "--rebase-merges", "main"],
    };
    assert!(game.git(words).is_err());
    Ok(())
}

fn conflicts(repository: &Repository) -> Result<Vec<RepoPath>, Box<dyn Error>> {
    let files = repository.state(&quiet())?.files.into_iter();
    let open = files.filter(|file| matches!(file.change, Change::Conflict(_)));
    Ok(open.map(|file| file.path).collect())
}

/// Lets a hook end Git at the change of a branch with this number.
fn end_at(app: &App, game: &Game<'_>, number: u32) -> std::io::Result<()> {
    let count = app.path("count").display().to_string();
    app.write("count", "0")?;
    game.hook(
        "reference-transaction",
        &format!(
            "[ -f '{count}' ] || exit 0\n\
             n=$(($(cat '{count}') + 1)); echo $n > '{count}'\n\
             [ $n -eq {number} ] || exit 0\nrm '{count}'; kill -9 $PPID; sleep 1"
        ),
    )
}

/// Takes away the locks of the Git that is gone.
fn unlock(folder: &std::path::Path) -> std::io::Result<()> {
    for entry in folder.read_dir()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            unlock(&path)?;
        } else if path.extension().is_some_and(|end| end == "lock") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn goes_on_after_a_kill(does: Does, number: u32) -> Answer {
    let mut app = App::new()?;
    app.set("GIT_AUTHOR_DATE", "1700000000 +0000");
    let game = app.game()?;
    begin(&game, does)?;
    let before = game.git(&["rev-parse", "other"])?;
    let start = match does {
        Does::Undoes => "other",
        _ => "main",
    };
    let start = game.git(&["rev-parse", start])?;
    end_at(&app, &game, number)?;
    let repository = game.open()?;
    let (solved, wanted) = match does {
        Does::Undoes => ("fn main() {\n    run();\n}\n", "0\n"),
        _ => ("both\n", "1\n"),
    };
    game.write("src/main.rs", solved)?;
    let mut went_on = repository.go_on(&conflicts(&repository)?, false, &quiet());
    drop(fs::remove_file(app.path("count")));
    unlock(&game.folder.join(".git"))?;
    let words = |went_on: &Result<WentOn, GitError>| match went_on {
        Ok(went_on) => format!("{went_on:?}"),
        Err(error) => told(error),
    };
    let mut said = vec![words(&went_on)];
    for _ in 0..12 {
        if repository.state(&quiet())?.going_on.is_none() {
            break;
        }
        went_on = if let Err(error) = &went_on {
            match error.problem() {
                Problem::IsItDone(step) => {
                    // The person looks into the history. Only the last commit can be in question.
                    let commit = step.commit.as_ref().ok_or("a commit")?;
                    let changed = |of: &str| {
                        game.git(&["show", "--format=", "--name-only", "--first-parent", of])
                    };
                    let (step_changed, last) = (changed(commit.as_str())?, changed("HEAD")?);
                    let is_there =
                        last.contains(&step_changed) && game.git(&["rev-parse", "HEAD"])? != start;
                    let answer = if is_there {
                        StepIs::Done
                    } else {
                        StepIs::Missing
                    };
                    said.push(format!("{answer:?} {step_changed:?}"));
                    repository.go_on_after(step, answer, &quiet())
                }
                // The question is true, and the first answer to it brings everything back.
                Problem::StepsAreLost(lost) => {
                    assert_eq!(lost.count, 1, "{lost:?}");
                    leave(&repository, true, &Everything).map_err(|error| told(&error))?;
                    assert_eq!(repository.state(&quiet())?.going_on, None);
                    assert_eq!(game.git(&["rev-parse", "HEAD"])?, before);
                    return Ok(());
                }
                // Git 2.34 moved the branch already, and cannot end the rebase any more. Then leaving helps.
                Problem::Other if told(error).contains("update_ref failed") => {
                    leave(&repository, true, &Everything).map_err(|error| told(&error))?;
                    assert_eq!(repository.state(&quiet())?.going_on, None);
                    assert_eq!(game.git(&["rev-parse", "HEAD"])?, before);
                    return Ok(());
                }
                // What Git started can go on for a moment without it, and leave a lock too.
                Problem::Locked => {
                    unlock(&game.folder.join(".git"))?;
                    repository.go_on(&[], false, &quiet())
                }
                Problem::NothingToCommit => repository.skip(true, &Everything, &quiet()),
                Problem::HasChanges(_) => {
                    game.git(&["reset", "--quiet", "--hard"])?;
                    repository.go_on(&[], false, &quiet())
                }
                _ => repository.go_on(&conflicts(&repository)?, false, &quiet()),
            }
        } else {
            let open = conflicts(&repository)?;
            game.write("src/main.rs", solved)?;
            repository.go_on(&open, false, &quiet())
        };
        said.push(words(&went_on));
    }
    let state = repository.state(&quiet())?;
    if state.going_on.is_some() {
        let status = game.git(&["status"]);
        return Err(format!("it has no end: {:?} {status:?}", said.last()).into());
    }
    has_each_once(&game, does, &start, wanted).map_err(|error| format!("{error} {said:?}").into())
}

/// Says what is missing or there twice, seen from the commit at the start.
fn has_each_once(game: &Game<'_>, does: Does, start: &str, wanted: &str) -> Answer {
    for name in NAMES {
        if game.read(name)? != wanted {
            return Err(format!("{name} is missing").into());
        }
    }
    let range = format!("{start}..HEAD");
    let made = game.git(&["rev-list", "--count", "--no-merges", &range])?;
    let expected = match does {
        // The commit of the joined branch is moved too.
        Does::MovesJoined => "4",
        Does::Copies | Does::Undoes | Does::Moves => "3",
        Does::Joins => "2",
    };
    if made == expected {
        Ok(())
    } else {
        let status = game.git(&["status", "--short"]);
        let log = game.git(&["log", "--graph", "--oneline", "--name-only"]);
        Err(format!("{made} commits {status:?} {log:?}").into())
    }
}

fn does() -> impl Strategy<Value = Does> {
    prop::sample::select(&ALL[..])
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4, max_shrink_iters: 0, ..ProptestConfig::default() })]

    #[test]
    fn every_commit_is_there_once_after_git_was_ended(does in does(), number in 1..34_u32) {
        if time_is_over() {
            return Ok(());
        }
        let run = goes_on_after_a_kill(does, number);
        run.map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
}

/// The changes of the second commit lay in the folder and were thrown away. Then the first copy was taken for
/// it, and the app said that everything was done.
#[test]
fn a_commit_whose_changes_were_thrown_away_is_made() -> Answer {
    for number in [15, 16] {
        goes_on_after_a_kill(Does::Copies, number).map_err(|error| format!("{number}: {error}"))?;
    }
    Ok(())
}

/// Git can be ended where it cannot go on by itself any more. Then leaving is the way.
#[test]
fn a_rebase_that_was_ended_anywhere_can_be_left() -> Answer {
    for number in [1, 4, 7, 10] {
        let app = App::new()?;
        let game = app.game()?;
        begin(&game, Does::MovesJoined)?;
        let before = game.git(&["rev-parse", "other"])?;
        end_at(&app, &game, number)?;
        let repository = game.open()?;
        game.write("src/main.rs", "both\n")?;
        let went_on = repository.go_on(&conflicts(&repository)?, false, &quiet());
        drop(fs::remove_file(app.path("count")));
        unlock(&game.folder.join(".git"))?;
        assert!(!matches!(went_on, Ok(WentOn::ToTheEnd(_))), "{number}");
        let state = repository.state(&quiet())?;
        assert!(matches!(state.going_on, Some(GoingOn::Rebase { .. })));
        leave(&repository, true, &Everything).map_err(|error| told(&error))?;
        assert_eq!(repository.state(&quiet())?.going_on, None);
        assert_eq!(game.git(&["rev-parse", "HEAD"])?, before);
        assert_eq!(game.git(&["branch", "--show-current"])?, "other");
    }
    Ok(())
}

/// Goes through all of them, which the random test does not do. It runs every night, and here with
/// `cargo nextest run -p wrensmith_git --run-ignored only -E 'test(every_kill_point)'`.
#[test]
#[ignore = "it takes several minutes"]
fn every_kill_point() {
    let pass = |does| {
        let runs = (1..45).filter_map(move |number| {
            let error = goes_on_after_a_kill(does, number).err()?;
            Some(format!("{does:?} {number}: {error}"))
        });
        runs.collect::<Vec<_>>()
    };
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let runs = ALL.map(|does| scope.spawn(move || pass(does)));
        let ended = runs.into_iter();
        let ended = ended.map(|run| run.join().unwrap_or_else(|_| vec!["it panicked".into()]));
        ended.flatten().collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}
