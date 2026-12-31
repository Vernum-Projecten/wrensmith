// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lists of a rebase and of several picks as Git leaves them when it is killed at one exact moment.
//! `ended.rs` really kills it, and cannot aim between two lists.

use std::fs;

use wrensmith_git::{Leaving, Problem, StepDoes, StepIs, WentOn, WhyLeftOut};

use crate::picks::{commit, go_on, missed, question, three_to_pick};
use crate::support::{Answer, App, Game, file, leave, new_commit, problem, quiet, told, whole};
use crate::throwing::Everything;

pub(crate) const LIST: &str = ".git/rebase-merge/git-rebase-todo";
pub(crate) const DONE: &str = ".git/rebase-merge/done";

/// Begins a rebase of three commits, which stops at the conflict in the first one.
pub(crate) fn rebasing(game: &Game<'_>) -> Answer {
    three_to_pick(game)?;
    leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
    game.git(&["switch", "--quiet", "other"])?;
    assert!(game.git(&["rebase", "main"]).is_err());
    Ok(())
}

/// Returns the commands and commits of a list of Git, without comments.
pub(crate) fn lines(
    game: &Game<'_>,
    list: &str,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let list = game.read(list)?;
    let lines = list
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    Ok(lines.map(str::to_owned).collect())
}

pub(crate) fn write_lines(game: &Game<'_>, list: &str, lines: &[String]) -> Answer {
    let text: String = lines.iter().flat_map(|line| [line, "\n"]).collect();
    game.write(list, text)?;
    Ok(())
}

pub(crate) fn left_out(
    went_on: WentOn,
) -> Result<Vec<(String, WhyLeftOut)>, Box<dyn std::error::Error>> {
    let WentOn::ToTheEnd(left_out) = went_on else {
        return Err(format!("{went_on:?}").into());
    };
    let named = left_out.into_iter();
    Ok(named
        .map(|one| (one.commit.title.raw().clone(), one.why))
        .collect())
}

/// A later commit of a rebase cannot be signed. Git leaves its new files in the index.
#[test]
fn a_new_file_that_waits_for_a_signature_is_named() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "pick {2}\nbreak\npick {1}\npick {3}\n")?;
    game.write(".git/rebase-merge/gpg_sign_opt", "-S\n")?;
    game.git(&["config", "gpg.program", "false"])?;
    let repository = game.open()?;
    let stopped = problem(repository.go_on(&[], false, &quiet()))?;
    assert!(matches!(stopped, Problem::Signing), "{stopped:?}");
    fs::remove_file(game.folder.join(".git/rebase-merge/gpg_sign_opt"))?;
    let went_on = repository.go_on(&[], false, &quiet());
    if went_on.is_ok() {
        // Since Git 2.56 it knows the step again, and makes it from what waits.
        assert_eq!(
            went_on.map_err(|error| told(&error))?,
            WentOn::ToTheEnd(vec![])
        );
        assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "three\none\ntwo");
        return Ok(());
    }
    let stopped = problem(went_on)?;
    if matches!(stopped, Problem::NothingToCommit) {
        // Git 2.34 makes the commit by itself, and then begins with the same step again.
        assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "one");
        return Ok(());
    }
    let Problem::HasChanges(files) = stopped else {
        return Err(format!("{stopped:?}").into());
    };
    let files: Vec<String> = files.iter().map(ToString::to_string).collect();
    assert_eq!(files, ["one"]);
    Ok(())
}

/// Git stops at a commit that is undone already, and says only in words why.
#[test]
fn a_commit_that_is_undone_already_is_passed_over_in_a_row() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for name in ["a", "b", "c"] {
        game.write(name, "0\n")?;
    }
    game.save("Base")?;
    for name in ["a", "b", "c"] {
        game.write(name, "1\n")?;
        game.save(name)?;
    }
    game.write("b", "0\n")?;
    game.save("b again")?;
    let undone = ["revert", "--no-edit", "HEAD~1", "HEAD~2", "HEAD~3"];
    assert!(game.git(&undone).is_err());
    let repository = game.open()?;
    let stopped = problem(repository.go_on(&[], false, &quiet()))?;
    assert!(matches!(stopped, Problem::NothingToCommit), "{stopped:?}");
    let to_skip = repository.to_skip(&quiet())?;
    let title = to_skip.commit.map(|commit| commit.title);
    assert_eq!((title, to_skip.files), (Some("b".into()), Vec::new()));
    let went_on = repository.skip(false, &Everything, &quiet());
    let went_on = went_on.map_err(|error| told(&error))?;
    let passed_over = ("b".to_owned(), WhyLeftOut::PassedOver);
    assert_eq!(left_out(went_on)?, [passed_over]);
    assert_eq!(repository.state(&quiet())?.going_on, None);
    for name in ["a", "b", "c"] {
        assert_eq!(game.read(name)?, "0\n", "{name}");
    }
    Ok(())
}

/// Git was killed after the commit and before the next list, so the commit is undone a second time.
#[test]
fn a_commit_that_git_undid_right_before_a_kill_is_passed_over() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for name in ["a", "b", "c"] {
        game.write(name, "1\n")?;
        game.save(name)?;
    }
    game.write("c", "2\n")?;
    game.save("Later")?;
    let undone = ["revert", "--no-edit", "HEAD~1", "HEAD~2", "HEAD~3"];
    assert!(game.git(&undone).is_err());
    let list = game.read(".git/sequencer/todo")?;
    let rest = list.split_once('\n').ok_or("three lines")?.1.to_owned();
    game.write("c", "solved\n")?;
    let two = game.git(&["rev-parse", "HEAD~2"])?;
    game.git(&["add", "--all"])?;
    game.git(&["commit", "--quiet", "--message", "Undo c"])?;
    game.git(&["revert", "--no-edit", &two])?;
    game.write(".git/sequencer/todo", rest)?;
    let made = game.git(&["rev-parse", "HEAD"])?;
    game.write(".git/sequencer/abort-safety", format!("{made}\n"))?;
    let repository = game.open()?;
    let stopped = problem(repository.go_on(&[], false, &quiet()))?;
    assert!(matches!(stopped, Problem::NothingToCommit), "{stopped:?}");
    let went_on = repository.skip(false, &Everything, &quiet());
    went_on.map_err(|error| told(&error))?;
    assert_eq!(repository.state(&quiet())?.going_on, None);
    assert!(!game.folder.join("a").exists() && !game.folder.join("b").exists());
    Ok(())
}

/// The person has to commit such a file before Git goes on, and gets the question only after that.
#[test]
fn a_conflict_from_a_stash_does_not_bring_the_question_again_and_again() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("mine", "0\n")?;
    game.save("Base")?;
    three_to_pick(&game)?;
    game.write("src/main.rs", "both\n")?;
    game.git(&["add", "--all"])?;
    let author = "--author=Somebody <somebody@example.org>";
    game.git(&["commit", "--quiet", "--message", "My own", author])?;
    game.write("mine", "work\n")?;
    game.git(&["stash", "--quiet"])?;
    game.write("mine", "other\n")?;
    game.git(&["commit", "--quiet", "--all", "--message", "Other work"])?;
    assert!(game.git(&["stash", "pop"]).is_err());

    let repository = game.open()?;
    let open = problem(repository.go_on(&[], false, &quiet()))?;
    assert!(matches!(open, Problem::Conflicts(files) if files.len() == 1));
    game.write("mine", "solved\n")?;
    let solved = [file(&repository.state(&quiet())?, "mine")?.path];
    let stopped = problem(repository.go_on(&solved, false, &quiet()))?;
    let Problem::HasChanges(files) = stopped else {
        return Err(format!("{stopped:?}").into());
    };
    assert_eq!(files, solved);
    commit(&repository, "Solved", &["mine"])?;
    let step = question(&repository)?;
    let since: Vec<&str> = step
        .since
        .iter()
        .map(|one| one.title.raw().as_str())
        .collect();
    assert_eq!(since, ["Solved", "Other work", "My own"]);
    let went_on = repository.go_on_after(&step, StepIs::Done, &quiet());
    assert_eq!(missed(&went_on.map_err(|error| told(&error))?)?, [""; 0]);
    assert_eq!(game.git(&["log", "-2", "--format=%s"])?, "Three\nTwo");
    Ok(())
}

/// Something else was committed while the person thought about the question.
#[test]
fn an_answer_to_an_old_question_does_nothing() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    game.git(&["reset", "--quiet", "--hard"])?;
    let repository = game.open()?;
    let step = question(&repository)?;
    game.write("late", "l\n")?;
    game.git(&["add", "late"])?;
    game.git(&["commit", "--quiet", "--message", "Late"])?;
    let before = game.git(&["rev-parse", "HEAD"])?;
    let answer = problem(repository.go_on_after(&step, StepIs::Done, &quiet()))?;
    assert!(matches!(answer, Problem::ChangedMeanwhile(_)), "{answer:?}");
    assert_eq!(game.git(&["rev-parse", "HEAD"])?, before);
    Ok(())
}

/// Begins a rebase with this list, where `{1}`, `{2}` and `{3}` stand for the three commits.
pub(crate) fn rebase_with(game: &Game<'_>, list: &str) -> Answer {
    for name in ["one", "two", "three"] {
        game.write(name, "1\n")?;
        game.save(name)?;
    }
    let mut list = list.to_owned();
    for (at, commit) in ["HEAD~2", "HEAD~1", "HEAD"].iter().enumerate() {
        let commit = game.git(&["rev-parse", commit])?;
        list = list.replace(&format!("{{{}}}", at + 1), &commit);
    }
    game.write(".git/my-list", list)?;
    let editor = "sequence.editor=cp .git/my-list";
    // Git ends well when the list has a stop, and badly when a command in it fails.
    drop(game.git(&["-c", editor, "rebase", "--interactive", "HEAD~3"]));
    assert!(game.folder.join(".git/rebase-merge").exists());
    Ok(())
}

/// Moves three commits to another place. The one in the middle is a step of this kind and stops at a conflict.
pub(crate) fn rebase_onto(game: &Game<'_>, what: &str) -> Answer {
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("one", "1\n")?;
    game.save("First")?;
    game.write("src/main.rs", "theirs\n")?;
    game.write("two", "2\n")?;
    game.save("Step")?;
    game.write("three", "3\n")?;
    game.save("Last")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    game.git(&["switch", "--quiet", "other"])?;
    let numbers = game.git(&["log", "--reverse", "--format=%H", "-3"])?;
    let whats = ["pick", what, "pick"];
    let list = whats.iter().zip(numbers.lines());
    let list: String = list
        .flat_map(|(what, number)| [what, " ", number, "\n"])
        .collect();
    game.write(".git/my-list", list)?;
    let editor = "sequence.editor=cp .git/my-list";
    assert!(
        game.git(&["-c", editor, "rebase", "--interactive", "main"])
            .is_err()
    );
    Ok(())
}

/// Moves the next step to those that Git began, as right before a kill.
fn begin_the_next(game: &Game<'_>) -> Answer {
    let (mut coming, mut done) = (lines(game, LIST)?, lines(game, DONE)?);
    done.push(coming.remove(0));
    write_lines(game, LIST, &coming)?;
    write_lines(game, DONE, &done)
}

#[test]
fn a_killed_label_is_written_again() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(
        &game,
        "pick {1}\nbreak\nlabel here\npick {2}\nreset here\npick {3}\n",
    )?;
    begin_the_next(&game)?;
    let went_on = go_on(&game.open()?)?;
    assert_eq!(missed(&went_on)?, [""; 0]);
    assert_eq!(game.git(&["log", "-2", "--format=%s"])?, "three\none");
    Ok(())
}

#[test]
fn a_killed_fixup_is_not_taken_for_done() -> Answer {
    let mut app = App::new()?;
    app.set("GIT_AUTHOR_DATE", "1700000000 +0000");
    let game = app.game()?;
    rebase_with(&game, "pick {2}\nbreak\nfixup {1}\npick {3}\n")?;
    begin_the_next(&game)?;
    // Without the stop, Git notes the commit before a `fixup` in another list.
    let made = game.read(".git/rebase-merge/rewritten-list")?;
    let old = made.split(' ').next().ok_or("a commit")?;
    game.write(".git/rebase-merge/rewritten-pending", format!("{old}\n"))?;
    fs::remove_file(game.folder.join(".git/rebase-merge/rewritten-list"))?;
    let repository = game.open()?;
    let step = question(&repository)?;
    let title = step.title.raw().as_str();
    assert_eq!((title, step.does), ("one", StepDoes::JoinsCommits));
    let went_on = repository.go_on_after(&step, StepIs::Missing, &quiet());
    assert_eq!(missed(&went_on.map_err(|error| told(&error))?)?, [""; 0]);
    assert_eq!(game.git(&["log", "-2", "--format=%s"])?, "three\ntwo");
    assert_eq!(game.read("one")?, "1\n");
    Ok(())
}

/// The commit is made there, and the person may change it.
#[test]
fn a_stop_to_change_a_commit_asks_nothing() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "edit {2}\npick {1}\npick {3}\n")?;
    game.write("two", "changed\n")?;
    game.git(&["add", "--all"])?;
    game.git(&[
        "commit",
        "--quiet",
        "--amend",
        "--message",
        "two, changed",
        "--reset-author",
    ])?;
    let went_on = go_on(&game.open()?)?;
    assert_eq!(missed(&went_on)?, [""; 0]);
    let titles = game.git(&["log", "-3", "--format=%s"])?;
    assert_eq!(titles, "three\none\ntwo, changed");
    Ok(())
}

/// Git writes over no file, so it puts the step back. Then it stands in both lists.
#[test]
fn a_step_that_git_put_back_is_made_once() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "pick {2}\nbreak\npick {1}\npick {3}\n")?;
    game.write("one", "mine\n")?;
    assert!(game.git(&["rebase", "--continue"]).is_err());
    assert_eq!(lines(&game, LIST)?.len(), 2);
    fs::remove_file(game.folder.join("one"))?;
    let went_on = go_on(&game.open()?)?;
    assert_eq!(missed(&went_on)?, [""; 0]);
    assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "three\none\ntwo");
    Ok(())
}

/// An AI tool makes several commits in one second. The first one stands in its place already, and Git notes
/// nothing of it, so it must not stand for the second one.
#[test]
fn an_untouched_commit_does_not_stand_for_the_next_one() -> Answer {
    let mut app = App::new()?;
    app.set("GIT_AUTHOR_DATE", "1700000000 +0000");
    let game = app.game()?;
    rebase_with(&game, "pick {1}\nbreak\npick {3}\npick {2}\n")?;
    begin_the_next(&game)?;
    let went_on = go_on(&game.open()?)?;
    assert_eq!(missed(&went_on)?, [""; 0]);
    assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "two\nthree\none");
    Ok(())
}

/// Somebody else's commit stands where the copy would be.
#[test]
fn a_commit_of_another_author_is_no_copy_in_a_rebase() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "pick {2}\nbreak\npick {1}\npick {3}\n")?;
    begin_the_next(&game)?;
    game.write("extra", "x\n")?;
    game.git(&["add", "--all"])?;
    let author = "--author=Somebody <somebody@example.org>";
    game.git(&["commit", "--quiet", "--message", "Extra", author])?;
    let repository = game.open()?;
    let step = question(&repository)?;
    assert_eq!(step.title, "one");
    let went_on = repository.go_on_after(&step, StepIs::Missing, &quiet());
    assert_eq!(missed(&went_on.map_err(|error| told(&error))?)?, [""; 0]);
    let titles = game.git(&["log", "-4", "--format=%s"])?;
    assert_eq!(titles, "three\none\nExtra\ntwo");
    Ok(())
}

/// The log of `HEAD` tells later which commits the app went back over.
#[test]
fn leaving_stands_in_the_log() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    let repository = game.open()?;
    game.write("src/main.rs", "both\n")?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    repository.commit(&new_commit("One", what), &quiet())?;
    // Git adds to a log that is there, and begins none.
    game.git(&["config", "core.logAllRefUpdates", "false"])?;
    fs::remove_dir_all(game.folder.join(".git/logs"))?;
    let what = repository.to_leave(Leaving::GoBack, false, &quiet())?;
    let left = repository.leave(&what, &Everything, &quiet());
    left.map_err(|error| told(&error))?;
    let log = game.git(&["reflog", "--format=%gd %H", "HEAD"])?;
    let last = game.git(&["rev-parse", "HEAD"])?;
    assert!(
        log.lines().next().is_some_and(|line| line.ends_with(&last)),
        "{log}"
    );
    Ok(())
}

/// Between two commits of a rebase, Git goes on with nothing that waits for a commit.
#[test]
fn staged_files_stop_a_rebase_by_their_names() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "pick {1}\nbreak\npick {2}\npick {3}\n")?;
    game.write("mine", "m\n")?;
    game.git(&["add", "mine"])?;
    game.write("one", "changed\n")?;
    game.git(&["add", "one"])?;
    let stopped = problem(game.open()?.go_on(&[], false, &quiet()))?;
    let Problem::HasChanges(files) = stopped else {
        return Err(format!("{stopped:?}").into());
    };
    assert!(
        files.iter().any(|file| file.to_string() == "one"),
        "{files:?}"
    );
    assert_eq!(game.read("mine")?, "m\n");
    Ok(())
}

/// The person changes a file without a word to Git, in a rebase that waits.
#[test]
fn changed_files_stop_a_rebase_by_their_names() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "pick {1}\nbreak\npick {2}\npick {3}\n")?;
    game.write("one", "changed\n")?;
    let stopped = problem(game.open()?.go_on(&[], false, &quiet()))?;
    let Problem::HasChanges(files) = stopped else {
        return Err(format!("{stopped:?}").into());
    };
    let files: Vec<String> = files.iter().map(ToString::to_string).collect();
    assert_eq!(files, ["one"]);
    Ok(())
}

/// Git stopped to let the person change a commit. They made another one, and began with the next.
#[test]
fn staged_files_after_an_own_commit_stop_a_rebase() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebase_with(&game, "edit {2}\npick {1}\npick {3}\n")?;
    game.write("own", "1\n")?;
    game.save("Own")?;
    game.write("own", "2\n")?;
    game.git(&["add", "own"])?;
    let stopped = problem(game.open()?.go_on(&[], false, &quiet()))?;
    let Problem::HasChanges(files) = stopped else {
        return Err(format!("{stopped:?}").into());
    };
    let files: Vec<String> = files.iter().map(ToString::to_string).collect();
    assert_eq!(files, ["own"]);
    Ok(())
}

/// Git says then that it could not commit, and the reason before that.
#[test]
fn a_signature_that_fails_in_a_rebase_is_named() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    game.git(&["config", "gpg.program", "false"])?;
    // Git writes this when a rebase begins with `commit.gpgSign`.
    game.write(".git/rebase-merge/gpg_sign_opt", "-S\n")?;
    game.write("src/main.rs", "both\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let stopped = problem(repository.go_on(&solved, false, &quiet()))?;
    assert!(matches!(stopped, Problem::Signing), "{stopped:?}");
    Ok(())
}

/// Git says something else for each, depending on what lies beside it.
#[test]
fn a_step_with_nothing_left_beside_other_work_is_told() -> Answer {
    for (undoes, beside) in [(true, "new"), (true, "b"), (false, "new"), (false, "b")] {
        let app = App::new()?;
        let game = app.game()?;
        for (name, text) in [
            ("a", "0\n"),
            ("b", "0\n"),
            ("a", "1\n"),
            ("c", "1\n"),
            ("a", "2\n"),
        ] {
            game.write(name, text)?;
            game.save(&format!("{name} {text}"))?;
        }
        let stopped = if undoes {
            game.git(&["revert", "--no-edit", "HEAD~2", "HEAD~1"])
        } else {
            game.git(&["cherry-pick", "HEAD~2", "HEAD~1"])
        };
        assert!(stopped.is_err());
        game.write("a", "2\n")?;
        game.write(beside, "mine\n")?;
        let repository = game.open()?;
        let solved = [file(&repository.state(&quiet())?, "a")?.path];
        let stopped = problem(repository.go_on(&solved, false, &quiet()))?;
        let is_told = matches!(stopped, Problem::NothingToCommit);
        assert!(is_told, "{undoes} {beside}: {stopped:?}");
        assert_eq!(game.read(beside)?, "mine\n");
    }
    Ok(())
}

/// `git am` has words of its own for it.
#[test]
fn a_patch_with_nothing_left_is_passed_over() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
    let patches = app.path("patches").display().to_string();
    let made = game.git(&["format-patch", "-o", &patches, "other~3..other"])?;
    let words: Vec<&str> = ["am", "--3way"].into_iter().chain(made.lines()).collect();
    assert!(game.git(&words).is_err());
    game.write("src/main.rs", "ours\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let stopped = problem(repository.go_on(&solved, false, &quiet()))?;
    assert!(matches!(stopped, Problem::NothingToCommit), "{stopped:?}");
    let went_on = repository.skip(false, &Everything, &quiet());
    went_on.map_err(|error| told(&error))?;
    assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "Three\nTwo\nOurs");
    Ok(())
}
