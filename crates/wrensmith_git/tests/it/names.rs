// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Names that look like something else (T-25, and the options and patterns of Git).

use proptest::prelude::*;
use wrensmith_git::{BranchName, Place, Problem, WithoutBranch};

use crate::support::{Answer, App, listed, new_commit, problem, quiet, time_is_over, told, whole};

/// Names of files that Git could take for an option, a pattern or two names.
fn odd_names() -> Vec<&'static str> {
    let mut names = vec![
        "--upload-pack=evil",
        "-rf",
        "[a]",
        "a b",
        "é 日本",
        "'quoted'",
        "$(evil)",
        "#x",
        "!x",
    ];
    if cfg!(unix) {
        names.extend([
            ":(glob)*",
            ":!all",
            "*",
            "?",
            "two\nlines",
            "\"double\"",
            "tab\there",
            "back\\slash",
            "a -> b",
            "ends ",
            "\u{1b}[31m",
        ]);
    }
    names
}

#[test]
fn a_file_with_any_name_is_only_a_file() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    for name in odd_names() {
        game.write(name, "one\n")?;
    }
    game.write("other", "one\n")?;
    let repository = game.open()?;
    let state = repository.state(&quiet())?;
    assert_eq!(
        state.files.len(),
        odd_names().len() + 1,
        "{:?}",
        listed(&state)
    );
    for name in odd_names() {
        let state = repository.state(&quiet())?;
        let changed = crate::support::file(&state, name)?;
        let looked = repository.changes(&changed, &quiet());
        assert!(
            looked.map_err(|error| told(&error))?.has_lines(),
            "{name:?}"
        );
        let new = new_commit("One", whole(&state, &[name])?);
        repository
            .commit(&new, &quiet())
            .map_err(|error| told(&error))?;
        let committed = game.git(&["show", "-z", "--format=", "--name-only"])?;
        assert_eq!(committed.trim_end_matches('\0'), name);
        assert!(!changed.path.to_string().contains(['\n', '\u{1b}']));
    }
    assert_eq!(listed(&repository.state(&quiet())?), ["other New"]);
    Ok(())
}

#[test]
fn a_branch_that_looks_like_an_option_is_none() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    // Git makes no such branch, and somebody else's program can.
    game.git(&["update-ref", "refs/heads/--orphan", "HEAD"])?;
    game.git(&["update-ref", "refs/heads/-x", "HEAD"])?;
    let repository = game.open()?;
    let branches = repository.branches(&quiet())?.here;
    assert_eq!(branches.len(), 3);
    for branch in branches.iter().filter(|branch| !branch.is_open) {
        let switched = repository.switch(
            &Place::Branch(branch.name.clone()),
            WithoutBranch::Refuse,
            &quiet(),
        );
        assert!(matches!(problem(switched)?, Problem::OddName));
        let deleted = repository.delete_branch(&branch.name, true, &quiet());
        assert!(matches!(problem(deleted)?, Problem::OddName));
        let pushed = repository.push_target(&branch.name, &quiet());
        assert!(matches!(problem(pushed)?, Problem::NoRemote));
    }
    assert_eq!(
        repository
            .state(&quiet())?
            .head
            .branch()
            .map(ToString::to_string)
            .as_deref(),
        Some("main")
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60, ..ProptestConfig::default() })]

    /// Our rules for a new branch are those of the real Git.
    #[test]
    fn a_name_for_a_branch_follows_git(
        name in prop_oneof![
            "[ab.@/{~^:?*\\[ \\\\-]{0,5}",
            "(a|b|\\.lock|/|HEAD|@|é|-){0,4}",
        ],
    ) {
        if time_is_over() {
            return Ok(());
        }
        let app = App::new()?;
        // Git reads a single `@` as `HEAD` here, and makes no branch with that name either.
        prop_assume!(name != "@");
        let ours = BranchName::new(&name).is_ok();
        let gits = app.git(&app.path(""), &["check-ref-format", "--branch", &name]).is_ok();
        prop_assert_eq!(ours, gits, "{:?}", name);
    }
}
