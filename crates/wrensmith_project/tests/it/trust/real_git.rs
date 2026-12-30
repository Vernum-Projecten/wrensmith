// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compares what we find with what the real Git finds, in many layouts that nobody would think of.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use proptest::test_runner::{TestCaseError, TestRunner};
use wrensmith_project::trust::{GitPlace, GitTree, GitTrust, SettingKind, TrustFile};
use wrensmith_project::{Build, Folders};

use crate::{Outcome, link, write};

use super::place::{GAME, question};

/// Everywhere that a repository can stand, from the folder around the project `game`.
const PLACES: [&str; 11] = [
    "game/.git",
    "game",
    "game/repo",
    "game/ repo",
    "game/deep/repo",
    "game/.git/worktrees/x",
    ".git",
    ".",
    "main/.git",
    "main/.git/worktrees/x",
    "main/.git/modules/x",
];

/// What can stand in `HEAD`. Git takes the first three.
const HEADS: [&str; 7] = [
    "ref: refs/heads/main\n",
    "ref:  refs/heads/main",
    "0123456789012345678901234567890123456789\n",
    "ref: other/main\n",
    "0123\n",
    "",
    " ref: refs/heads/main\n",
];

/// Stands for a link in place of a file with a name in it.
const LINK: &str = "link";

const STARTS: [&str; 7] = [
    LINK,
    "gitdir: ",
    "gitdir: ",
    "gitdir:  ",
    "gitdir:",
    "Gitdir: ",
    "\u{feff}gitdir: ",
];

const TARGETS: [&str; 12] = [
    "repo",
    " repo",
    "./repo",
    "repo/",
    "deep/repo",
    "way/../repo",
    "../.git",
    "../main/.git",
    "../main/.git/worktrees/x",
    "../main/.git/modules/x",
    "{around}/game/repo",
    "",
];

const COMMON: [&str; 10] = [
    "../..",
    "../..",
    "..",
    ".",
    "",
    " ../..",
    "../repo",
    "../main/.git",
    "repo",
    "{around}/main/.git",
];

const ENDS: [&str; 6] = ["\n", "\n", "", "\r\n", " \n", "\nmore\n"];

const CONFIGS: [&str; 10] = [
    "",
    "",
    "[core]\nbare = true\n",
    "[core]\nbare = false\n[core]\nworktree = ../\n",
    "[include]\npath = more\n",
    "[include]\npath = way/../more\n",
    "[include]\npath = ../more\n",
    "[extensions]\nworktreeConfig = true\n",
    "[core]\nworktree = {around}/game\n",
    "[core]\nhooksPath = hooks\n",
];

#[derive(Clone, Debug)]
struct Repository {
    place: &'static str,
    head: &'static str,
    /// The folders in it. Git wants both.
    folders: Vec<&'static str>,
    config: &'static str,
    /// What `config.worktree` says.
    own: &'static str,
    /// Git passes over some settings without it.
    has_version: bool,
    common: Option<(&'static str, &'static str)>,
    /// The file with which a worktree names its folder.
    names_back: bool,
    /// Whether the settings stand in another folder, and a link leads to them.
    through_a_link: bool,
}

#[derive(Clone, Debug)]
struct Layout {
    /// The file `.git` in the project, when it is one.
    file: Option<(&'static str, &'static str, &'static str)>,
    repositories: Vec<Repository>,
}

fn repository(place: &'static str) -> impl Strategy<Value = Repository> {
    let folders = prop_oneof![
        4 => Just(vec!["objects", "refs"]),
        1 => subsequence(vec!["objects", "refs"], 0..=2),
    ];
    let head = prop_oneof![4 => Just(HEADS[0]), 2 => select(&HEADS[..])];
    let is_part = place.ends_with("/x");
    let common = prop_oneof![
        3 => Just(is_part.then_some(("../..", "\n"))),
        1 => proptest::option::of((select(&COMMON[..]), select(&ENDS[..]))),
    ];
    (
        head,
        folders,
        select(&CONFIGS[..]),
        common,
        any::<(bool, bool)>(),
        0..5,
        select(&CONFIGS[..]),
    )
        .prop_map(
            move |(head, folders, config, common, (names_back, has_version), link, own)| {
                Repository {
                    place,
                    head,
                    folders,
                    config,
                    own,
                    has_version,
                    common,
                    names_back,
                    through_a_link: link == 0,
                }
            },
        )
}

fn layout() -> impl Strategy<Value = Layout> {
    let file = (select(&STARTS[..]), select(&TARGETS[..]), select(&ENDS[..]));
    let repositories = subsequence(PLACES.to_vec(), 1..6)
        .prop_flat_map(|places| places.into_iter().map(repository).collect::<Vec<_>>());
    (proptest::option::of(file), repositories)
        .prop_map(|(file, repositories)| Layout { file, repositories })
}

impl Layout {
    fn write(&self, around: &Path) -> Outcome {
        let game = around.join("game");
        write(&game.join("Cargo.toml"), GAME)?;
        // The way of a link goes up from another folder than its name says.
        fs::create_dir_all(game.join("deep/in"))?;
        link(&game.join("deep/in"), &game.join("way"))?;
        let full =
            |text: &str| text.replace("{around}", &around.display().to_string().replace('\\', "/"));
        for one in &self.repositories {
            if self.file.is_some() && one.place.starts_with("game/.git") {
                continue;
            }
            let place = around.join(one.place);
            for folder in &one.folders {
                fs::create_dir_all(place.join(folder))?;
            }
            write(&place.join("HEAD"), one.head)?;
            let name = one.place.replace(['/', '.', ' '], "-");
            let marked =
                |what: &str| format!("[alias]\n{what}{name} = \"!{what} {}\"\n", one.place);
            let config = marked("config") + &full(one.config);
            let version = "[core]\nrepositoryformatversion = 0\n";
            let config = config + if one.has_version { version } else { "" };
            if one.through_a_link {
                write(&place.join("far/config"), &config)?;
                write(&place.join("far/more"), &marked("far"))?;
                link(&place.join("far/config"), &place.join("config"))?;
            } else {
                write(&place.join("config"), &config)?;
            }
            write(
                &place.join("config.worktree"),
                &(marked("own") + &full(one.own)),
            )?;
            write(&place.join("more"), &marked("more"))?;
            if let Some((common, end)) = one.common {
                write(&place.join("commondir"), &(full(common) + end))?;
            }
            if one.names_back {
                let back = format!("{}\n", game.join(".git").display());
                write(&place.join("gitdir"), &back)?;
            }
        }
        if let Some((start, target, end)) = self.file {
            if start == LINK {
                link(&game.join(full(target)), &game.join(".git"))?;
            } else {
                write(&game.join(".git"), &format!("{start}{}{end}", full(target)))?;
            }
        }
        Ok(())
    }
}

/// Asks the real Git, without the settings of this computer. Nothing comes back when it refuses.
#[expect(clippy::disallowed_types, reason = "the test compares us with Git")]
fn git(
    folder: &Path,
    place: Option<&GitPlace>,
    arguments: &[&str],
) -> std::io::Result<Option<String>> {
    let mut command = std::process::Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let none = if cfg!(windows) { "NUL" } else { "/dev/null" };
    // What the app sets when it starts Git.
    if let Some(place) = place {
        command.env("GIT_DIR", place.folder());
        match place.tree() {
            GitTree::At(tree) => drop(command.env("GIT_WORK_TREE", tree)),
            GitTree::InItsSettings => {}
            GitTree::None => drop(command.env("GIT_IMPLICIT_WORK_TREE", "0")),
        }
    }
    let output = command
        .args(arguments)
        .current_dir(folder)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", none)
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(output.status.success().then_some(text))
}

/// Says what is wrong, or whether both found the same repository.
fn compare(layout: &Layout) -> Result<bool, Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let around: PathBuf = wrensmith_project::readable(&around.path().canonicalize()?).into();
    layout.write(&around)?;
    let game = around.join("game");
    let Some(found) = git(&game, None, &["rev-parse", "--absolute-git-dir"])? else {
        return Ok(false);
    };
    let real = |path: &str| Path::new(path.trim_end_matches(['\r', '\n'])).canonicalize();
    let question = question(&game)?;
    let settings = &question.git_settings;
    if settings
        .iter()
        .any(|one| one.kind == SettingKind::Unreadable)
    {
        return Ok(false);
    }
    let names = git(
        &game,
        None,
        &["config", "--includes", "--get-regexp", "^alias"],
    )?;
    for line in names.unwrap_or_default().lines() {
        let (_, value) = line.split_once(' ').ok_or("no value")?;
        // A file outside the project is compared and not shown, and the setting that names it is.
        let is_included = value.starts_with("!more ") && !value.starts_with("!more game");
        if is_included && real(&found)?.starts_with(game.canonicalize()?) {
            continue;
        }
        if !settings.iter().any(|one| one.value == value) {
            return Err(
                format!("Git runs {value:?} in {found:?}, and we show {settings:?}").into(),
            );
        }
    }
    let folders = Folders::inside(&around.join("app"), Build::Release);
    let granted = TrustFile::new(&folders).user_trusts(&question)?;
    let GitTrust::Trusted(proof) = granted.git else {
        return Err(format!("{:?} for {found:?}", granted.git).into());
    };
    let place = proof
        .place()?
        .ok_or(format!("nothing, and Git {found:?}"))?;
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = git(&game, None, &common)?.ok_or("no common folder")?;
    if place.folder().canonicalize()? != real(&found)?
        || place.common().canonicalize()? != real(&common)?
    {
        return Err(format!("{place:?}, and Git {found:?} with {common:?}").into());
    }
    // Git works in the same way when the app tells it the folders.
    for question in [
        ["rev-parse", "--absolute-git-dir"],
        ["rev-parse", "--is-bare-repository"],
        ["rev-parse", "--show-toplevel"],
        ["config", "--list"],
    ] {
        let (alone, told) = (
            git(&game, None, &question)?,
            git(&game, Some(&place), &question)?,
        );
        // On Windows Git shows a folder as it was given, and otherwise with `/`.
        let plain = |text: &Option<String>| text.as_ref().map(|text| text.replace('\\', "/"));
        if plain(&alone) != plain(&told) {
            return Err(format!("{question:?}: {alone:?}, and with {place:?} {told:?}").into());
        }
    }
    Ok(true)
}

/// Returns a repository that Git takes.
const fn whole(place: &'static str) -> Repository {
    Repository {
        place,
        head: HEADS[0],
        folders: Vec::new(),
        config: "",
        own: "",
        has_version: true,
        common: None,
        names_back: false,
        through_a_link: false,
    }
}

/// Each of these was once read in another way than Git does. Add the ones that the next test finds.
#[test]
fn we_find_the_repository_that_git_finds_in_known_layouts() -> Outcome {
    let named = |target, end| Some(("gitdir: ", target, end));
    let with = |repository: Repository, common| Repository {
        common: Some((common, "\n")),
        ..repository
    };
    let config = |repository: Repository, config| Repository {
        config,
        ..repository
    };
    let bare = "[core]\nbare = true\n";
    for (file, repositories) in [
        // A second space belongs to the name of the folder.
        (
            named(" repo", "\n"),
            vec![whole("game/repo"), whole("game/ repo")],
        ),
        (
            named("way/../repo", "\n"),
            vec![whole("game/repo"), whole("game/deep/repo")],
        ),
        (Some((LINK, "repo", "")), vec![whole("game/repo")]),
        // What looks like the inside of `.git`, with its other half elsewhere.
        (None, vec![with(whole("game"), "repo"), whole("game/repo")]),
        (None, vec![whole(".")]),
        // Git passes over this one and looks further up.
        (
            None,
            vec![
                Repository {
                    head: "",
                    ..whole("game/.git")
                },
                whole(".git"),
            ],
        ),
        (None, vec![config(with(whole(".git"), "."), bare)]),
        (None, vec![config(whole(".git"), bare)]),
        (
            None,
            vec![Repository {
                has_version: false,
                ..config(whole(".git"), bare)
            }],
        ),
        (
            None,
            vec![Repository {
                through_a_link: true,
                ..config(whole("game/.git"), "[include]\npath = more\n")
            }],
        ),
    ] {
        let mut layout = Layout { file, repositories };
        for one in &mut layout.repositories {
            // The other half stands where `commondir` leads.
            if one.common.is_none_or(|(common, _)| common == ".") {
                one.folders = vec!["objects", "refs"];
            }
        }
        let is_same = compare(&layout).map_err(|error| format!("{layout:?}: {error}"))?;
        assert!(is_same, "{layout:?}");
    }
    Ok(())
}

/// Threat T-28: Git and we have to mean the same repository, or we say that we do not know.
#[test]
fn we_find_the_repository_that_git_finds() -> Outcome {
    let same = Cell::new(0_u32);
    let mut runner = TestRunner::new(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|cases| cases.parse().ok())
            .unwrap_or(200),
        failure_persistence: None,
        max_shrink_iters: 400,
        ..ProptestConfig::default()
    });
    runner.run(&layout(), |layout| {
        let is_same = compare(&layout).map_err(|error| TestCaseError::fail(error.to_string()))?;
        same.set(same.get() + u32::from(is_same));
        Ok(())
    })?;
    // A test in which we never know anything would prove nothing.
    assert!(same.get() > 5, "{}", same.get());
    Ok(())
}
