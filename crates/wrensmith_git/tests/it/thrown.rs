// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the changes in the index are those of the step that Git stopped in. What the app does then is the
//! same for a rebase of both kinds, a pick and a revert. `mixed.rs` looks for cases that nobody thought of.

use wrensmith_git::{Change, Choice, Problem, StepIs, WentOn};

use crate::gone::{makes_it_again, waits};
use crate::picks::{commit, go_on, question};
use crate::steps::rebase_onto;
use crate::support::{Answer, App, Game, new_commit, problem, quiet, throw, told, whole};
use crate::throwing::Everything;

/// Every way to throw a solved step away that leaves the files of Git as they are.
#[test]
fn a_step_that_only_its_files_can_miss_is_asked_about() -> Answer {
    let restore = ["restore", "--source=HEAD", "--staged", "--worktree", "."];
    let read = ["read-tree", "--reset", "-u", "HEAD"];
    let ways: [(&str, &[&[&str]]); 4] = [
        ("restore", &[&restore]),
        (
            "rm",
            &[
                &["rm", "-rfq", "."],
                &["checkout", "--quiet", "HEAD", "--", "."],
            ],
        ),
        ("read-tree", &[&read]),
        ("in the app", &[]),
    ];
    for (way, words) in ways {
        let app = App::new()?;
        let game = app.game()?;
        rebase_onto(&game, "pick")?;
        game.write("src/main.rs", "both\n")?;
        game.git(&["add", "--all"])?;
        let repository = game.open()?;
        for words in words {
            game.git(words)?;
        }
        if words.is_empty() {
            let all = repository.state(&quiet())?.files;
            let all: Vec<Choice> = all
                .into_iter()
                .map(|file| Choice::Whole(file.path))
                .collect();
            throw(&repository, &all, true, &Everything).map_err(|error| told(&error))?;
        }
        assert!(game.folder.join(".git/MERGE_MSG").exists(), "{way}");
        // A changed file that is in no index stands in the way as well.
        game.write("mine", "1\n")?;
        game.git(&["add", "mine"])?;
        game.write("one", "2\n")?;
        assert_eq!(waits(&game)?, ["mine", "one"], "{way}");
        commit(&repository, "Mine", &["mine", "one"])?;
        let step = question(&repository)?;
        makes_it_again(&game, &step, "Last\nStep\nMine\nFirst")?;
        assert_eq!(
            game.git(&["log", "-1", "--format=%s", "--", "mine"])?,
            "Mine"
        );
    }
    Ok(())
}

/// Returns the author and the message of the commit that brought the file `two`.
fn made_two(game: &Game<'_>) -> Result<String, Box<dyn std::error::Error>> {
    game.git(&[
        "log",
        "-1",
        "--format=%an: %B",
        "--diff-filter=A",
        "--",
        "two",
    ])
}

/// Three commits, the one in the middle by Bea and with this message. The other branch has its own version of a
/// file.
fn by_bea(game: &Game<'_>, message: &str) -> Answer {
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("one", "1\n")?;
    game.save("First")?;
    game.write("src/main.rs", "theirs\n")?;
    game.write("two", "2\n")?;
    game.git(&["add", "--all"])?;
    let author = "--author=Bea <bea@example.org>";
    let words = [
        "commit",
        "--quiet",
        "--cleanup=verbatim",
        "--allow-empty-message",
        author,
        "--message",
        message,
    ];
    game.git(&words)?;
    game.write("three", "3\n")?;
    game.save("Last")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    Ok(())
}

/// This way of Git keeps no list, and names the commit in another file.
#[test]
fn a_rebase_without_a_list_keeps_each_author() -> Answer {
    for words in [
        &["rebase", "--apply", "main"][..],
        &["-c", "rebase.backend=apply", "rebase", "main"],
    ] {
        let app = App::new()?;
        let game = app.game()?;
        by_bea(&game, "Step")?;
        game.git(&["switch", "--quiet", "other"])?;
        assert!(game.git(words).is_err());
        game.write("src/main.rs", "both\n")?;
        game.git(&["add", "--all"])?;
        let repository = game.open()?;
        let new = new_commit("Mine", whole(&repository.state(&quiet())?, &["two"])?);
        let refused = problem(repository.commit(&new, &quiet()))?;
        assert!(matches!(refused, Problem::GoingOn(_)), "{refused:?}");

        game.git(&["reset", "--quiet", "--hard"])?;
        game.write("mine", "1\n")?;
        game.git(&["add", "mine"])?;
        assert_eq!(waits(&game)?, ["mine"]);
        commit(&repository, "Mine", &["mine"])?;
        let step = question(&repository)?;
        makes_it_again(&game, &step, "Last\nStep\nMine\nFirst")?;
        assert_eq!(made_two(&game)?, "Bea: Step");
    }
    Ok(())
}

/// The same can happen while a commit is copied or undone. Git would take the commit of the person for the end.
#[test]
fn a_commit_of_the_person_does_not_end_a_pick() -> Answer {
    for (undoes, list, title) in [
        (false, false, "Step"),
        (false, false, "#1 step"),
        (false, true, "#1 step"),
        (true, false, "Step"),
    ] {
        let app = App::new()?;
        let game = app.game()?;
        by_bea(&game, title)?;
        let stopped = match (undoes, list) {
            (true, _) => {
                game.git(&["merge", "--quiet", "--strategy=ours", "--no-edit", "other"])?;
                game.git(&["checkout", "--quiet", "other", "--", "two"])?;
                game.save("Two")?;
                game.git(&["revert", "--no-edit", "other~1"])
            }
            (false, true) => game.git(&["cherry-pick", "main~1..other"]),
            (false, false) => game.git(&["cherry-pick", "other~1"]),
        };
        assert!(stopped.is_err());
        let before = game.git(&["ls-tree", "--name-only", "HEAD", "two"])?;
        game.git(&["restore", "--source=HEAD", "--staged", "--worktree", "."])?;
        game.write("mine", "1\n")?;
        game.git(&["add", "mine"])?;
        assert_eq!(waits(&game)?, ["mine"]);
        let repository = game.open()?;
        commit(&repository, "Mine", &["mine"])?;
        assert_eq!(game.git(&["log", "-1", "--format=%an %s"])?, "Ann Mine");
        assert_eq!(
            game.git(&["ls-tree", "--name-only", "HEAD", "two"])?,
            before
        );
        // The step is still there, and Git says that nothing is left of it.
        assert!(repository.state(&quiet())?.going_on.is_some());
        let stopped = problem(repository.go_on(&[], false, &quiet()))?;
        assert!(matches!(stopped, Problem::NothingToCommit), "{stopped:?}");
    }
    Ok(())
}

/// The files of the step are there, and Git has lost its message. The person says that this is the step.
#[test]
fn a_solved_step_that_was_put_away_for_a_moment_keeps_its_author() -> Answer {
    let ways: [&[&[&str]]; 2] = [
        &[
            &["stash", "--quiet"],
            &["stash", "pop", "--quiet", "--index"],
        ],
        &[&["reset", "--quiet"], &["add", "--all"]],
    ];
    for way in ways {
        for (rebases, message) in [
            (true, "Step"),
            (true, "#12 repair"),
            (false, "Step"),
            (false, "#12 repair"),
        ] {
            let app = App::new()?;
            let game = app.game()?;
            by_bea(&game, message)?;
            if rebases {
                game.git(&["switch", "--quiet", "other"])?;
                assert!(game.git(&["rebase", "main"]).is_err());
            } else {
                assert!(game.git(&["cherry-pick", "main~1..other"]).is_err());
            }
            game.write("src/main.rs", "both\n")?;
            game.git(&["add", "--all"])?;
            for words in way {
                game.git(words)?;
            }
            let repository = game.open()?;
            let step = question(&repository)?;
            let waiting: Vec<String> = step.waiting.iter().map(ToString::to_string).collect();
            assert_eq!(waiting, ["src/main.rs", "two"], "{way:?} {rebases}");
            let went_on = repository.go_on_after(&step, StepIs::Done, &quiet());
            assert!(matches!(went_on, Ok(WentOn::ToTheEnd(_))), "{went_on:?}");
            assert_eq!(
                made_two(&game)?,
                format!("Bea: {message}"),
                "{way:?} {rebases}"
            );
            assert_eq!(game.committed("src/main.rs")?, "both");
        }
    }
    Ok(())
}

/// Git takes such a line for a comment. With nothing else in the message, it cannot go on.
#[test]
fn a_message_with_the_sign_of_a_comment_stays() -> Answer {
    for message in ["#123 repair", "Step\n\n#123 is done\nand more", ""] {
        for words in [
            &["rebase", "main"][..],
            &["rebase", "--signoff", "main"],
            &["rebase", "--apply", "main"],
            &["cherry-pick", "main~1..other"],
            &["cherry-pick", "-x", "other~1"],
        ] {
            // Only the lists of Git take a commit without a message.
            if message.is_empty() && words != ["rebase", "main"] {
                continue;
            }
            let app = App::new()?;
            let game = app.game()?;
            by_bea(&game, message)?;
            if words.contains(&"rebase") {
                game.git(&["switch", "--quiet", "other"])?;
            }
            assert!(game.git(words).is_err());
            game.write("src/main.rs", "both\n")?;
            game.git(&["add", "--all"])?;
            assert_eq!(go_on(&game.open()?)?, WentOn::ToTheEnd(vec![]));
            let made = made_two(&game)?;
            assert!(
                made.starts_with(format!("Bea: {message}").trim_end()),
                "{made}"
            );
            assert_eq!(made.contains("Signed-off-by"), words.contains(&"--signoff"));
            assert_eq!(made.contains("cherry picked from"), words.contains(&"-x"));
        }
    }
    Ok(())
}

/// The other branch gave the folder another name, so the step stands in other places.
#[test]
fn a_step_in_a_renamed_folder_is_found() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let long = "a line\n".repeat(20);
    game.write("old/a", &long)?;
    game.save("Before")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("old/a", format!("theirs\n{long}"))?;
    game.write("old/b", "new\n")?;
    game.save("Step")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.git(&["mv", "old", "new"])?;
    game.write("new/a", format!("ours\n{long}"))?;
    game.save("Ours")?;
    game.git(&["switch", "--quiet", "other"])?;
    assert!(game.git(&["rebase", "main"]).is_err());
    game.write("new/a", format!("both\n{long}"))?;
    game.git(&["add", "--all"])?;
    assert_eq!(go_on(&game.open()?)?, WentOn::ToTheEnd(vec![]));
    assert_eq!(game.committed("new/b")?, "new");
    Ok(())
}

/// Git knows the solution from before, and puts it into the file or also into the index.
#[test]
fn a_conflict_that_git_solves_by_itself_goes_on() -> Answer {
    for puts_it_into_the_index in [false, true] {
        let app = App::new()?;
        app.settings(&format!(
            "[rerere]\n\tenabled = true\n\tautoUpdate = {puts_it_into_the_index}\n"
        ))?;
        let game = app.game()?;
        by_bea(&game, "Step")?;
        let before = game.git(&["rev-parse", "other"])?;
        game.git(&["switch", "--quiet", "other"])?;
        assert!(game.git(&["rebase", "main"]).is_err());
        game.write("src/main.rs", "both\n")?;
        game.git(&["add", "--all"])?;
        game.git(&["rebase", "--continue"])?;
        game.git(&["reset", "--quiet", "--hard", &before])?;
        assert!(game.git(&["rebase", "main"]).is_err());
        assert_eq!(game.read("src/main.rs")?, "both\n");
        let repository = game.open()?;
        let files = repository.state(&quiet())?.files.into_iter();
        let open = files.filter(|file| matches!(file.change, Change::Conflict(_)));
        let open: Vec<_> = open.map(|file| file.path).collect();
        assert_eq!(open.is_empty(), puts_it_into_the_index);
        let went_on = repository.go_on(&open, false, &quiet());
        assert_eq!(
            went_on.map_err(|error| told(&error))?,
            WentOn::ToTheEnd(vec![])
        );
        assert_eq!(made_two(&game)?, "Bea: Step");
    }
    Ok(())
}

/// One file of the step is gone, so the person hears which files would become the step.
#[test]
fn a_part_of_a_step_is_not_taken_for_all_of_it() -> Answer {
    for words in [&["rebase", "main"][..], &["rebase", "--apply", "main"]] {
        let app = App::new()?;
        let game = app.game()?;
        by_bea(&game, "Step")?;
        game.git(&["switch", "--quiet", "other"])?;
        assert!(game.git(words).is_err());
        game.write("src/main.rs", "both\n")?;
        game.git(&["add", "--all"])?;
        game.git(&["rm", "--quiet", "--force", "two"])?;
        let step = question(&game.open()?)?;
        let waiting: Vec<String> = step.waiting.iter().map(ToString::to_string).collect();
        assert_eq!(waiting, ["src/main.rs"], "{words:?}");
    }
    Ok(())
}

/// Git leaves out each line with this sign, and stops when no other one is there.
#[test]
fn a_joined_commit_keeps_a_message_with_the_sign_of_a_comment() -> Answer {
    for (list, message) in [
        (["pick", "fixup", "pick"], "#1 first"),
        (["pick", "fixup", "fixup"], "#1 first"),
        (["pick", "squash", "pick"], "#1 first\n\n#2 second"),
        (["pick", "reword", "reword"], "#2 second"),
        (["pick", "reword", "pick"], "#2 second"),
        (
            ["pick", "squash", "squash"],
            "#1 first\n\n#2 second\n\n#3 third",
        ),
    ] {
        for puts_it_away in [false, true] {
            let app = App::new()?;
            let game = app.game()?;
            game.git(&["switch", "--quiet", "--create", "other"])?;
            for (at, title) in ["#1 first", "#2 second", "#3 third"].iter().enumerate() {
                game.write(format!("file {at}"), "1\n")?;
                if at == 1 {
                    game.write("src/main.rs", "theirs\n")?;
                }
                game.git(&["add", "--all"])?;
                let words = [
                    "commit",
                    "--quiet",
                    "--cleanup=verbatim",
                    "--author=Bea <b@example.org>",
                ];
                game.git(&[&words[..], &["--message", title]].concat())?;
            }
            game.git(&["switch", "--quiet", "main"])?;
            game.write("src/main.rs", "ours\n")?;
            game.save("Ours")?;
            game.git(&["switch", "--quiet", "other"])?;
            let numbers = game.git(&["log", "--reverse", "--format=%H", "main..other"])?;
            let steps = list.iter().zip(numbers.lines());
            let steps: Vec<String> = steps.map(|(word, id)| format!("{word} {id}\n")).collect();
            game.write(".git/my-list", steps.concat())?;
            let editor = "sequence.editor=cp .git/my-list";
            let words = ["-c", editor, "rebase", "--interactive", "main"];
            assert!(game.git(&words).is_err());
            game.write("src/main.rs", "both\n")?;
            game.git(&["add", "--all"])?;
            let repository = game.open()?;
            let went_on = if puts_it_away {
                game.git(&["reset", "--quiet"])?;
                game.git(&["add", "--all"])?;
                let step = question(&repository)?;
                repository.go_on_after(&step, StepIs::Done, &quiet())
            } else {
                repository.go_on(&[], false, &quiet())
            };
            let shown = format!("{list:?} {puts_it_away}");
            let went_on = went_on.map_err(|error| format!("{shown}: {}", told(&error)))?;
            assert_eq!(went_on, WentOn::ToTheEnd(vec![]), "{shown}");
            let words = [
                "log",
                "-1",
                "--format=%an: %B",
                "--diff-filter=A",
                "--",
                "file 1",
            ];
            assert_eq!(game.git(&words)?, format!("Bea: {message}"), "{shown}");
            let last = game.git(&["log", "-1", "--format=%B"])?;
            assert_eq!(
                last,
                if ["pick", "reword"].contains(&list[2]) {
                    "#3 third"
                } else {
                    message
                },
                "{shown}"
            );
        }
    }
    Ok(())
}
