// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Holds what we say about a repository of somebody else against the real Git.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    CannotTrust, GitRefuses, GitTrust, OwnFolders, TrustEnded, TrustFile, TrustQuestion,
};
use wrensmith_project::{Build, Folders, Surroundings, System, readable};

use super::place::GAME;
use super::real_git::run_git;
use crate::{Outcome, link, write};

/// Each kind of repository, with the folder of the project and the one that Git names.
const KINDS: [(&str, &str, &str); 7] = [
    ("a folder", "plain", "plain"),
    ("a folder below", "plain/deep", "plain"),
    ("a file", "linked", "linked"),
    ("the home folder", "home", "home"),
    ("a bare one", "bare.git", "bare.git"),
    ("the inside", "plain/.git", "plain/.git"),
    (
        "a worktree",
        "plain/.git/worktrees/linked",
        "plain/.git/worktrees/linked",
    ),
];

struct World {
    _folder: tempfile::TempDir,
    around: PathBuf,
}

impl World {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let around: PathBuf = readable(&folder.path().canonicalize()?).into();
        let plain = around.join("plain");
        write(&plain.join("Cargo.toml"), GAME)?;
        write(&plain.join("deep/Cargo.toml"), GAME)?;
        write(&around.join("home/none"), "")?;
        for arguments in [
            &["init", "-q", "plain"][..],
            &["init", "-q", "home"],
            &["init", "-q", "--bare", "bare.git"],
            &[
                "-C",
                "plain",
                "-c",
                "user.name=A",
                "-c",
                "user.email=a@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "start",
            ],
            &["-C", "plain", "worktree", "add", "-q", "../linked"],
        ] {
            let output = run_git(&around, None, arguments, &[])?;
            if !output.status.success() {
                return Err(format!("{arguments:?}: {output:?}").into());
            }
        }
        Ok(Self {
            _folder: folder,
            around,
        })
    }

    fn settings(&self) -> PathBuf {
        self.around.join("home/settings of git")
    }

    fn own(&self, is_ours: bool) -> Result<OwnFolders, Box<dyn std::error::Error>> {
        let folders = Folders::find(
            Build::Release,
            &Surroundings {
                system: System::current(),
                home: Some(self.around.join("home")),
                temporary: self.around.clone(),
                variables: std::collections::BTreeMap::new(),
            },
        )?;
        let own = OwnFolders::of(&folders, None).with_settings_of_git(vec![self.settings()]);
        Ok(if is_ours { own } else { own.owning_nothing() })
    }

    /// Says what Git answers: nothing when it works, or its message.
    fn git(&self, project: &Path, is_ours: bool) -> std::io::Result<Option<String>> {
        let (settings, home) = (self.settings(), self.around.join("home"));
        let different = if is_ours { "0" } else { "1" };
        let output = run_git(
            project,
            None,
            &["rev-parse", "--git-dir"],
            &[
                ("GIT_CONFIG_GLOBAL", settings.as_os_str()),
                ("HOME", home.as_os_str()),
                ("GIT_TEST_ASSUME_DIFFERENT_OWNER", OsStr::new(different)),
            ],
        )?;
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        Ok((!output.status.success()).then_some(said))
    }
}

/// Threat T-30: Git and we have to refuse the same repositories, with every list of the user.
#[test]
fn we_refuse_what_git_refuses() -> Outcome {
    let world = World::new()?;
    write(&world.around.join("home/more"), "[safe]\ndirectory = *\n")?;
    let one = |value: &str| format!("[safe]\ndirectory = {value}\n");
    let lists = [
        String::new(),
        one("*"),
        one("{named}"),
        one("{named}/"),
        one("{named}/."),
        one("{named}/*"),
        one("{around}/*"),
        one("{around}/"),
        one("{around}/pla*"),
        one("{around}/plain*"),
        one("{around}/nothing/*"),
        one("{around}/home/../plain"),
        one("/*"),
        one("."),
        one("plain"),
        one("~/../plain"),
        one("~/../*"),
        one("~"),
        one("~/"),
        one("\"\""),
        one("%(prefix)/{named}"),
        one(":(optional){named}"),
        one(":(optional){around}/nothing"),
        "[safe]\ndirectory = *\ndirectory =\n".into(),
        "[safe]\ndirectory = *\ndirectory\n".into(),
        "[safe]\ndirectory\ndirectory = *\n".into(),
        "[safe]\ndirectory =\ndirectory = {named}\n".into(),
        "[SAFE]\nDirectory = *\n".into(),
        "[safe \"x\"]\ndirectory = *\n".into(),
        "[include]\npath = more\n".into(),
        "[include]\npath = ~/more\n".into(),
        "[include]\npath = more\n[safe]\ndirectory =\n".into(),
        "[safe]\ndirectory =\n[include]\npath = more\n".into(),
        "[include]\npath = nothing\n".into(),
        "[include \"x\"]\npath = more\n".into(),
        "[includeIf \"gitdir:/**\"]\npath = more\n".into(),
        "[safe]\nbareRepository = explicit\n".into(),
        "[safe]\nbareRepository = all\n".into(),
        "[safe]\nbareRepository = explicit\nbareRepository = all\n".into(),
        "[safe]\nbareRepository = all\nbareRepository = explicit\n".into(),
        "[safe]\nbareRepository = explicit\ndirectory = *\n".into(),
        "[safe]\nbareRepository = strange\nbareRepository = all\n".into(),
        "[safe]\ndirectory = *\n[broken\n".into(),
    ];
    let (mut wrong, mut refused, mut works) = (Vec::new(), 0, 0);
    for (kind, project, named) in KINDS {
        let project = world.around.join(project);
        let text = |path: &Path| path.display().to_string().replace('\\', "/");
        let named = text(&world.around.join(named));
        for list in &lists {
            let list = list
                .replace("{named}", &named)
                .replace("{around}", &text(&world.around));
            write(&world.settings(), &list)?;
            let other_settings = list.contains("bareRepository") || list.contains("more");
            for is_ours in [true, false] {
                // `safe.directory` has nothing to say about our own folders.
                if is_ours && !other_settings && !list.is_empty() {
                    continue;
                }
                let git = world.git(&project, is_ours)?;
                let question = TrustQuestion::about(&look_at(&project)?, &world.own(is_ours)?);
                let ours = &question.git_refuses;
                // Git reads the settings for more than this, and ends when they are broken.
                let is_broken = list.contains("[broken") || list.contains("strange");
                let is_same = match (&git, ours) {
                    (None, None) => true,
                    (Some(said), Some(GitRefuses::AnotherOwner(_))) => {
                        said.contains("dubious ownership") || is_broken
                    }
                    (Some(said), Some(GitRefuses::BareRepository)) => {
                        said.contains("safe.bareRepository") || is_broken
                    }
                    (Some(_), None) => is_broken && is_ours,
                    (None, Some(_)) => false,
                };
                if is_same {
                    works += usize::from(git.is_none());
                    refused += usize::from(git.is_some());
                } else {
                    wrong.push(format!(
                        "{kind}, ours: {is_ours}, with {list:?}\n  Git: {git:?}\n  we: {ours:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(works > 100 && refused > 100, "{works} and {refused}");
    Ok(())
}

#[test]
fn a_repository_of_somebody_else_gives_no_proof_for_git() -> Outcome {
    let world = World::new()?;
    let file = TrustFile::new(&Folders::inside(&world.around.join("app"), Build::Release));
    let project = world.around.join("plain/deep");
    let look = look_at(&project)?;
    let question = TrustQuestion::about(&look, &world.own(false)?);
    let granted = file.user_trusts(&question)?;
    let GitTrust::Refused(GitRefuses::AnotherOwner(stranger)) = &granted.git else {
        return Err(format!("{:?}", granted.git).into());
    };
    assert_eq!(*stranger.path.raw(), world.around.join("plain"));
    let asked = file.user_trusts_git(&granted.project, &question);
    assert_eq!(asked.err(), Some(CannotTrust::GitRefuses));
    // The rest of the project works.
    granted.project.still_holds()?;

    // The user runs the command that the app shows, and then only the question about Git is left.
    let command = stranger.command().ok_or("no command")?;
    let (_, folder) = command.split_once("safe.directory ").ok_or("no folder")?;
    let folder = folder.trim_matches(['\'', '"']);
    let settings = world.settings().display().to_string();
    let add = [
        "config",
        "--file",
        &settings,
        "--add",
        "safe.directory",
        folder,
    ];
    assert!(run_git(&world.around, None, &add, &[])?.status.success());
    assert_eq!(world.git(&project, false)?, None);
    let question = TrustQuestion::about(&look, &world.own(false)?);
    assert_eq!(question.git_refuses, None);
    let git = file.user_trusts_git(&granted.project, &question)?.git;
    git.still_holds()?;

    // Taking it back ends the proof at once.
    write(&world.settings(), "[safe]\ndirectory =\n")?;
    assert_eq!(git.place(), Err(TrustEnded::GitRefuses));
    Ok(())
}

/// Each part counts by itself, because one that belongs to somebody else is enough.
#[test]
fn every_part_of_a_repository_has_to_be_ours() -> Outcome {
    let world = World::new()?;
    write(&world.settings(), "")?;
    // Both lie in the project, so Git may use what the file names. The second one is a link.
    let (inside, through) = (world.around.join("inside"), world.around.join("through"));
    for (folder, named) in [(&inside, "repo"), (&through, "door")] {
        write(&folder.join("repo/HEAD"), "ref: refs/heads/main\n")?;
        write(&folder.join("repo/objects/none"), "")?;
        write(&folder.join("repo/refs/none"), "")?;
        write(&folder.join("repo/config"), "[core]\nbare = false\n")?;
        write(&folder.join(".git"), &format!("gitdir: {named}\n"))?;
    }
    link(&through.join("repo"), &through.join("door"))?;
    let (plain, bare) = (world.around.join("plain"), world.around.join("bare.git"));
    let mut wrong = Vec::new();
    for (project, part, counts) in [
        (&plain, "", true),
        (&plain, ".git", true),
        (&plain, "Cargo.toml", false),
        (&plain, ".git/config", false),
        (&inside, "", true),
        (&inside, ".git", true),
        (&inside, "repo", true),
        (&through, "", true),
        (&through, ".git", true),
        // Git takes the real path, so the owner of the link does not matter.
        (&through, "repo", true),
        (&through, "door", false),
        (&bare, "", true),
        (&bare, "objects", false),
    ] {
        let part = if part.is_empty() {
            project.clone()
        } else {
            project.join(part)
        };
        assert!(part.symlink_metadata().is_ok(), "{part:?}");
        let own = world.own(true)?.owning_all_but(vec![part.clone()]);
        let refused = TrustQuestion::about(&look_at(project)?, &own).git_refuses;
        let is_right = match &refused {
            None => !counts,
            Some(GitRefuses::AnotherOwner(stranger)) => counts && *stranger.path.raw() == part,
            Some(_) => false,
        };
        if !is_right || world.git(project, true)?.is_some() {
            wrong.push(format!("{part:?} counts: {counts}, and we: {refused:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// Somebody who shares a repository could otherwise allow it for everyone.
#[test]
fn a_repository_can_not_allow_itself() -> Outcome {
    let world = World::new()?;
    write(&world.settings(), "")?;
    let project = world.around.join("plain");
    let config = project.join(".git/config");
    let text = std::fs::read_to_string(&config)? + "[safe]\ndirectory = *\n";
    write(&config, &text)?;
    assert!(world.git(&project, false)?.is_some());
    let question = TrustQuestion::about(&look_at(&project)?, &world.own(false)?);
    let refused = question.git_refuses;
    assert!(
        matches!(refused, Some(GitRefuses::AnotherOwner(_))),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_test_can_only_take_ownership_away() -> Outcome {
    let world = World::new()?;
    write(&world.settings(), "")?;
    let own = OwnFolders::default()
        .owning_nothing()
        .owning_all_but(vec![world.around.join("elsewhere")]);
    let question = TrustQuestion::about(&look_at(&world.around.join("plain"))?, &own);
    let refused = question.git_refuses;
    assert!(
        matches!(refused, Some(GitRefuses::AnotherOwner(_))),
        "{refused:?}"
    );
    Ok(())
}

/// With `.` the user allows a repository only for a command that runs in its first folder.
#[test]
fn a_point_allows_nothing_for_a_folder_below() -> Outcome {
    let world = World::new()?;
    write(&world.settings(), "[safe]\ndirectory = .\n")?;
    let file = TrustFile::new(&Folders::inside(&world.around.join("app"), Build::Release));
    let project = world.around.join("plain");
    let question = TrustQuestion::about(&look_at(&project)?, &world.own(false)?);
    let GitTrust::Trusted(git) = file.user_trusts(&question)?.git else {
        return Err(format!("{:?}", question.git_refuses).into());
    };
    let root = git.root().folder().to_owned();
    assert_eq!(world.git(&readable(&root), false)?, None);
    assert!(git.place_for(&root)?.is_some());
    let below = root.join("deep");
    assert!(world.git(&readable(&below), false)?.is_some());
    assert_eq!(git.place_for(&below), Err(TrustEnded::GitRefuses));
    Ok(())
}
