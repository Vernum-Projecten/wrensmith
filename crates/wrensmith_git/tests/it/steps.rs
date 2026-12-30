// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lists of a rebase and of several picks as Git leaves them when it is killed at one exact moment.
//! `ended.rs` really kills it, and cannot aim between two lists.

use std::fs;
use std::time::{Duration, SystemTime};

use wrensmith_git::{GoingOn, Leaving, Problem, StepDoes, StepIs, WentOn};

use crate::picks::{commit, go_on, missed, question, three_to_pick};
use crate::support::{Answer, App, Game, file, leave, new_commit, problem, quiet, told, whole};
use crate::throwing::Everything;

const LIST: &str = ".git/rebase-merge/git-rebase-todo";
const DONE: &str = ".git/rebase-merge/done";

/// Begins a rebase of three commits, which stops at the conflict in the first one.
fn rebasing(game: &Game<'_>) -> Answer {
    three_to_pick(game)?;
    leave(&game.open()?, false, &Everything).map_err(|error| told(&error))?;
    game.git(&["switch", "--quiet", "other"])?;
    assert!(game.git(&["rebase", "main"]).is_err());
    Ok(())
}

/// Returns the commands and commits of a list of Git, without comments.
fn lines(game: &Game<'_>, list: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let list = game.read(list)?;
    let lines = list
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    Ok(lines.map(str::to_owned).collect())
}

fn write_lines(game: &Game<'_>, list: &str, lines: &[String]) -> Answer {
    game.write(list, lines.join("\n") + "\n")?;
    Ok(())
}

/// The first commit is made, and Git takes the next step out of its first list. There it is killed.
fn killed_after_the_first(game: &Game<'_>) -> Result<String, Box<dyn std::error::Error>> {
    game.write("src/main.rs", "both\n")?;
    game.git(&["add", "--all"])?;
    game.git(&["-c", "core.editor=true", "commit", "--quiet"])?;
    let made = game.git(&["rev-parse", "HEAD"])?;
    let one = game.git(&["rev-parse", "ORIG_HEAD~2"])?;
    game.write(
        ".git/rebase-merge/rewritten-list",
        format!("{one} {made}\n"),
    )?;
    for file in ["stopped-sha", "message", "author-script"] {
        drop(fs::remove_file(
            game.folder.join(".git/rebase-merge").join(file),
        ));
    }
    let mut coming = lines(game, LIST)?;
    // `--continue` writes the number before it goes on.
    let all = lines(game, DONE)?.len() + coming.len();
    std::thread::sleep(Duration::from_millis(30));
    game.write(".git/rebase-merge/end", format!("{all}\n"))?;
    let lost = coming.remove(0);
    write_lines(game, LIST, &coming)?;
    Ok(lost)
}

#[test]
fn a_step_between_the_two_lists_is_made() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    let lost = killed_after_the_first(&game)?;
    assert!(lost.contains("Two"), "{lost}");
    let went_on = go_on(&game.open()?)?;
    assert_eq!(missed(&went_on)?, [""; 0]);
    let titles = game.git(&["log", "-4", "--format=%s"])?;
    assert_eq!(titles, "Three\nTwo\nOne\nOurs");
    Ok(())
}

/// Git began with nothing yet, so there is no list of what it did.
#[test]
fn the_first_step_between_the_two_lists_is_made() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    game.git(&["reset", "--quiet", "--hard"])?;
    for file in ["done", "stopped-sha", "message", "author-script"] {
        drop(fs::remove_file(
            game.folder.join(".git/rebase-merge").join(file),
        ));
    }
    let repository = game.open()?;
    assert!(matches!(go_on(&repository)?, WentOn::Conflicts(files) if files.len() == 1));
    game.write("src/main.rs", "both\n")?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let went_on = repository.go_on(&solved, false, &quiet());
    assert_eq!(missed(&went_on.map_err(|error| told(&error))?)?, [""; 0]);
    let titles = game.git(&["log", "-4", "--format=%s"])?;
    assert_eq!(titles, "Three\nTwo\nOne\nOurs");
    Ok(())
}

/// The person changed the list in a terminal and went on, so nothing says what stood where.
#[test]
fn a_step_of_an_edited_list_is_asked_about_by_its_name() -> Answer {
    for answer in [StepIs::Missing, StepIs::Done] {
        let app = App::new()?;
        let game = app.game()?;
        rebasing(&game)?;
        let mut coming = lines(&game, LIST)?;
        coming.reverse();
        coming.extend(["label here".to_owned(), "exec true".to_owned()]);
        write_lines(&game, "my list", &coming)?;
        let editor = "sequence.editor=cp 'my list'";
        game.git(&["-c", editor, "rebase", "--edit-todo"])?;
        fs::remove_file(game.folder.join("my list"))?;
        let lost = killed_after_the_first(&game)?;
        assert!(lost.contains("Three"), "{lost}");

        let repository = game.open()?;
        let step = question(&repository)?;
        assert_eq!(
            (step.title.raw().as_str(), step.does),
            ("Three", StepDoes::Copies)
        );
        let files: Vec<String> = step.files.iter().map(ToString::to_string).collect();
        assert_eq!(files, ["three"]);
        // The screen can show the question before the person goes on.
        let going_on = repository.state(&quiet())?.going_on;
        let Some(GoingOn::Rebase { unsure, .. }) = going_on else {
            return Err(format!("{going_on:?}").into());
        };
        assert_eq!(unsure.as_ref(), Some(&step));

        let went_on = repository.go_on_after(&step, answer, &quiet());
        let went_on = went_on.map_err(|error| told(&error))?;
        let is_there = answer == StepIs::Missing;
        let expected: &[&str] = if is_there { &[] } else { &["Three"] };
        assert_eq!(missed(&went_on)?, expected);
        assert_eq!(game.folder.join("three").exists(), is_there);
    }
    Ok(())
}

/// The numbers of Git are from before the edit, and nothing is lost.
#[test]
fn a_commit_that_the_person_took_out_of_the_list_is_only_named() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    std::thread::sleep(Duration::from_millis(30));
    game.git(&[
        "-c",
        "sequence.editor=sed -i.bak '/Three/d'",
        "rebase",
        "--edit-todo",
    ])?;
    game.write("src/main.rs", "both\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let went_on = repository.go_on(&solved, false, &quiet());
    assert_eq!(missed(&went_on.map_err(|error| told(&error))?)?, ["Three"]);
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Two");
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
    let went_on = repository.skip(false, &Everything, &quiet());
    let went_on = went_on.map_err(|error| told(&error))?;
    assert_eq!(missed(&went_on)?, [""; 0]);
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
fn rebase_with(game: &Game<'_>, list: &str) -> Answer {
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

/// The person commits in a terminal within the second in which Git stopped.
#[test]
fn a_copy_of_the_same_second_is_told_by_the_log() -> Answer {
    for log_is_later in [true, false] {
        let app = App::new()?;
        let game = app.game()?;
        three_to_pick(&game)?;
        game.write("src/main.rs", "both\n")?;
        game.git(&["add", "--all"])?;
        game.git(&["-c", "core.editor=true", "commit", "--quiet"])?;
        let made = game.git(&["log", "-1", "--format=%ct"])?.parse()?;
        let made = SystemTime::UNIX_EPOCH + Duration::from_secs(made);
        let (list, log) = if log_is_later { (100, 500) } else { (500, 100) };
        for (name, part) in [("sequencer/todo", list), ("logs/HEAD", log)] {
            let file = game.folder.join(".git").join(name);
            let file = fs::File::options().append(true).open(file)?;
            file.set_modified(made + Duration::from_millis(part))?;
        }
        let repository = game.open()?;
        if log_is_later {
            assert_eq!(missed(&go_on(&repository)?)?, [""; 0]);
        } else {
            assert_eq!(question(&repository)?.title, "One");
        }
    }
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
