// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A commit of the person while another one is copied or undone, and copying to a branch without commits.

use std::fs;
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use wrensmith_git::{GoingOn, Problem, Repository, WentOn};

use crate::picks::commit;
use crate::support::{
    Answer, App, Game, file, leave, new_commit, quiet, told, until_git_is_gone, whole,
};
use crate::throwing::Everything;

/// Copies or undoes `Step` with a conflict, and then the person begins a file of their own.
///
/// The conflict is put away, so that nothing of the step is left in the index.
fn away(game: &Game<'_>, undoes: bool) -> Result<GoingOn, Box<dyn std::error::Error>> {
    if undoes {
        game.write("src/main.rs", "theirs\n")?;
        game.save("Step")?;
        game.write("src/main.rs", "ours\n")?;
        game.save("Ours")?;
        assert!(game.git(&["revert", "--no-edit", "HEAD~1"]).is_err());
    } else {
        game.git(&["switch", "--quiet", "--create", "other"])?;
        game.write("src/main.rs", "theirs\n")?;
        game.save("Step")?;
        game.git(&["switch", "--quiet", "main"])?;
        game.write("src/main.rs", "ours\n")?;
        game.save("Ours")?;
        assert!(game.git(&["cherry-pick", "other"]).is_err());
    }
    game.git(&["checkout", "--quiet", "HEAD", "--", "src/main.rs"])?;
    game.write("mine", "mine\n")?;
    game.git(&["add", "mine"])?;
    Ok(if undoes {
        GoingOn::Revert
    } else {
        GoingOn::CherryPick
    })
}

/// Solves the step, and lets the app end it.
fn solve(game: &Game<'_>, repository: &Repository, undoes: bool) -> Answer {
    game.write("src/main.rs", "both\n")?;
    game.git(&["add", "src/main.rs"])?;
    let went_on = repository.go_on(&[], false, &quiet());
    assert_eq!(
        went_on.map_err(|error| told(&error))?,
        WentOn::ToTheEnd(vec![])
    );
    let title = if undoes { "Revert \"Step\"" } else { "Step" };
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, title);
    assert_eq!(repository.state(&quiet())?.going_on, None);
    Ok(())
}

#[test]
fn the_step_goes_on_after_a_commit_beside_it() -> Answer {
    for undoes in [false, true] {
        let app = App::new()?;
        let game = app.game()?;
        let goes_on = away(&game, undoes)?;
        let repository = game.open()?;
        commit(&repository, "Mine", &["mine"])?;
        assert_eq!(repository.state(&quiet())?.going_on, Some(goes_on));
        assert!(!game.folder.join(".git/wrensmith-picked").exists());
        solve(&game, &repository, undoes)?;
        assert_eq!(game.git(&["log", "-1", "--skip=1", "--format=%s"])?, "Mine");
    }
    Ok(())
}

/// Another Git holds the name of the step when the commit is there.
#[test]
fn a_commit_is_told_although_the_step_comes_back_later() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let goes_on = away(&game, false)?;
    game.hook("post-commit", "touch .git/CHERRY_PICK_HEAD.lock")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["mine"])?;
    let made = repository.commit(&new_commit("Mine", what), &quiet());
    let made = made.map_err(|error| told(&error))?;
    let left = made.left.ok_or("the step is not back")?;
    assert!(matches!(left.problem(), Problem::Locked), "{}", told(&left));
    assert_eq!(game.git(&["log", "-1", "--format=%s"])?, "Mine");
    fs::remove_file(game.folder.join(".git/CHERRY_PICK_HEAD.lock"))?;
    fs::remove_file(game.folder.join(".git/hooks/post-commit"))?;
    make_old(&game)?;
    // Without the hook it is another project to trust.
    let repository = game.open()?;
    assert_eq!(repository.state(&quiet())?.going_on, Some(goes_on));
    solve(&game, &repository, false)
}

/// A Git of another test can run, and then the app waits for a minute.
fn make_old(game: &Game<'_>) -> Answer {
    let note = game.folder.join(".git/wrensmith-picked");
    let note = fs::File::options().write(true).open(note)?;
    note.set_modified(SystemTime::now() - Duration::from_mins(2))?;
    Ok(())
}

/// It is the app, in a program of its own. Without the variable it does nothing.
#[test]
fn the_app_that_is_killed() -> Answer {
    let Some(computer) = std::env::var_os("WRENSMITH_BESIDE_ON") else {
        return Ok(());
    };
    let app = App::again(computer.into());
    let folder = app.path("game");
    let repository = Game { app: &app, folder }.open()?;
    let reached = app.path("reached");
    std::thread::spawn(move || {
        while !reached.exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        #[expect(
            clippy::exit,
            reason = "nothing may be cleaned up, and an abort leaves a report on macOS"
        )]
        std::process::exit(101)
    });
    commit(&repository, "Mine", &["mine"])
}

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "the test itself starts the app, to kill it"
)]
fn a_step_is_not_forgotten_when_the_app_is_killed_beside_it() -> Answer {
    for (undoes, hook) in [
        (false, "pre-commit"),
        (false, "post-commit"),
        (true, "pre-commit"),
        (true, "post-commit"),
    ] {
        let app = App::new()?;
        let game = app.game()?;
        let goes_on = away(&game, undoes)?;
        let reached = app.path("reached").display().to_string();
        let reached = reached.replace('\\', "/");
        game.hook(hook, &format!("touch '{reached}'; sleep 1"))?;
        // Opening it once asks for trust, and the app that is killed has the same one.
        drop(game.open()?);
        let mut child = std::process::Command::new(std::env::current_exe()?);
        child.args(["--exact", "beside::the_app_that_is_killed"]);
        child.stdout(Stdio::null()).stderr(Stdio::null());
        child.env("WRENSMITH_BESIDE_ON", app.path(""));
        assert!(!child.status()?.success());
        let what = format!("{undoes} {hook}");
        fs::remove_file(game.folder.join(".git/hooks").join(hook))?;
        let repository = game.open()?;
        // The hook sleeps on without the app, on the systems where nobody ends it.
        std::thread::sleep(Duration::from_millis(1500));
        until_git_is_gone(&repository)?;
        make_old(&game)?;
        assert_eq!(
            repository.state(&quiet())?.going_on,
            Some(goes_on),
            "{what}"
        );
        solve(&game, &repository, undoes)?;
    }
    Ok(())
}

/// The person ended the step in a terminal, so nothing comes back.
#[test]
fn a_note_of_a_step_that_is_over_goes_away() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    away(&game, false)?;
    let step = game.git(&["rev-parse", "CHERRY_PICK_HEAD"])?;
    game.git(&["cherry-pick", "--abort"])?;
    game.git(&["switch", "--quiet", "other"])?;
    assert!(game.git(&["rebase", "main"]).is_err());
    let note = ".git/wrensmith-picked";
    for text in [
        format!("CHERRY_PICK_HEAD {step} nothing\n"),
        "CHERRY".to_owned(),
    ] {
        game.write(note, text)?;
        let repository = game.open()?;
        let going_on = repository.state(&quiet())?.going_on;
        assert!(
            matches!(going_on, Some(GoingOn::Rebase { .. })),
            "{going_on:?}"
        );
        assert!(!game.folder.join(note).exists());
    }
    Ok(())
}

/// Copies commits to a branch that has none, where the first one has a conflict.
fn to_nothing(game: &Game<'_>, what: &str) -> Answer {
    for (title, name) in [("A", "a"), ("B", "a"), ("C", "b")] {
        game.write(name, format!("{title}\n"))?;
        game.save(title)?;
    }
    game.git(&["switch", "--quiet", "--orphan", "new"])?;
    assert!(game.git(&["cherry-pick", what]).is_err());
    Ok(())
}

#[test]
fn a_commit_is_copied_to_a_branch_without_commits() -> Answer {
    for (what, commits) in [("main~1", "B"), ("main~2..main", "C\nB")] {
        for does in ["goes on", "commits", "skips", "leaves"] {
            let about = format!("{what} {does}");
            let app = App::new()?;
            let game = app.game()?;
            to_nothing(&game, what)?;
            let repository = game.open()?;
            game.write("a", "both\n")?;
            let state = repository.state(&quiet()).map_err(|error| told(&error))?;
            let told = |error| format!("{about}: {}", told(&error));
            match does {
                "goes on" => {
                    let solved = [file(&state, "a")?.path];
                    let went_on = repository.go_on(&solved, false, &quiet()).map_err(told)?;
                    assert_eq!(went_on, WentOn::ToTheEnd(vec![]), "{about}");
                    assert_eq!(game.git(&["log", "--format=%s"])?, commits, "{about}");
                }
                "commits" => {
                    let new = new_commit("Mine", whole(&state, &["a"])?);
                    repository.commit(&new, &quiet()).map_err(told)?;
                    assert_eq!(game.git(&["log", "--format=%s"])?, "Mine", "{about}");
                }
                "skips" => match repository.skip(true, &Everything, &quiet()) {
                    // Git goes on with the next one only when there is a commit, and says so.
                    Err(error) if what.contains("..") => {
                        assert!(matches!(error.problem(), Problem::Other), "{about}");
                        assert!(repository.state(&quiet())?.going_on.is_some(), "{about}");
                    }
                    skipped => drop(skipped.map_err(told)?),
                },
                _ => {
                    leave(&repository, true, &Everything).map_err(told)?;
                    assert_eq!(repository.state(&quiet())?.going_on, None, "{about}");
                }
            }
        }
    }
    Ok(())
}

/// Git notes any number as the place where such a row began. It can be that of a commit of another branch.
/// <https://github.com/git/git/blob/v2.56.1/sequencer.c>
#[test]
fn leaving_never_goes_to_a_branch_where_the_row_did_not_begin() -> Answer {
    for is_first_done in [false, true] {
        let app = App::new()?;
        let game = app.game()?;
        to_nothing(&game, "main~2..main")?;
        let main = game.git(&["rev-parse", "main"])?;
        game.write(".git/sequencer/head", format!("{main}\n"))?;
        let repository = game.open()?;
        game.write("a", "both\n")?;
        let mut stays = "";
        if is_first_done {
            commit(&repository, "B", &["a"])?;
            stays = "B";
        }
        leave(&repository, true, &Everything).map_err(|error| told(&error))?;
        assert_eq!(repository.state(&quiet())?.going_on, None);
        // Git knows no commit of a branch that has none.
        let titles = game.git(&["log", "--format=%s", "new"]);
        assert_eq!(titles.unwrap_or_default(), stays);
    }
    Ok(())
}

/// Something commits right before each commit of the app.
#[test]
#[cfg(unix)]
fn a_program_that_never_stops_is_told() -> Answer {
    let mut app = App::new()?;
    app.between(
        "case \"$*\" in *\"commit --quiet --file=-\"*)\n\
         env -u GIT_INDEX_FILE GIT_REFLOG_ACTION=other \"$git\" commit --quiet --allow-empty -m Other \\\n\
         </dev/null >/dev/null 2>&1;;\n\
         esac",
    )?;
    let game = app.game()?;
    let repository = game.open()?;
    game.write("mine", "mine\n")?;
    let mut said = Vec::new();
    for _ in 0..3 {
        let what = whole(&repository.state(&quiet())?, &["mine"])?;
        said.push(crate::support::problem(
            repository.commit(&new_commit("Mine", what), &quiet()),
        )?);
    }
    assert!(
        matches!(
            said[..],
            [
                Problem::ChangedMeanwhile(_),
                Problem::ChangedMeanwhile(_),
                Problem::OthersKeepCommitting
            ]
        ),
        "{said:?}"
    );
    assert!(!game.git(&["log", "--format=%s"])?.contains("Mine"));
    Ok(())
}
