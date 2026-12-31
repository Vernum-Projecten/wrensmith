// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;
use std::time::Instant;

use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use proptest::test_runner::{TestCaseError, TestRunner};

use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::OwnFolders;

use crate::git::git;
use crate::support::{Answer, World, asked, has_time, quiet};

const FILES: [&str; 14] = [
    "a.log",
    "b.txt",
    "src/a.log",
    "src/b.txt",
    "src/deep/a.log",
    "src/deep/c.md",
    "logs/a.log",
    "logs/keep/b.txt",
    "build/x/y.txt",
    "src/build/z.txt",
    "with space.txt",
    "#odd",
    "!odd",
    "A.LOG",
];

const RULES: [&str; 34] = [
    "*.log",
    "!a.log",
    "/a.log",
    "logs/",
    "logs",
    "/logs/*",
    "!/logs/keep/",
    "**/a.log",
    "src/**",
    "!src/deep",
    "src/*/a.log",
    "build",
    "/build/",
    "build/**/y.txt",
    "*.txt",
    "!b.txt",
    "b.tx?",
    "[ab].txt",
    "[!a].txt",
    "\\#odd",
    "#odd",
    "\\!odd",
    "!odd",
    "with space.txt",
    "with space.txt  ",
    "with\\ space.txt",
    "a.log/",
    "deep",
    "/deep",
    "*",
    "!*/",
    "!*.md",
    "src/deep/",
    "[",
];

/// The same rules as Git: <https://git-scm.com/docs/gitignore>
#[test]
fn the_same_files_are_ignored_as_in_git() -> Answer {
    let rules = || proptest::collection::vec(select(&RULES[..]), 0..5);
    let layout = (
        rules(),
        rules(),
        rules(),
        rules(),
        rules(),
        subsequence(FILES.to_vec(), 1..14),
        any::<bool>(),
    );
    let mut runner = TestRunner::new(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|cases| cases.parse().ok())
            .unwrap_or(100),
        failure_persistence: None,
        max_shrink_iters: 300,
        ..ProptestConfig::default()
    });
    let start = Instant::now();
    runner.run(
        &layout,
        |(top, inner, deep, exclude, global, files, is_below)| {
            if !has_time(start) {
                return Ok(());
            }
            let compared = compare([&top, &inner, &deep, &exclude, &global], &files, is_below);
            compared.map_err(|error| TestCaseError::fail(error.to_string()))
        },
    )?;
    Ok(())
}

fn compare(rules: [&[&str]; 5], files: &[&str], is_below: bool) -> Answer {
    let world = World::new()?;
    // The project can also be a folder in the repository.
    let top = if is_below {
        world.around().to_owned()
    } else {
        world.game()
    };
    git(&top, &["init", "-q"])?;
    // On Linux Git makes a difference between `a` and `A`, and elsewhere it asks the disk.
    let game = world.game();
    let checkpoints = world.open()?;
    let nothing = checkpoints.record(asked("nothing"), &quiet())?.checkpoint;
    for name in files {
        world.write(name, "x")?;
    }
    let [first, inner, deep, exclude, global] = rules.map(|rules| rules.join("\n"));
    fs::write(top.join(".gitignore"), &first)?;
    world.write("src/.gitignore", &inner)?;
    world.write("src/deep/.gitignore", &deep)?;
    fs::create_dir_all(top.join(".git/info"))?;
    fs::write(top.join(".git/info/exclude"), &exclude)?;
    let ignore = world.path("global rules");
    fs::write(&ignore, &global)?;
    let ignore = ignore.display().to_string().replace('\\', "/");
    fs::write(
        world.path("git settings"),
        format!("[core]\nexcludesFile = \"{ignore}\"\n"),
    )?;
    let ours: BTreeSet<String> = world
        .open()?
        .changes_since(nothing.id, &quiet())?
        .added
        .iter()
        .map(|path| path.raw().to_string_lossy().replace('\\', "/"))
        .collect();
    let setting = format!("core.excludesFile={ignore}");
    let output = git(
        &game,
        &[
            "-c",
            &setting,
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
        ],
    )?;
    let text = String::from_utf8(output.stdout)?;
    let theirs: BTreeSet<String> = text
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    // Git goes into no ignored folder, and somebody who opens a project in one wants its files.
    let is_all_ignored = is_below
        && git(&top, &["-c", &setting, "check-ignore", "-q", "game"])?
            .status
            .success();
    if ours == theirs || is_all_ignored {
        return Ok(());
    }
    let only = |one: &BTreeSet<String>, other: &BTreeSet<String>| {
        one.difference(other).cloned().collect::<Vec<_>>()
    };
    let root = ProjectRoot::open(&game)?;
    let rules = OwnFolders::default().ignore_rules(&root);
    let error = format!(
        "only we: {:?}, only Git: {:?}, with {rules:?} for {root:?}",
        only(&ours, &theirs),
        only(&theirs, &ours)
    );
    Err(error.into())
}

/// A repository around the project can ignore the whole project, and then a checkpoint still has it.
#[test]
fn a_project_in_an_ignored_folder_is_recorded() -> Answer {
    let world = World::new()?;
    git(world.around(), &["init", "-q"])?;
    fs::write(world.around().join(".gitignore"), "/game/\n*.log\n")?;
    world.write("a.txt", "a")?;
    world.write("a.log", "a")?;
    let left_out = world.open()?.would_leave_out(&quiet())?;
    let left_out: Vec<String> = left_out.iter().map(|one| one.path.to_string()).collect();
    let root = ProjectRoot::open(world.game())?;
    let rules = OwnFolders::default().ignore_rules(&root);
    assert_eq!(left_out, ["a.log"], "{rules:?} for {root:?}");
    assert_eq!(world.record()?.files, 1);
    Ok(())
}
