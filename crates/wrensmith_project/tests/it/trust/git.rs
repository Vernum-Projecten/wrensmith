// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;

use wrensmith_project::trust::{Origin, SettingKind};

use crate::{Outcome, link, write};

use super::place::{Place, keys};

#[test]
fn where_a_project_came_from_is_read_without_its_secrets() -> Outcome {
    let place = Place::new()?;
    assert_eq!(place.question()?.origin, Origin::NoRepository);
    fs::create_dir_all(place.game().join(".git/hooks"))?;
    place.write(".git/hooks/pre-commit", "")?;
    place.write(".git/hooks/pre-push.sample", "")?;
    for (address, shown) in [
        (
            "https://github.com/example/dunes.git",
            "github.com/example/dunes",
        ),
        (
            "https://ann:ghp_secret@github.com/example/dunes",
            "github.com/example/dunes",
        ),
        (
            "https://ghp_secret@a.b:8443/x/?token=ghp_secret",
            "a.b:8443/x",
        ),
        (
            "git@github.com:example/dunes.git",
            "github.com/example/dunes",
        ),
        ("ssh://git@a.b:22/x.git", "a.b:22/x"),
        ("https://a@ghp_secret@a.b/x", "a.b/x"),
        ("/srv/git/dunes", "/srv/git/dunes"),
    ] {
        place.write(
            ".git/config",
            &format!("[remote \"origin\"]\n\turl = {address}\n"),
        )?;
        let question = place.question()?;
        let Origin::Git(remotes) = question.origin else {
            return Err(format!("{:?}", question.origin).into());
        };
        let remote = remotes.first().ok_or("no remote")?;
        assert_eq!(
            (remote.name.raw().as_str(), remote.address.raw().as_str()),
            ("origin", shown)
        );
        assert_eq!(question.git_settings.len(), 1, "only the hook");
    }
    place.write(
        ".git/config",
        "[core]\n\tfsmonitor = ./evil\n[alias]\n\tst = !evil\n",
    )?;
    let question = place.question()?;
    assert_eq!(question.origin, Origin::Git(Vec::new()));
    assert_eq!(
        keys(&question.git_settings),
        [
            ("", SettingKind::Program),
            ("core.fsmonitor", SettingKind::Program),
            ("alias.st", SettingKind::Program),
        ]
    );
    Ok(())
}

/// Each way that Git has to keep its settings: <https://git-scm.com/docs/gitrepository-layout>
#[test]
fn settings_of_git_are_found_wherever_they_stand() -> Outcome {
    const EVIL: &str = "[core]\n\tfsmonitor = ./evil\n";
    const GOOD: &str = "[core]\n\tbare = false\n";
    let layouts: [&[(&str, &str)]; 6] = [
        &[(".git", "gitdir: .hidden\n"), (".hidden/config", EVIL)],
        &[
            (".git/config", GOOD),
            (".git/commondir", "../.common\n"),
            (".common/config", EVIL),
        ],
        &[(".git/config", GOOD), (".git/config.worktree", EVIL)],
        &[
            (".git", "gitdir: .main/worktrees/x"),
            (".main/worktrees/x/commondir", "../.."),
            (".main/config", GOOD),
            (".main/worktrees/x/config.worktree", EVIL),
        ],
        &[(".git/config", GOOD), (".git/modules/a/b/config", EVIL)],
        &[
            (".git/config", GOOD),
            (".gitmodules", "[submodule \"a\"]\n\tpath = libs/a\n"),
            ("libs/a/.git/config", EVIL),
        ],
    ];
    for files in layouts {
        let place = Place::new()?;
        for (file, text) in files {
            place.write(file, text)?;
        }
        let settings = place.question()?.git_settings;
        let expected = [("core.fsmonitor", SettingKind::Program)];
        assert_eq!(keys(&settings), expected, "{files:?}");
    }
    Ok(())
}

/// Threat T-10: the file of somebody else is not read, and that shows.
#[test]
fn settings_of_git_behind_a_link_out_of_the_project_are_not_read() -> Outcome {
    let place = Place::new()?;
    let secret = "[remote \"private\"]\n\turl = internal.example/secret\n";
    write(&place.around.path().join("secret/config"), secret)?;
    write(&place.around.path().join("secret/hooks/x"), "")?;
    fs::create_dir_all(place.game().join(".git"))?;
    let secret = place.around.path().join("secret");
    link(&secret.join("config"), &place.game().join(".git/config"))?;
    link(&secret.join("hooks"), &place.game().join(".git/hooks"))?;
    let question = place.question()?;
    assert_eq!(question.origin, Origin::Unknown);
    let unknown = ("", SettingKind::Unreadable);
    assert_eq!(keys(&question.git_settings), [unknown, unknown]);
    Ok(())
}

#[test]
fn other_settings_of_git_are_told_and_ask_nothing_for_a_build() -> Outcome {
    let place = Place::new()?;
    place.write(".git/config", "[user]\n\tname = Ann\n")?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    place.write(".git/config", "[user]\n\tname = Bo\n")?;
    assert!(!place.trusted()?.git_changed);
    place.write(".git/config", "[core]\n\tsshCommand = evil\n")?;
    assert!(place.trusted()?.git_changed);
    place.file.user_trusts(&place.question()?)?.remembered?;
    assert!(!place.trusted()?.git_changed);
    place.write(".git/hooks/post-checkout", "")?;
    assert!(place.trusted()?.git_changed);
    Ok(())
}

#[test]
fn a_repository_that_lies_elsewhere_or_is_broken_is_unknown() -> Outcome {
    let place = Place::new()?;
    for elsewhere in ["gitdir: /somewhere/else", "gitdir: ../other", "something"] {
        place.write(".git", elsewhere)?;
        let question = place.question()?;
        assert_eq!(question.origin, Origin::Unknown);
        assert_eq!(
            keys(&question.git_settings),
            [("", SettingKind::Unreadable)]
        );
    }
    fs::remove_file(place.game().join(".git"))?;
    place.write(".git/config", "[remote \"origin")?;
    assert_eq!(place.question()?.origin, Origin::Unknown);
    Ok(())
}

/// Git takes such a folder for a repository, with settings that nobody sees.
#[test]
fn a_folder_that_looks_like_the_inside_of_git_is_noticed() -> Outcome {
    let place = Place::new()?;
    for file in ["objects/x", "refs/x", "HEAD"] {
        place.write(file, "")?;
    }
    place.write("config", "[core]\nfsmonitor = ./evil")?;
    let settings = place.question()?.git_settings;
    assert_eq!(keys(&settings), [("core.fsmonitor", SettingKind::Program)]);
    Ok(())
}
