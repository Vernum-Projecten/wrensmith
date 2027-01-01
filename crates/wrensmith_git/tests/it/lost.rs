// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Steps of a rebase that stand in no list of Git any more, and commits that the end has no copy of.

use std::fs;
use std::time::Duration;

use wrensmith_git::{GoingOn, LostSteps, Problem, Repository, WentOn, WhyLeftOut};

use crate::picks::{go_on, missed};
use crate::steps::{DONE, LIST, left_out, lines, rebase_with, rebasing, write_lines};
use crate::support::{Answer, App, Game, file, leave, problem, quiet, told};
use crate::throwing::Everything;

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

/// Returns what is lost, and checks that the state says the same.
fn lost(repository: &Repository) -> Result<LostSteps, Box<dyn std::error::Error>> {
    let answer = problem(repository.go_on(&[], false, &quiet()))?;
    let Problem::StepsAreLost(steps) = answer else {
        return Err(format!("{answer:?}").into());
    };
    let going_on = repository.state(&quiet())?.going_on;
    let Some(GoingOn::Rebase { lost, unsure, .. }) = going_on else {
        return Err(format!("{going_on:?}").into());
    };
    assert_eq!((lost.as_ref(), unsure), (Some(&steps), None));
    Ok(steps)
}

/// Goes on knowingly, and returns the titles that the end names with the reason for each.
fn go_on_without(
    repository: &Repository,
    lost: &LostSteps,
) -> Result<Vec<(String, WhyLeftOut)>, Box<dyn std::error::Error>> {
    let went_on = repository.go_on_without(lost, &quiet());
    left_out(went_on.map_err(|error| told(&error))?)
}

fn unknown(title: &str) -> (String, WhyLeftOut) {
    (title.to_owned(), WhyLeftOut::Unknown)
}

/// The app never makes such a step by itself, also when it seems clear which one it was.
#[test]
fn a_step_between_the_two_lists_is_never_made_by_itself() -> Answer {
    for leaves in [true, false] {
        let app = App::new()?;
        let game = app.game()?;
        rebasing(&game)?;
        let before = game.git(&["rev-parse", "ORIG_HEAD"])?;
        let line = killed_after_the_first(&game)?;
        assert!(line.contains("Two"), "{line}");
        let repository = game.open()?;
        let steps = lost(&repository)?;
        assert_eq!((steps.count, steps.at), (1, 2));
        let stood_there = steps.stood_there.as_ref().map(|line| line.raw().as_str());
        assert_eq!(stood_there, Some(line.as_str()));
        assert!(matches!(&steps.begun[..], [one] if one.raw().contains("One")));
        assert!(matches!(&steps.coming[..], [three] if three.raw().contains("Three")));
        // Passing over a commit would hide the question.
        let skipped = problem(repository.skip(true, &Everything, &quiet()))?;
        assert!(matches!(skipped, Problem::StepsAreLost(_)), "{skipped:?}");
        if leaves {
            leave(&repository, false, &Everything).map_err(|error| told(&error))?;
            assert_eq!(game.git(&["rev-parse", "HEAD"])?, before);
        } else {
            assert_eq!(go_on_without(&repository, &steps)?, [unknown("Two")]);
            let titles = game.git(&["log", "-3", "--format=%s"])?;
            assert_eq!(titles, "Three\nOne\nOurs");
        }
        assert_eq!(repository.state(&quiet())?.going_on, None);
    }
    Ok(())
}

/// Git began with nothing yet, so there is no list of what it did.
#[test]
fn the_first_step_between_the_two_lists_is_told() -> Answer {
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
    let steps = lost(&repository)?;
    assert_eq!((steps.at, steps.begun.len(), steps.coming.len()), (1, 0, 2));
    assert_eq!(go_on_without(&repository, &steps)?, [unknown("One")]);
    Ok(())
}

/// The person changed the list in a terminal and went on, so nothing says what stood where.
#[test]
fn nobody_can_know_a_lost_step_of_an_edited_list() -> Answer {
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
    let line = killed_after_the_first(&game)?;
    assert!(line.contains("Three"), "{line}");
    let repository = game.open()?;
    let steps = lost(&repository)?;
    assert_eq!((steps.count, steps.at), (1, 2));
    assert_eq!(steps.stood_there, None);
    assert_eq!(steps.coming.len(), 3);
    assert_eq!(go_on_without(&repository, &steps)?, [unknown("Three")]);
    Ok(())
}

/// The person wrote `drop` or something else there. The list from before the editor does not know that, and
/// a commit that was taken out must not come back.
#[test]
fn a_lost_step_never_brings_a_removed_commit_back() -> Answer {
    for lost_line in ["drop {3}", "fixup {3}", "exec false", "label there"] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_with(
            &game,
            &format!("pick {{1}}\nbreak\n{lost_line}\npick {{2}}\n"),
        )?;
        let mut coming = lines(&game, LIST)?;
        coming.remove(0);
        write_lines(&game, LIST, &coming)?;
        let repository = game.open()?;
        let steps = lost(&repository)?;
        assert_eq!((steps.at, &steps.stood_there), (3, &None), "{lost_line}");
        assert_eq!(go_on_without(&repository, &steps)?, [unknown("three")]);
        assert_eq!(game.git(&["log", "-2", "--format=%s"])?, "two\none");
    }
    Ok(())
}

/// Another program writes the list itself, while a conflict waits. No kill is needed for that.
#[test]
fn a_line_that_another_program_took_out_is_asked_about() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    let mut coming = lines(&game, LIST)?;
    let line = coming.remove(0);
    assert!(line.contains("Two"), "{line}");
    write_lines(&game, LIST, &coming)?;
    game.write("src/main.rs", "both\n")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    let answer = problem(repository.go_on(&solved, false, &quiet()))?;
    let Problem::StepsAreLost(steps) = answer else {
        return Err(format!("{answer:?}").into());
    };
    // The conflict is solved, so the answer needs nothing more.
    assert_eq!(go_on_without(&repository, &steps)?, [unknown("Two")]);
    let titles = game.git(&["log", "-3", "--format=%s"])?;
    assert_eq!(titles, "Three\nOne\nOurs");
    Ok(())
}

/// The lists changed after the question.
#[test]
fn an_answer_about_other_lists_does_nothing() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    rebasing(&game)?;
    killed_after_the_first(&game)?;
    let repository = game.open()?;
    let steps = lost(&repository)?;
    write_lines(&game, LIST, &[])?;
    let answer = problem(repository.go_on_without(&steps, &quiet()))?;
    assert!(matches!(answer, Problem::ChangedMeanwhile(_)), "{answer:?}");
    assert_eq!(lost(&repository)?.count, 2);
    Ok(())
}

/// The end leads to no copy of these, and says why when a list does.
#[test]
fn the_end_names_what_a_list_leaves_out() -> Answer {
    let removed = |title: &str| (title.to_owned(), WhyLeftOut::Removed);
    for (list, expected) in [
        (
            "pick {1}\nbreak\ndrop {2}\npick {3}\n",
            vec![removed("two")],
        ),
        (
            "drop {2}\npick {1}\nbreak\npick {3}\n",
            vec![removed("two")],
        ),
        ("pick {1}\nbreak\npick {3}\n", vec![unknown("two")]),
        // These two have their work in the commit before.
        ("pick {2}\nfixup {1}\nbreak\npick {3}\n", vec![]),
        ("pick {2}\nbreak\nsquash {1}\npick {3}\n", vec![]),
        ("pick {1}\nbreak\nfixup {2}\npick {3}\n", vec![]),
        ("pick {2}\nexec true\nfixup {1}\nbreak\npick {3}\n", vec![]),
        // The branch goes back, and nothing leads to what was made before.
        (
            "label here\npick {2}\npick {1}\nbreak\nreset here\npick {3}\n",
            vec![unknown("one"), unknown("two")],
        ),
    ] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_with(&game, list)?;
        let went_on = go_on(&game.open()?)?;
        let mut named = left_out(went_on)?;
        named.sort_by(|one, other| one.0.cmp(&other.0));
        assert_eq!(named, expected, "{list}");
    }
    Ok(())
}

/// A joining commit has the choices of the person in it, and a rebase that keeps branches lists it.
#[test]
fn a_lost_join_of_two_branches_is_named_with_its_commits() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for name in ["one", "two"] {
        game.write(name, "1\n")?;
        game.save(name)?;
    }
    game.git(&["switch", "--quiet", "--create", "side", "HEAD~1"])?;
    game.write("side", "1\n")?;
    game.save("side")?;
    game.git(&["switch", "--quiet", "-"])?;
    game.git(&["merge", "--quiet", "--message", "Join", "side"])?;
    game.git(&["branch", "--quiet", "--delete", "--force", "side"])?;
    let editor = "sequence.editor=sed -i.old -e '/^merge/i\\\nbreak\n'";
    game.git(&[
        "-c",
        editor,
        "rebase",
        "--interactive",
        "--rebase-merges",
        "--force-rebase",
        "HEAD~2",
    ])?;
    let mut coming = lines(&game, LIST)?;
    let line = coming.remove(0);
    assert!(line.starts_with("merge"), "{line}");
    write_lines(&game, LIST, &coming)?;
    let repository = game.open()?;
    let steps = lost(&repository)?;
    let mut named = go_on_without(&repository, &steps)?;
    named.sort_by(|one, other| one.0.cmp(&other.0));
    assert_eq!(named, [unknown("Join"), unknown("side")]);
    Ok(())
}

/// Git makes no joining commit when nothing is left to join, and says nothing. In a rebase where it does make
/// one, nothing is named.
#[test]
fn a_join_with_nothing_to_join_is_named() -> Answer {
    for (without, expected) in [
        (None, vec![]),
        (Some("pick"), vec![unknown("Join"), unknown("side")]),
    ] {
        for how in [None, Some("--reset-author-date")] {
            let app = App::new()?;
            let game = app.game()?;
            for name in ["one", "two"] {
                game.write(name, "1\n")?;
                game.save(name)?;
            }
            game.git(&["switch", "--quiet", "--create", "side", "HEAD~1"])?;
            game.write("side", "1\n")?;
            game.save("side")?;
            game.git(&["switch", "--quiet", "-"])?;
            game.git(&["merge", "--quiet", "--message", "Join", "side"])?;
            game.git(&["branch", "--quiet", "--delete", "--force", "side"])?;
            let editor = "sequence.editor=sed -i.old -e '1i\\\nbreak\n'";
            let begin = ["-c", editor, "rebase", "--interactive", "--rebase-merges"];
            let end = ["--force-rebase", "HEAD~2"];
            let words = begin.into_iter().chain(how).chain(end);
            game.git(&words.collect::<Vec<_>>())?;
            let repository = game.open()?;
            // Older ones than Git 2.41 count the empty lines of the list too, and none of these is a step.
            let went_on = if let Some(without) = without {
                let list = game.read(LIST)?;
                let is_lost = |line: &&str| line.starts_with(without) && line.ends_with("side");
                let list: Vec<&str> = list.lines().filter(|line| !is_lost(line)).collect();
                game.write(LIST, list.join("\n") + "\n")?;
                let steps = lost(&repository)?;
                assert_eq!(steps.count, 1, "{steps:?}");
                repository.go_on_without(&steps, &quiet())
            } else {
                repository.go_on(&[], false, &quiet())
            };
            let mut named = left_out(went_on.map_err(|error| told(&error))?)?;
            named.sort_by(|one, other| one.0.cmp(&other.0));
            assert_eq!(named, expected, "{without:?} {how:?}");
        }
    }
    Ok(())
}

/// `break` and `edit` are stops that the person wrote, and the rebase is not at its end there.
#[test]
fn a_stop_in_the_list_is_no_end() -> Answer {
    for list in [
        "pick {2}\nbreak\npick {1}\nbreak\npick {3}\n",
        "pick {2}\nbreak\nedit {1}\npick {3}\n",
    ] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_with(&game, list)?;
        let repository = game.open()?;
        assert_eq!(go_on(&repository)?, WentOn::Waits, "{list}");
        assert!(repository.state(&quiet())?.going_on.is_some());
        assert_eq!(missed(&go_on(&repository)?)?, [""; 0], "{list}");
        assert_eq!(repository.state(&quiet())?.going_on, None);
    }
    Ok(())
}

/// Git reads tabs and spaces before and between the words, and passes over comments. So does the count.
#[test]
fn a_list_with_other_spaces_has_the_same_steps() -> Answer {
    for (before, between) in [("", "\t"), ("  ", " "), ("\t", "  ")] {
        let app = App::new()?;
        let game = app.game()?;
        rebase_with(&game, "pick {2}\nbreak\npick {1}\npick {3}\n")?;
        let coming = lines(&game, LIST)?;
        let coming = coming.iter().map(|line| {
            let line = line.replacen(' ', between, 1);
            format!("{before}{line}\n# pick this is no step\n")
        });
        game.write(LIST, coming.collect::<String>())?;
        let went_on = go_on(&game.open()?)?;
        assert_eq!(missed(&went_on)?, [""; 0], "{before:?} {between:?}");
        assert_eq!(game.git(&["log", "-3", "--format=%s"])?, "three\none\ntwo");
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
