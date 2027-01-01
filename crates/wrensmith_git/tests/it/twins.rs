// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Commits of one second with one title and one author, as an AI tool makes them. One never stands for another.

use std::fs;

use wrensmith_git::{StepIs, WentOn};

use crate::picks::{go_on, question};
use crate::support::{Answer, App, Game, quiet, told};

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
