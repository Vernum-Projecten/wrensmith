// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! States that Git is in now and then. The app always goes on with them or leaves them.

use std::fs;

use std::time::Duration;

use wrensmith_git::{BranchName, Change, GoingOn, Gone, Place, Problem, WentOn, WithoutBranch};

use crate::picks::three_to_pick;
use crate::support::{
    Answer, App, file, leave, listed, new_commit, problem, quiet, throw, told, whole,
};
use crate::throwing::Everything;

#[test]
fn a_merge_with_a_file_that_was_staged_and_changed_again_can_be_left() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("src/main.rs", "theirs\n")?;
    game.save("Theirs")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write("src/main.rs", "ours\n")?;
    game.save("Ours")?;
    assert!(game.git(&["merge", "other"]).is_err());
    game.write("new", "in the index\n")?;
    game.git(&["add", "new"])?;
    game.write("new", "on the disk\n")?;
    let repository = game.open()?;
    let left = problem(leave(&repository, false, &Everything))?;
    assert!(matches!(left, Problem::IndexHasMore(files) if files.len() == 1));
    assert_eq!(game.read("new")?, "on the disk\n");
    leave(&repository, true, &Everything).map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert_eq!((state.going_on, state.files), (None, Vec::new()));
    assert_eq!(game.read("src/main.rs")?, "ours\n");
    Ok(())
}

/// Somebody added the file in a terminal and forgot the marks. No list names a conflict then.
#[test]
fn marks_in_the_index_are_asked_about_before_going_on() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    game.git(&["add", "--all"])?;
    let repository = game.open()?;
    let asked = problem(repository.go_on(&[], false, &quiet()))?;
    assert!(matches!(asked, Problem::HasMarks(files) if files.len() == 1));
    let asked = problem(repository.commit(&new_commit("One", Vec::new()), &quiet()))?;
    assert!(matches!(asked, Problem::HasMarks(files) if files.len() == 1));
    let went_on = repository.go_on(&[], true, &quiet());
    assert_eq!(
        went_on.map_err(|error| told(&error))?,
        WentOn::ToTheEnd(vec![])
    );
    Ok(())
}

/// Somebody added the file with the marks, and solved it on the disk only. Git commits the index.
#[test]
fn marks_that_only_the_index_has_are_found() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    three_to_pick(&game)?;
    game.git(&["add", "src/main.rs"])?;
    game.write("src/main.rs", "solved\n")?;
    let repository = game.open()?;
    let asked = problem(repository.go_on(&[], false, &quiet()))?;
    assert!(matches!(asked, Problem::HasMarks(files) if files.len() == 1));
    let asked = problem(repository.commit(&new_commit("One", Vec::new()), &quiet()))?;
    assert!(matches!(asked, Problem::HasMarks(files) if files.len() == 1));
    let mut chosen = new_commit(
        "One",
        whole(&repository.state(&quiet())?, &["src/main.rs"])?,
    );
    chosen.index_can_go = true;
    repository.commit(&chosen, &quiet())?;
    assert_eq!(game.committed("src/main.rs")?, "solved");
    // The other way round nothing has to be asked: the marks are only on the disk.
    game.git(&["cherry-pick", "--quit"])?;
    game.git(&["reset", "--quiet", "--hard", "HEAD~1"])?;
    assert!(game.git(&["cherry-pick", "other~2"]).is_err());
    let marked = game.read("src/main.rs")?;
    game.write("src/main.rs", "solved\n")?;
    game.git(&["add", "src/main.rs"])?;
    game.write("src/main.rs", marked)?;
    repository.commit(&new_commit("One", Vec::new()), &quiet())?;
    assert_eq!(game.committed("src/main.rs")?, "solved");
    Ok(())
}

/// The stash changes a file that is deleted by now.
#[test]
fn a_stashed_change_of_a_deleted_file_can_be_thrown_away() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "stashed\n")?;
    game.git(&["stash", "--quiet"])?;
    fs::remove_file(game.folder.join("src/main.rs"))?;
    game.save("Deleted")?;
    assert!(game.git(&["stash", "pop"]).is_err());
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
    assert!(!game.folder.join("src/main.rs").exists());
    assert_eq!(repository.state(&quiet())?.files, []);
    Ok(())
}

/// A text about Git can have these lines, and the person says so.
#[test]
fn marks_that_are_meant_so_are_committed_after_a_yes() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let text = "How it looks:\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> other\n";
    game.write("guide.md", text)?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["guide.md"])?;
    let mut new = new_commit("A guide", what);
    let asked = problem(repository.commit(&new, &quiet()))?;
    assert!(matches!(asked, Problem::HasMarks(files) if files.len() == 1));
    new.marks_can_stay = true;
    repository.commit(&new, &quiet())?;
    assert_eq!(game.committed("guide.md")? + "\n", text);
    Ok(())
}

/// The person quits while Git writes the files of another branch.
#[test]
fn the_end_of_the_app_waits_for_a_switch() -> Answer {
    let app = App::new()?;
    let begun = app.path("begun");
    let place = begun.display().to_string().replace('\\', "/");
    app.settings(&format!(
        "[filter \"slow\"]\n\tclean = cat\n\tsmudge = \"touch '{place}'; sleep 1; cat\""
    ))?;
    let game = app.game()?;
    game.write(".gitattributes", "*.big filter=slow\n")?;
    for name in ["a", "m.big", "z"] {
        game.write(name, "old\n")?;
    }
    game.save("Old")?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    for name in ["a", "m.big", "z"] {
        game.write(name, "new\n")?;
    }
    game.save("New")?;
    drop(fs::remove_file(&begun));
    let program = app.program()?;
    let repository = program.repository(&app.trust(&game.folder)?)?;
    let main = Place::Branch(BranchName::new("main")?);
    let (soon, late, switched) = std::thread::scope(|scope| {
        let switch = scope.spawn(|| repository.switch(&main, WithoutBranch::Refuse, &quiet()));
        while !begun.exists() && !switch.is_finished() {
            std::thread::yield_now();
        }
        let soon = program.end(Duration::from_millis(1));
        (soon, program.end(Duration::from_mins(2)), switch.join())
    });
    assert_eq!((soon, late), (false, true));
    let switched = switched.map_err(|_panic| "the switch failed")?;
    switched.map_err(|error| told(&error))?;
    for name in ["a", "m.big", "z"] {
        assert_eq!(game.read(name)?, "old\n");
    }
    // Nothing new starts after that.
    assert!(matches!(
        problem(repository.state(&quiet()))?,
        Problem::Stopped
    ));
    let other = Place::Branch(BranchName::new("other")?);
    let switched = repository.switch(&other, WithoutBranch::Refuse, &quiet());
    assert!(matches!(problem(switched)?, Problem::Stopped));
    Ok(())
}

#[test]
fn a_conflict_of_a_stash_is_no_dead_end() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("src/main.rs", "stashed\n")?;
    game.git(&["stash", "--quiet"])?;
    game.write("src/main.rs", "committed\n")?;
    game.save("Committed")?;
    let start = game.git(&["rev-parse", "HEAD"])?;
    let conflict = || -> Answer {
        game.git(&["reset", "--quiet", "--hard", &start])?;
        assert!(game.git(&["stash", "pop"]).is_err());
        game.write("other", "x\n").map_err(Into::into)
    };
    let repository = game.open()?;
    let commit = |name: &str| -> Result<_, Box<dyn std::error::Error>> {
        let what = whole(&repository.state(&quiet())?, &[name])?;
        Ok(repository.commit(&new_commit(name, what), &quiet()))
    };
    // Another file can be committed, and the conflict stays as it is.
    conflict()?;
    commit("other")?.map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert!(matches!(
        file(&state, "src/main.rs")?.change,
        Change::Conflict(_)
    ));
    assert_eq!(game.committed("src/main.rs")?, "committed");
    // The file itself is not committed with the marks of Git in it.
    conflict()?;
    let marked = problem(commit("src/main.rs")?)?;
    assert!(matches!(marked, Problem::HasMarks(files) if files.len() == 1));
    game.write("src/main.rs", "both\n")?;
    commit("src/main.rs")?.map_err(|error| told(&error))?;
    assert_eq!(game.committed("src/main.rs")?, "both");
    // Or it is thrown away, and the stash is still there.
    conflict()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs"])?;
    throw(&repository, &what, false, &Everything).map_err(|error| told(&error))?;
    assert_eq!(game.read("src/main.rs")?, "committed\n");
    assert_eq!(listed(&repository.state(&quiet())?), ["other New"]);
    assert_eq!(game.git(&["stash", "list"])?.lines().count(), 1);
    Ok(())
}

#[test]
fn a_fetch_that_keeps_copies_keeps_them() -> Answer {
    let app = App::new()?;
    app.settings("[fetch]\n\tprune = true")?;
    let game = app.game()?;
    let server = game.with_server()?;
    game.git(&["push", "--quiet", "origin", "main:gone"])?;
    app.git(
        &server,
        &["branch", "--quiet", "--delete", "--force", "gone"],
    )?;
    let repository = game.open()?;
    repository.fetch(None, Gone::Keep, &quiet())?;
    assert_eq!(repository.branches(&quiet())?.on_servers.len(), 2);
    repository.fetch(None, Gone::Forget, &quiet())?;
    assert_eq!(repository.branches(&quiet())?.on_servers.len(), 1);
    Ok(())
}

#[test]
fn an_empty_line_beside_a_change_is_shown() -> Answer {
    let app = App::new()?;
    app.settings("[diff]\n\tsuppressBlankEmpty = true")?;
    let game = app.game()?;
    game.write("file", "a\n\nb\n")?;
    game.save("Before")?;
    game.write("file", "a\n\nc\n")?;
    let repository = game.open()?;
    assert!(crate::changes::changes_of(&repository, "file")?.has_lines());
    Ok(())
}

/// More files than a person would make by hand, as a build or a cache does it.
#[test]
fn a_file_behind_ten_thousand_others_is_seen() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write("cache", "a file here\n")?;
    game.save("A file")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write(".gitignore", "secret\n")?;
    for number in 0..10_050 {
        game.write(format!("cache/{number}"), "")?;
    }
    game.save("A folder")?;
    // The files of a folder are listed before those of the folders in it.
    game.write("cache/deep/secret", "mine")?;
    let repository = game.open()?;
    let other = Place::Branch(BranchName::new("other")?);
    let switched = repository.switch(&other, WithoutBranch::Refuse, &quiet());
    let Problem::WouldOverwrite(files) = problem(switched)? else {
        return Err("the secret is in the way".into());
    };
    assert_eq!(
        files.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["cache/deep/secret"]
    );
    Ok(())
}

#[test]
fn a_conflict_in_the_list_of_submodules_blocks_nothing() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let list = |name: &str| format!("[submodule \"{name}\"]\n\tpath = {name}\n\turl = ../{name}\n");
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write(".gitmodules", list("a"))?;
    game.save("A")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write(".gitmodules", list("b"))?;
    game.save("B")?;
    let before = game.open()?;
    assert!(game.git(&["merge", "other"]).is_err());
    // Neither asks again, nor stands still.
    let state = before.state(&quiet()).map_err(|error| told(&error))?;
    assert_eq!(state.going_on, Some(GoingOn::Merge));
    game.open()?.state(&quiet())?;
    game.write(".gitmodules", list("a") + &list("b"))?;
    let what = whole(&before.state(&quiet())?, &[".gitmodules"])?;
    let committed = before.commit(&new_commit("Both", what), &quiet());
    committed.map_err(|error| told(&error))?;
    Ok(())
}

/// Somebody added the list with the marks still in it, so no version of a side is there any more.
#[test]
fn a_list_of_submodules_with_marks_in_the_index_can_be_left() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let list = |name: &str| format!("[submodule \"{name}\"]\n\tpath = {name}\n\turl = ../{name}\n");
    game.git(&["switch", "--quiet", "--create", "other"])?;
    game.write(".gitmodules", list("a"))?;
    game.save("A")?;
    game.git(&["switch", "--quiet", "main"])?;
    game.write(".gitmodules", list("b"))?;
    game.save("B")?;
    assert!(game.git(&["merge", "other"]).is_err());
    game.git(&["add", ".gitmodules"])?;
    let repository = game.open()?;
    leave(&repository, false, &Everything).map_err(|error| told(&error))?;
    assert_eq!(repository.state(&quiet())?.going_on, None);
    assert_eq!(game.read(".gitmodules")?, list("b"));
    // One that nobody can read has a problem of its own.
    game.write(".gitmodules", "[submodule\n")?;
    game.git(&["add", ".gitmodules"])?;
    game.write(".gitmodules", list("b"))?;
    game.write("other", "x\n")?;
    let what = whole(&repository.state(&quiet())?, &["other"])?;
    let made = problem(repository.commit(&new_commit("Other", what), &quiet()))?;
    assert!(matches!(made, Problem::OddModules), "{made:?}");
    Ok(())
}
