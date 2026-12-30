// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Large repositories (Q-4), and a list of 500 branches.

use std::fmt::Write as _;
use std::io::Write as _;
use std::time::{Duration, Instant};

use wrensmith_git::{Choice, ChosenLines, WithoutBranch};

use crate::changes::changes_of;
use crate::support::{Answer, App, new_commit, quiet, told, whole};
use crate::throwing::Everything;

fn measured<T>(report: &mut String, what: &str, act: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let done = act();
    let _always_works = writeln!(report, "{what}: {} ms", start.elapsed().as_millis());
    done
}

/// Shows the measurements of a run with `--no-capture`.
fn show(report: &str) -> std::io::Result<()> {
    std::io::stderr().write_all(report.as_bytes())
}

#[test]
fn five_hundred_branches_are_listed_in_a_moment() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.with_server()?;
    let id = |name: &str| game.git(&["rev-parse", name]);
    let start = id("HEAD")?;
    let mut updates = String::new();
    let tree = id("HEAD^{tree}")?;
    let mut last = start.clone();
    for number in 0..500 {
        if number % 10 == 0 {
            last = game.git(&[
                "commit-tree",
                &tree,
                "-p",
                &start,
                "-m",
                &format!("Work {number}"),
            ])?;
        }
        writeln!(updates, "create refs/heads/feature/{number} {last}")?;
        writeln!(
            updates,
            "create refs/remotes/origin/feature/{number} {start}"
        )?;
    }
    app.write("updates", updates)?;
    let shell = format!("update-ref --stdin < '{}'", app.path("updates").display());
    game.git(&["-c", &format!("alias.all=!git {shell}"), "all"])?;
    for number in 0..500 {
        let name = format!("feature/{number}");
        let section =
            format!("[branch \"{name}\"]\n\tremote = origin\n\tmerge = refs/heads/{name}\n");
        let config = game.folder.join(".git/config");
        let mut file = std::fs::OpenOptions::new().append(true).open(config)?;
        file.write_all(section.as_bytes())?;
    }
    let repository = game.open()?;
    let mut report = String::new();
    let branches = measured(&mut report, "500 branches", || {
        repository.branches(&quiet())
    });
    let branches = branches.map_err(|error| told(&error))?;
    assert_eq!(branches.here.len(), 501);
    assert_eq!(branches.on_servers.len(), 501);
    assert!(
        branches
            .here
            .is_sorted_by(|one, other| one.when >= other.when)
    );
    let ahead = branches.here.iter().filter(|branch| {
        let apart = branch.upstream.as_ref().and_then(|upstream| upstream.apart);
        apart.is_some_and(|apart| apart.ahead == 1)
    });
    assert_eq!(ahead.count(), 500);
    show(&report)?;
    let mut fastest = Duration::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        repository.branches(&quiet())?;
        fastest = fastest.min(start.elapsed());
    }
    // It takes a tenth of this. The computers of the checks are slow and busy.
    assert!(fastest < Duration::from_secs(3), "{fastest:?}");
    Ok(())
}

/// Measures 20,000 files. Run it with
/// `cargo nextest run --release -p wrensmith_git --run-ignored only --no-capture speed`.
#[test]
#[ignore = "it writes 20,000 files and measures only"]
fn a_large_project() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for number in 0..20_000 {
        game.write(
            format!("assets/{}/{number}.txt", number % 200),
            format!("{number}\n").repeat(20),
        )?;
    }
    game.save("Many")?;
    let repository = game.open()?;
    let mut report = String::new();
    measured(&mut report, "state, nothing changed", || {
        repository.state(&quiet())
    })?;
    for number in 0..200 {
        game.write(format!("assets/{number}/{number}.txt"), "changed\n")?;
    }
    for number in 0..5_000 {
        game.write(format!("new/{}/{number}.txt", number % 50), "new\n")?;
    }
    let state = measured(&mut report, "state, 200 changed and 5,000 new", || {
        repository.state(&quiet())
    })?;
    assert_eq!(state.files.len(), 5_200);
    let changes = measured(&mut report, "changes of one file", || {
        changes_of(&repository, "assets/7/7.txt")
    })?;
    let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
    lines.choose_part(0, true);
    let one = new_commit("Lines", vec![wrensmith_git::Choice::Lines(lines)]);
    measured(&mut report, "commit of one part", || {
        repository.commit(&one, &quiet())
    })?;
    let names: Vec<String> = state
        .files
        .iter()
        .map(|file| file.path.to_string())
        .collect();
    let names: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| *name != "assets/7/7.txt")
        .collect();
    let all = new_commit("All", whole(&state, &names)?);
    measured(&mut report, "commit of 5,199 files", || {
        repository.commit(&all, &quiet())
    })?;
    let asked = std::cell::Cell::new(Instant::now());
    let start = Instant::now();
    let goes_on = || {
        asked.set(Instant::now());
        start.elapsed() < Duration::from_millis(40)
    };
    let stopped = repository.state(&wrensmith_git::Watch::new(&|_| {}, &goes_on));
    writeln!(
        report,
        "stopping: {} ms after the wish ({})",
        asked.get().elapsed().as_millis(),
        stopped.is_err()
    )?;
    game.git(&["branch", "start", "HEAD~2"])?;
    let place = wrensmith_git::Place::Branch(wrensmith_git::BranchName::new("start")?);
    measured(&mut report, "switch with 5,200 files", || {
        repository.switch(&place, WithoutBranch::Refuse, &quiet())
    })?;
    show(&report)?;
    Ok(())
}

/// Measures throwing away and committing as many files as `WRENSMITH_FILES` says, or 20,000. Run it as the
/// one above.
#[test]
#[ignore = "it writes thousands of files and measures only"]
fn many_changed_files() -> Answer {
    let files: usize = match std::env::var("WRENSMITH_FILES") {
        Ok(files) => files.parse()?,
        Err(_) => 20_000,
    };
    let app = App::new()?;
    let game = app.game()?;
    // Git writes all files. A guard against malware can hold up each one that a new program writes.
    // https://git-scm.com/docs/git-fast-import
    let mut stream = String::new();
    for text in ["old", "newer", "newest"] {
        writeln!(stream, "commit refs/heads/{text}")?;
        writeln!(stream, "committer Ann <ann@example.org> 1700000000 +0000")?;
        writeln!(stream, "data 0")?;
        for number in 0..files {
            let path = format!("{}/{number}", number % 200);
            writeln!(
                stream,
                "M 100644 inline {path}\ndata <<END\n{text} {number}\nEND"
            )?;
        }
        writeln!(stream)?;
    }
    app.write("stream", stream)?;
    let shell = format!("fast-import --quiet < '{}'", app.path("stream").display());
    game.git(&["-c", &format!("alias.all=!git {shell}"), "all"])?;
    game.git(&["switch", "--quiet", "old"])?;
    let write = |text: &str| -> Answer {
        game.git(&["checkout", "--quiet", text, "--", "."])?;
        game.git(&["read-tree", "HEAD"])?;
        Ok(())
    };
    let repository = game.open()?;
    let mut report = String::new();
    write("newer")?;
    let state = measured(&mut report, "state", || repository.state(&quiet()))?;
    let all: Vec<Choice> = state
        .files
        .iter()
        .map(|file| Choice::Whole(file.path.clone()))
        .collect();
    let what = measured(&mut report, "question", || {
        repository.to_throw_away(all.clone(), false, &quiet())
    })?;
    assert_eq!(what.goes().len(), files);
    measured(&mut report, "throwing away", || {
        repository.throw_away(&what, &Everything, &quiet())
    })?;
    assert_eq!(repository.state(&quiet())?.files, []);
    write("newest")?;
    measured(&mut report, "commit", || {
        repository.commit(&new_commit("All", all), &quiet())
    })?;
    assert_eq!(repository.state(&quiet())?.files, []);
    show(&report)?;
    Ok(())
}
