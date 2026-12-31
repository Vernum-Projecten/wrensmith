// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compares what we find with what the real Git finds, in many layouts that nobody would think of.

use std::cell::Cell;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use proptest::test_runner::{TestCaseError, TestRunner};
use wrensmith_project::trust::{GitPlace, GitTree, GitTrust, SettingKind, TrustFile};
use wrensmith_project::{Build, Folders};

use crate::{Outcome, link, time_is_over, write};

use super::place::{GAME, question};

/// Everywhere that a repository can stand, from the folder around the project `game`.
const PLACES: [&str; 12] = [
    "game/.git",
    "game",
    "game/repo",
    "game/ repo",
    "game/deep/repo",
    "game/a long name",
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

const TARGETS: [&str; 22] = [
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
    // Windows reads each of these in its own way. For the other systems they are ordinary names.
    "REPO",
    r"deep\repo",
    r"way\..\repo",
    "repo.",
    "repo ",
    "ALONGN~1",
    "repo::$INDEX_ALLOCATION",
    "C:repo",
    "/repo",
    r"\\?\{around}\game\repo",
];

const COMMON: [&str; 13] = [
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
    "way/../repo",
    "../repo.",
    r"..\repo",
];

const ENDS: [&str; 6] = ["\n", "\n", "", "\r\n", " \n", "\nmore\n"];

const CONFIGS: [&str; 28] = [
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
    "[include]\npath = MORE\n",
    "[include]\npath = more.\n",
    "[include]\npath = \"more \"\n",
    "[include]\npath = more::$DATA\n",
    "[include]\npath = far\\\\..\\\\more\n",
    "[core]\nhooksPath = hooks.\n",
    "[core]\nbare\n",
    "[core]\nbare = 0x0\n",
    "[core]\nbare = 1k\n",
    "[extensions]\nworktreeConfig\n",
    "[extensions]\nworktreeConfig = 0x0\n",
    // Git 2.52 and later read what stands behind the first word, and older ones all of it.
    "[core]\nhooksPath = :(optional)hooks\n",
    "[core]\nhooksPath = :(optional)nothing\n",
    "[core]\nhooksPath = ../hooks\n",
    "[core]\nhooksPath = way/../hooks\n",
    "[core]\nhooksPath = {around}/game/hooks\n",
    "[core]\nworktree = {around}/game\nhooksPath = hooks\n",
    "[include]\npath = :(optional)more\n",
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
        // Where `way/../more` leads after the link was followed.
        write(
            &game.join("deep/more"),
            "[alias]\nmoredeep = \"!more game/deep\"\n",
        )?;
        for folder in ["hooks", "game/hooks", "game/deep/hooks"] {
            write(
                &around.join(folder).join(folder.replace('/', "-")),
                "#!/bin/sh\n",
            )?;
        }
        let around_as_text = around.display().to_string();
        let full = |text: &str| {
            // Only a path in the long form of Windows needs `\\`.
            let around = if text.starts_with(r"\\?\") {
                around_as_text.clone()
            } else {
                around_as_text.replace('\\', "/")
            };
            text.replace("{around}", &around)
        };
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
            write(
                &place.join("hooks").join(format!("hook{name}")),
                "#!/bin/sh\n",
            )?;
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
                // Windows refuses a link to some of these names, and then there is no `.git`.
                drop(link(&game.join(full(target)), &game.join(".git")));
            } else {
                write(&game.join(".git"), &format!("{start}{}{end}", full(target)))?;
            }
        }
        Ok(())
    }
}

/// Asks the real Git, without the settings of this computer. Nothing comes back when it refuses.
fn git(
    folder: &Path,
    place: Option<&GitPlace>,
    arguments: &[&str],
) -> std::io::Result<Option<String>> {
    let output = run_git(folder, place, arguments, &[])?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(output.status.success().then_some(text))
}

/// Runs the real Git with these variables, and without the settings of this computer.
#[expect(clippy::disallowed_types, reason = "the test compares us with Git")]
pub(super) fn run_git(
    folder: &Path,
    place: Option<&GitPlace>,
    arguments: &[&str],
    variables: &[(&str, &OsStr)],
) -> std::io::Result<std::process::Output> {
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
    command
        .args(arguments)
        .current_dir(folder)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", none)
        .envs(variables.iter().copied())
        .output()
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
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = git(&game, None, &common)?.ok_or("no common folder")?;
    let places = Ours::new(&game, &real(&found)?, &real(&common)?)?;
    // Those are invented names, so the values may be shown here.
    let shown: Vec<_> = settings
        .iter()
        .map(|one| (one.file.raw(), one.key.raw(), one.value.raw()))
        .collect();
    let mut unnamed = Vec::new();
    for (file, value) in aliases(&game, &real(&found)?)? {
        if settings.iter().any(|one| *one.value.raw() == value) {
            continue;
        }
        if places.has(&file) {
            return Err(format!(
                "Git runs {value:?} of {}, and we show {shown:?}",
                file.display()
            )
            .into());
        }
        // The app says that a setting leads out, and asks again when the file changes.
        if !settings.iter().any(|one| one.kind == SettingKind::Outside) {
            return Err(format!("nothing leads to {} in {shown:?}", file.display()).into());
        }
        unnamed.push(file);
    }
    for hook in hooks(&game)? {
        let name = hook.file_name().ok_or("no name")?;
        let is_shown = |file: &Path| file.file_name() == Some(name);
        if places.has(&hook) {
            if !shown.iter().any(|(file, ..)| is_shown(file)) {
                return Err(format!("Git runs {}, and we show {shown:?}", hook.display()).into());
            }
        } else if !settings.iter().any(|one| one.kind == SettingKind::Outside) {
            return Err(format!("nothing leads to {} in {shown:?}", hook.display()).into());
        } else {
            unnamed.push(hook);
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
    for file in unnamed {
        let before = fs::read_to_string(&file)?;
        write(&file, &format!("{before}[alias]\nlater = \"!later\"\n"))?;
        if proof.still_holds().is_ok() {
            return Err(format!("nobody notices {}", file.display()).into());
        }
        write(&file, &before)?;
        proof.still_holds()?;
    }
    Ok(true)
}

/// The folders of which the app names every program: the one where Git found something, and the
/// repository itself.
struct Ours(Vec<PathBuf>);

impl Ours {
    fn new(game: &Path, found: &Path, common: &Path) -> std::io::Result<Self> {
        let mut folders = vec![game.canonicalize()?, found.to_owned(), common.to_owned()];
        // Git found it higher up. A repository without a working folder ends at itself.
        if game.join(".git").symlink_metadata().is_err() && found.ends_with(".git") {
            folders.extend(found.parent().map(Path::to_owned));
        }
        Ok(Self(folders))
    }

    fn has(&self, file: &Path) -> bool {
        self.0.iter().any(|folder| file.starts_with(folder))
    }
}

/// Asks Git for every alias and the real path of the file in which it stands.
fn aliases(
    game: &Path,
    found: &Path,
) -> Result<Vec<(PathBuf, String)>, Box<dyn std::error::Error>> {
    let question = [
        "config",
        "--includes",
        "--show-origin",
        "-z",
        "--get-regexp",
        "^alias",
    ];
    let top = git(game, None, &["rev-parse", "--show-toplevel"])?;
    let top = top.map(|top| PathBuf::from(top.trim_end_matches(['\r', '\n'])));
    let answer = git(game, None, &question)?.unwrap_or_default();
    let mut parts = answer.split_terminator('\0');
    let mut all = Vec::new();
    while let (Some(origin), Some(setting)) = (parts.next(), parts.next()) {
        let file = origin.strip_prefix("file:").ok_or("no file")?;
        let (_, value) = setting.split_once('\n').ok_or("no value")?;
        // Git names it from the folder where it works.
        let from = [top.as_deref(), Some(found), Some(game)];
        let mut files = from.into_iter().flatten().map(|from| from.join(file));
        let has = |file: &PathBuf| fs::read_to_string(file).is_ok_and(|text| text.contains(value));
        let file = files
            .find(has)
            .ok_or_else(|| format!("{file} is nowhere"))?;
        all.push((file.canonicalize()?, value.to_owned()));
    }
    Ok(all)
}

/// Asks Git for its folder for hooks, and lists the real path of each one.
fn hooks(game: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let question = ["rev-parse", "--path-format=absolute", "--git-path", "hooks"];
    let folder = git(game, None, &question)?.ok_or("no folder for hooks")?;
    let Ok(entries) = fs::read_dir(folder.trim_end_matches(['\r', '\n'])) else {
        return Ok(Vec::new());
    };
    let hooks = entries.map(|entry| entry?.path().canonicalize());
    Ok(hooks.collect::<Result<_, _>>()?)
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

type File = Option<(&'static str, &'static str, &'static str)>;

const fn named(target: &'static str) -> (&'static str, &'static str, &'static str) {
    ("gitdir: ", target, "\n")
}

fn with(repository: Repository, common: &'static str) -> Repository {
    Repository {
        common: Some((common, "\n")),
        ..repository
    }
}

fn config(repository: Repository, config: &'static str) -> Repository {
    Repository {
        config,
        ..repository
    }
}

/// Holds each layout against Git. In at least `known` of them we have to find what Git finds.
fn all_agree(layouts: impl IntoIterator<Item = (File, Vec<Repository>)>, known: usize) {
    let (mut wrong, mut unknown, mut same) = (Vec::new(), Vec::new(), 0);
    for (file, repositories) in layouts {
        let mut layout = Layout { file, repositories };
        for one in &mut layout.repositories {
            // The other half stands where `commondir` leads.
            if one.common.is_none_or(|(common, _)| common == ".") {
                one.folders = vec!["objects", "refs"];
            }
        }
        match compare(&layout) {
            Ok(true) => same += 1,
            Ok(false) => unknown.push(format!("{layout:?}")),
            Err(error) => wrong.push(format!("{error}\n  in {layout:?}")),
        }
    }
    // All of them at once, because some systems only run far away.
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    let unknown = unknown.join("\n\n");
    assert!(same >= known, "found {same}, and not these:\n{unknown}");
}

/// Each of these was once read in another way than Git does. Add the ones that the next test finds.
#[test]
fn we_find_the_repository_that_git_finds_in_known_layouts() {
    let bare = "[core]\nbare = true\n";
    let layouts = [
        // A second space belongs to the name of the folder.
        (
            Some(named(" repo")),
            vec![whole("game/repo"), whole("game/ repo")],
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
        (
            None,
            vec![config(
                whole("game/.git"),
                "[include]\npath = objects/../more\n",
            )],
        ),
        // The settings are a link, and name a file beside the repository of a worktree.
        (
            Some(named("../.git")),
            vec![
                Repository {
                    names_back: true,
                    through_a_link: true,
                    has_version: false,
                    ..config(whole(".git"), "[include]\npath = ../more\n")
                },
                Repository {
                    has_version: false,
                    through_a_link: true,
                    ..whole(".")
                },
            ],
        ),
        // The same without a link.
        (
            Some(named("../.git")),
            vec![
                Repository {
                    names_back: true,
                    ..config(whole(".git"), "[include]\npath = ../more\n")
                },
                whole("."),
            ],
        ),
        // Hooks in the project, behind a word that Git takes off.
        (
            None,
            vec![config(
                whole(".git"),
                "[core]\nhooksPath = ../hooks\n[core]\nhooksPath = hooks\n",
            )],
        ),
        // Without a working folder Git sees them from the repository.
        (
            None,
            vec![config(
                whole("game"),
                "[core]\nbare = true\nhooksPath = deep/hooks\n",
            )],
        ),
        // It stands higher up, and Git sees them from the folder where it runs.
        (
            None,
            vec![config(whole("."), "[core]\nhooksPath = hooks\n")],
        ),
        // The settings name another working folder.
        (
            None,
            vec![config(
                whole(".git"),
                "[core]\nworktree = ../game\nhooksPath = hooks\n",
            )],
        ),
    ];
    let known = layouts.len();
    all_agree(layouts, known);
}

/// With the wrong working folder, `git add -A` could note every file as deleted.
#[test]
fn a_switch_is_read_as_git_reads_it() {
    let mut layouts = Vec::new();
    for text in [
        "[core]\nbare\n",
        "[core]\nbare =\n",
        "[core]\nbare = YES\n",
        "[core]\nbare = Off\n",
        "[core]\nbare = 0x0\n",
        "[core]\nbare = 0x10\n",
        "[core]\nbare = 00\n",
        "[core]\nbare = -0\n",
        "[core]\nbare = 0k\n",
        "[core]\nbare = 1k\n",
        "[core]\nbare = -1\n",
        "[core]\nbare = no\n[core]\nbare\n",
        "[core]\nbare\nbare = no\n",
    ] {
        layouts.push((None, vec![config(whole(".git"), text)]));
        // The same switch counts here only when the first one is on.
        for switch in [
            "[extensions]\nworktreeConfig\n",
            "[extensions]\nworktreeConfig = 0x0\n",
            "[extensions]\nworktreeConfig = 2\n",
        ] {
            let repository = Repository {
                own: text,
                ..config(whole(".git"), switch)
            };
            layouts.push((None, vec![repository]));
        }
    }
    // The settings of the folder come last, so they count.
    let on = "[core]\nbare\n[extensions]\nworktreeConfig\n";
    for own in ["[core]\nbare = no\n", "[core]\nworktree = ../game\n"] {
        let repository = Repository {
            own,
            ..config(whole(".git"), on)
        };
        layouts.push((None, vec![repository]));
    }
    let known = layouts.len();
    all_agree(layouts, known);
}

/// Windows reads each of these names in its own way, and for the other systems they are ordinary ones.
/// Then we may say that we do not know, and never show something else than Git runs.
#[test]
fn a_name_with_more_than_one_meaning_never_leads_elsewhere() {
    let both = || vec![whole("game/repo"), whole("game/deep/repo")];
    let more = |text| vec![config(whole("game/.git"), text)];
    all_agree(
        [
            // macOS and Linux follow the link first, and Windows takes `..` out first.
            (Some(named("way/../repo")), both()),
            (Some(named(r"way\..\repo")), both()),
            (Some(named(r"deep\repo")), both()),
            (Some(named("REPO")), both()),
            (Some(named("repo.")), both()),
            (Some(named("repo ")), both()),
            (Some(named("repo::$INDEX_ALLOCATION")), both()),
            (Some(named("C:repo")), both()),
            (Some(named("/repo")), both()),
            (Some(named(r"\\?\{around}\game\repo")), both()),
            (Some(named("ALONGN~1")), vec![whole("game/a long name")]),
            (
                None,
                vec![config(whole("game"), "[include]\npath = way/../more\n")],
            ),
            (None, more("[include]\npath = MORE\n")),
            (None, more("[include]\npath = more.\n")),
            (None, more("[include]\npath = \"more \"\n")),
            (None, more("[include]\npath = more::$DATA\n")),
            (None, more("[include]\npath = objects\\\\..\\\\more\n")),
            (
                None,
                [vec![with(whole("game"), "way/../repo")], both()].concat(),
            ),
            (None, [vec![with(whole("game"), "repo.")], both()].concat()),
            // Git 2.52 and later take the word off, and Windows allows no folder with a `:`.
            (None, more("[core]\nhooksPath = :(optional)hooks\n")),
        ],
        0,
    );
}

/// Threat T-28: Git and we have to mean the same repository, or we say that we do not know.
///
/// A layout that found something once stands in the test with the known ones, which always runs whole.
#[test]
fn we_find_the_repository_that_git_finds() -> Outcome {
    let (same, tried) = (Cell::new(0_u32), Cell::new(0_u32));
    let start = Instant::now();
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
        if time_is_over() {
            return Ok(());
        }
        tried.set(tried.get() + 1);
        let is_same = compare(&layout).map_err(|error| TestCaseError::fail(error.to_string()))?;
        same.set(same.get() + u32::from(is_same));
        Ok(())
    })?;
    println!("{} layouts in {:?}", tried.get(), start.elapsed());
    // A test in which we never know anything would prove nothing.
    assert!(same.get() > 5, "{}", same.get());
    Ok(())
}
