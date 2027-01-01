// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A terminal takes a solved step away, right after the last look of the app and before Git goes on.

use wrensmith_git::{WentOn, WhyLeftOut};

use crate::steps::left_out;
use crate::support::{Answer, App, Game, file, quiet, told};

/// Puts a command between the app and `git rebase --continue`, once.
fn with_gap(does: &str) -> Result<App, Box<dyn std::error::Error>> {
    let mut app = App::new()?;
    app.between(&format!(
        "case \"$*\" in *\"rebase --continue\"*)\n\
         if [ -f \"$HOME/gap\" ]; then rm \"$HOME/gap\"; GIT_EDITOR=: \"$git\" {does} >/dev/null 2>&1; fi;;\n\
         esac"
    ))?;
    Ok(app)
}

/// Commits `One` to `Four`, of which `at` changes the same file as `main`, and moves them there with this list.
fn moves(game: &Game<'_>, at: usize, words: [&str; 4], options: &[&str]) -> Answer {
    game.git(&["switch", "--quiet", "--create", "other"])?;
    for (number, title) in ["One", "Two", "Three", "Four"].into_iter().enumerate() {
        game.write(format!("file {number}"), "1\n")?;
        if number == at {
            game.write("src/main.rs", "theirs\n")?;
        }
        game.save(title)?;
    }
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    game.git(&["switch", "--quiet", "other"])?;
    let commits = game.git(&["log", "-4", "--reverse", "--format=%H"])?;
    let list = words.iter().zip(commits.lines());
    let list: Vec<String> = list.map(|(word, id)| format!("{word} {id}\n")).collect();
    game.write(".git/our-list", list.concat())?;
    let mut order = vec!["-c", "sequence.editor=cp .git/our-list"];
    order.extend(["rebase", "--interactive"]);
    order.extend(options);
    order.push("main");
    assert!(game.git(&order).is_err());
    Ok(())
}

#[test]
fn a_solved_step_that_a_terminal_took_away_is_named() -> Answer {
    let picks = ["pick"; 4];
    let squash = ["pick", "squash", "pick", "pick"];
    let no_options: &[&str] = &[];
    for (at, words, options) in [
        (1, picks, no_options),
        (3, picks, no_options),
        (1, squash, no_options),
        // The app cannot make this commit as Git does, so it never makes it itself.
        (1, picks, &["--reset-author-date"]),
    ] {
        for does in ["reset --quiet --hard", "stash --quiet"] {
            let app = with_gap(does)?;
            let game = app.game()?;
            moves(&game, at, words, options)?;
            game.write("src/main.rs", "both\n")?;
            app.write("home/gap", "")?;
            let repository = game.open()?;
            let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
            let went_on = repository.go_on(&solved, false, &quiet());
            let what = format!("{at} {words:?} {options:?} {does}");
            assert!(!app.path("home/gap").exists(), "{what}");
            let title = ["One", "Two", "Three", "Four"][at];
            let went_on = went_on.map_err(|error| format!("{what}: {}", told(&error)))?;
            let expected = [(title.to_owned(), WhyLeftOut::Unknown)];
            assert_eq!(left_out(went_on)?, expected, "{what}");
        }
    }
    Ok(())
}

/// Nothing is lost here, so nothing is named, whatever kind of step it was.
#[test]
fn a_solved_step_that_git_ended_is_not_named() -> Answer {
    for does in ["status", "commit --quiet --no-edit"] {
        for words in [["pick"; 4], ["pick", "squash", "fixup", "pick"]] {
            let app = with_gap(does)?;
            let game = app.game()?;
            moves(&game, 1, words, &[])?;
            game.write("src/main.rs", "both\n")?;
            app.write("home/gap", "")?;
            let repository = game.open()?;
            let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
            let went_on = repository.go_on(&solved, false, &quiet());
            assert_eq!(
                went_on.map_err(|error| told(&error))?,
                WentOn::ToTheEnd(vec![]),
                "{does} {words:?}"
            );
            assert_eq!(game.committed("src/main.rs")?, "both");
        }
    }
    Ok(())
}

/// The rebase stops once more after the step is gone. The end still names it.
#[test]
fn a_step_that_is_gone_is_named_after_another_stop() -> Answer {
    for words in [["pick"; 4], ["pick", "squash", "pick", "pick"]] {
        let app = with_gap("reset --quiet --hard")?;
        let game = app.game()?;
        moves(&game, 1, words, &[])?;
        let list = game.read(".git/rebase-merge/git-rebase-todo")?;
        game.write("src/main.rs", "both\n")?;
        app.write("home/gap", "")?;
        let repository = game.open()?;
        let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
        // Somebody edits the list in a terminal.
        app.write("list", format!("break\n{list}"))?;
        let edits = format!("sequence.editor=cp '{}'", app.path("list").display());
        game.git(&["-c", &edits, "rebase", "--edit-todo"])?;
        let went_on = repository.go_on(&solved, false, &quiet());
        assert_eq!(went_on.map_err(|error| told(&error))?, WentOn::Waits);
        let went_on = repository.go_on(&[], false, &quiet());
        let named = left_out(went_on.map_err(|error| told(&error))?)?;
        assert_eq!(
            named,
            [("Two".to_owned(), WhyLeftOut::Unknown)],
            "{words:?}"
        );
    }
    Ok(())
}

/// A rebase with `--apply` has no list.
#[test]
fn a_solved_patch_that_a_terminal_took_away_is_named() -> Answer {
    let app = with_gap("reset --quiet --hard")?;
    let game = app.game()?;
    let list = moves(&game, 1, ["pick"; 4], &[]);
    list?;
    game.git(&["rebase", "--abort"])?;
    assert!(game.git(&["rebase", "--apply", "main"]).is_err());
    game.write("src/main.rs", "both\n")?;
    app.write("home/gap", "")?;
    let repository = game.open()?;
    let solved = [file(&repository.state(&quiet())?, "src/main.rs")?.path];
    match repository.go_on(&solved, false, &quiet()) {
        Ok(went_on) => {
            let expected = [("Two".to_owned(), WhyLeftOut::Unknown)];
            assert_eq!(left_out(went_on)?, expected);
        }
        // Git itself sees here that nothing is left, and stays in the step.
        Err(_) => assert!(repository.state(&quiet())?.going_on.is_some()),
    }
    Ok(())
}
