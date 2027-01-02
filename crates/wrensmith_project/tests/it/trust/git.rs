// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use wrensmith_project::trust::{
    AskBecause, CannotTrust, GitTrust, NotRemembered, Origin, OwnFolders, SettingKind, Trust,
    TrustEnded, TrustQuestion,
};

use wrensmith_project::{Build, Folders, ProjectRoot, Surroundings, System};

use crate::{Outcome, link, write};

use super::place::{Place, about, asks_for_git, keys, look};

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

/// Makes Git take the folder of this file for a repository, when the file is one of its parts.
fn is_a_repository(part: &Path) -> std::io::Result<()> {
    let is_part = ["config", "commondir", "gitdir"]
        .iter()
        .any(|name| part.ends_with(name));
    if let Some(folder) = part.parent().filter(|_| is_part) {
        write(&folder.join("HEAD"), "ref: refs/heads/main\n")?;
        fs::create_dir_all(folder.join("objects"))?;
        fs::create_dir_all(folder.join("refs"))?;
    }
    Ok(())
}

/// Each way that Git has to keep its settings: <https://git-scm.com/docs/gitrepository-layout>
const BOTH_SIDES: &str = "<<<<<<< HEAD\n[submodule \"a\"]\n\tpath = libs/a\n=======\n\
                          [submodule \"b\"]\n\tpath = libs/b\n>>>>>>> other\n";

/// A mark of a conflict can be a part of a value, and then nobody knows what Git reads.
#[test]
fn a_mark_inside_a_value_is_not_taken_out() -> Outcome {
    let place = Place::new()?;
    place.write(".git/config", GOOD)?;
    is_a_repository(&place.game().join(".git/config"))?;
    place.write(
        ".gitmodules",
        "[submodule \"a\"]\n\tpath = \\\n<<<<<<< libs\n=======\n",
    )?;
    let settings = place.question()?.git_settings;
    assert_eq!(keys(&settings), [("", SettingKind::Unreadable)]);
    Ok(())
}

/// Nobody knows what these name, so the person hears about them.
#[test]
fn a_strange_list_of_submodules_is_never_passed_over() -> Outcome {
    let list = "[submodule \"x\"]\n\tpath = libs/a\n";
    for (name, text) in [
        (
            "a section behind a mark",
            "<<<<<<< HEAD\n=======\n>>>>>>> [submodule \"x\"]\n\tpath = libs/a\n".to_owned(),
        ),
        (
            "old line ends",
            format!("<<<<<<< HEAD\r{}=======\n", list.replace('\n', "\r")),
        ),
        (
            "a zero",
            "<<<<<<< HEAD\n[submodule \"x\"]\n\tpath = libs/a\0\n>>>>>>> o\n".to_owned(),
        ),
        ("longer marks", format!("<<<<<<<<< one\n{list}=========\n")),
        (
            "a mark behind a comment",
            format!("# a \\\n<<<<<<< HEAD\n{list}"),
        ),
        ("a zero without a mark", list.replace("libs/a", "libs/a\0")),
        ("old line ends without a mark", list.replace('\n', "\r")),
    ] {
        let place = Place::new()?;
        place.write(".git/config", GOOD)?;
        is_a_repository(&place.game().join(".git/config"))?;
        place.write(".gitmodules", &text)?;
        place.write("libs/a/.git/config", EVIL)?;
        is_a_repository(&place.game().join("libs/a/.git/config"))?;
        let settings = place.question()?.git_settings;
        assert_eq!(keys(&settings), [("", SettingKind::Unreadable)], "{name}");
    }
    Ok(())
}

#[test]
fn settings_of_git_are_found_wherever_they_stand() -> Outcome {
    let layouts: [&[(&str, &str)]; 8] = [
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
        // In the middle of a merge, both sides count.
        &[
            (".git/config", GOOD),
            (".gitmodules", BOTH_SIDES),
            ("libs/a/.git/config", EVIL),
        ],
        &[
            (".git/config", GOOD),
            (".gitmodules", BOTH_SIDES),
            ("libs/b/.git/config", EVIL),
        ],
    ];
    for files in layouts {
        let place = Place::new()?;
        for (file, text) in files {
            place.write(file, text)?;
            is_a_repository(&place.game().join(file))?;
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
    assert!(!asks_for_git(&place.trusted()?));
    place.write(".git/config", "[core]\n\tsshCommand = evil\n")?;
    assert!(asks_for_git(&place.trusted()?));
    place.file.user_trusts(&place.question()?)?.remembered?;
    assert!(!asks_for_git(&place.trusted()?));
    place.write(".git/hooks/post-checkout", "")?;
    assert!(asks_for_git(&place.trusted()?));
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

/// A file of less than a megabyte once took 47 seconds, before anyone had trusted anything.
#[test]
fn a_long_file_with_settings_holds_nothing_up() -> Outcome {
    let place = Place::new()?;
    let mut text = "[core]\n".to_owned();
    for number in 0..60_000 {
        writeln!(text, "a{number}=1")?;
    }
    place.write(".git/config", &text)?;
    let begin = Instant::now();
    let question = place.question()?;
    assert!(begin.elapsed() < Duration::from_secs(8));
    assert_eq!(question.origin, Origin::Git(Vec::new()));
    Ok(())
}

/// The user can close the window while the question is still being made.
#[test]
fn a_question_ends_when_nobody_waits_for_it() -> Outcome {
    let place = Place::new()?;
    place.write(".git/config", GOOD)?;
    let look = look(&place.game())?;
    let own = OwnFolders::default();
    let long = Duration::from_mins(1);
    let steps = std::cell::Cell::new(0);
    let goes_on = |most: usize| {
        steps.set(steps.get() + 1);
        steps.get() <= most
    };
    assert!(TrustQuestion::about_while(&look, &own, long, &|| goes_on(5)).is_none());
    assert_eq!(steps.get(), 6);
    // Also in the middle of one long file.
    let many = "a = 1\n".repeat(500);
    place.write(".git/config", &format!("[core]\n{many}"))?;
    steps.set(0);
    assert!(TrustQuestion::about_while(&look, &own, long, &|| goes_on(300)).is_none());
    place.write(".git/config", GOOD)?;
    let question = TrustQuestion::about_while(&look, &own, long, &|| true).ok_or("stopped")?;
    assert!(!question.incomplete && question.unreadable.is_empty());
    // Without time nothing is known, so nothing is trusted.
    let question = TrustQuestion::about_while(&look, &own, Duration::ZERO, &|| true);
    let question = question.ok_or("stopped")?;
    assert!(question.incomplete);
    assert_eq!(
        place.file.user_trusts(&question).err(),
        Some(CannotTrust::Unreadable)
    );
    // That is another thing than a file that is broken.
    let unknown = ("", SettingKind::NotReached);
    assert!(keys(&question.git_settings).contains(&unknown));
    assert!(!keys(&question.git_settings).contains(&("", SettingKind::Unreadable)));
    place.write(".git/config", "[remote \"origin")?;
    let question = TrustQuestion::about_while(&look, &own, long, &|| true).ok_or("stopped")?;
    let broken = ("", SettingKind::Unreadable);
    assert!(keys(&question.git_settings).contains(&broken));
    Ok(())
}

/// The answer about the project says nothing about what Git starts later.
#[test]
fn git_has_an_answer_and_a_proof_of_its_own() -> Outcome {
    let place = Place::new()?;
    place.write(".git/config", GOOD)?;
    let granted = place.file.user_trusts(&place.question()?)?;
    let GitTrust::Trusted(first) = granted.git else {
        return Err(format!("{:?}", granted.git).into());
    };
    assert_eq!(first.still_holds(), Ok(()));
    place.write(".git/config", EVIL)?;
    assert_eq!(first.still_holds(), Err(TrustEnded::GitChanged));
    assert_eq!(granted.project.still_holds(), Ok(()));
    assert_eq!(place.trusted()?.git, GitTrust::Changed);
    let project = place.trusted()?.project;
    let answer = place.file.user_trusts_git(&project, &place.question()?)?;
    answer.remembered?;
    assert_eq!(answer.git.still_holds(), Ok(()));
    assert_eq!(
        place.trusted()?.git,
        GitTrust::Trusted(Box::new(answer.git.clone()))
    );
    // Both answers count, and a change for Cargo does not keep Git from taking it back.
    place.write(".git/config", GOOD)?;
    place.write(".cargo/config.toml", "build.rustc = \"evil\"")?;
    assert_eq!(answer.git.still_holds(), Ok(()));
    assert!(project.still_holds().is_err());
    place.write(".git/config", "[remote \"origin")?;
    assert_eq!(answer.git.still_holds(), Err(TrustEnded::Unreadable));
    let refused = place.file.user_trusts_git(&project, &place.question()?);
    assert_eq!(refused.err(), Some(CannotTrust::Unreadable));
    // The question has to be about this folder, and the project has to be trusted.
    place.write(".git/config", GOOD)?;
    let other = super::place::question(place.around.path())?;
    let refused = place.file.user_trusts_git(&project, &other);
    assert_eq!(refused.err(), Some(CannotTrust::AnotherFolder));
    place.file.forget(project.root())?;
    let answer = place.file.user_trusts_git(&project, &place.question()?)?;
    assert!(matches!(answer.remembered, Err(NotRemembered::NoProject)));
    fs::rename(place.game(), place.around.path().join("first"))?;
    place.write(".git/config", GOOD)?;
    assert_eq!(answer.git.still_holds(), Err(TrustEnded::AnotherFolder));
    Ok(())
}

const GOOD: &str = "[core]\n\tbare = false\n";
const EVIL: &str = "[core]\n\tfsmonitor = ./evil\n";

/// Git reads these files at each command, and some of them come with a pull.
#[test]
fn a_change_in_a_file_that_the_settings_of_git_include_is_noticed() -> Outcome {
    for (config, included) in [
        ("[include]\npath = ../more.config", "more.config"),
        (
            "[includeIf \"gitdir:/somewhere/\"]\npath = more.config",
            ".git/more.config",
        ),
        ("[include]\npath = first.config", "more.config"),
        // This one is of the user, so its content is not shown. A change still counts.
        ("[include]\npath = ../../of-the-user", "../of-the-user"),
    ] {
        let place = Place::new()?;
        place.write(".git/config", config)?;
        place.write(".git/first.config", "[include]\npath = ../more.config")?;
        place.write(included, "[user]\nname = Ann")?;
        place.file.user_trusts(&place.question()?)?.remembered?;
        assert!(!asks_for_git(&place.trusted()?), "{config}");
        place.write(included, EVIL)?;
        assert!(asks_for_git(&place.trusted()?), "{config}");
    }
    Ok(())
}

/// Git follows a link before it goes up, so `..` is another folder than the text says.
#[cfg(unix)]
#[test]
fn an_included_file_is_found_through_links_as_git_finds_it() -> Outcome {
    let place = Place::new()?;
    place.write("deep/er/x", "")?;
    link(&place.game().join("deep/er"), &place.game().join("way"))?;
    place.write(".git/config", "[include]\npath = ../way/../more.config")?;
    place.write("more.config", GOOD)?;
    place.write("deep/more.config", GOOD)?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    place.write("deep/more.config", EVIL)?;
    assert!(asks_for_git(&place.trusted()?));
    Ok(())
}

/// Nobody knows what Git would start, so an answer about it says nothing.
#[test]
fn settings_of_git_that_cannot_be_read_are_never_the_same() -> Outcome {
    let large = "# padding\n".repeat(120_000);
    for (file, text) in [
        (".git/config", "[remote \"origin"),
        (".git/config", large.as_str()),
        (".git", "gitdir: ../elsewhere/.git\n"),
        (".git/config", "[include]\npath = ../../large"),
        (".git/config", "[include]\npath = %(prefix)/etc/x"),
    ] {
        let place = Place::new()?;
        write(&place.around.path().join("elsewhere/.git/config"), GOOD)?;
        write(&place.around.path().join("large"), &large)?;
        place.write(file, text)?;
        place.file.user_trusts(&place.question()?)?.remembered?;
        assert!(asks_for_git(&place.trusted()?), "{file}");
    }
    Ok(())
}

/// The layout that `git worktree add` makes: <https://git-scm.com/docs/git-worktree#_details>
#[test]
fn a_worktree_of_a_repository_elsewhere_is_read() -> Outcome {
    let place = Place::new()?;
    let main = place.around.path().join("main/.git");
    let own = main.join("worktrees/game");
    let file = place.game().join(".git");
    place.write(".git", &format!("gitdir: {}\n", own.display()))?;
    write(&own.join("gitdir"), &format!("{}\n", file.display()))?;
    write(&own.join("commondir"), "../..\n")?;
    write(&main.join("config"), GOOD)?;
    is_a_repository(&main.join("config"))?;
    is_a_repository(&own.join("gitdir"))?;
    let question = place.question()?;
    assert_eq!(question.origin, Origin::Git(Vec::new()));
    assert_eq!(keys(&question.git_settings), []);
    place.file.user_trusts(&question)?.remembered?;
    assert!(!asks_for_git(&place.trusted()?));
    write(&main.join("config"), EVIL)?;
    assert!(asks_for_git(&place.trusted()?));
    write(&main.join("config"), GOOD)?;
    write(&main.join("hooks/post-checkout"), "")?;
    assert!(asks_for_git(&place.trusted()?));
    Ok(())
}

/// The repository of a submodule lies in the project above it, and says which folder it belongs to.
#[test]
fn a_submodule_can_be_opened_by_itself() -> Outcome {
    let place = Place::new()?;
    place.write(".git", "gitdir: ../main/.git/modules/game\n")?;
    let config = place.around.path().join("main/.git/modules/game/config");
    let belongs = |to: &str| format!("[core]\n\tworktree = ../../../../{to}\n");
    write(&config, &belongs("game"))?;
    is_a_repository(&config)?;
    let question = place.question()?;
    assert_eq!(question.origin, Origin::Git(Vec::new()));
    place.file.user_trusts(&question)?.remembered?;
    assert!(!asks_for_git(&place.trusted()?));
    write(&config, &format!("{}{EVIL}", belongs("game")))?;
    assert!(asks_for_git(&place.trusted()?));
    write(&config, &belongs("other"))?;
    assert_eq!(place.question()?.origin, Origin::Unknown);
    Ok(())
}

/// Threat T-10: a file in a downloaded project names a repository that belongs to somebody else.
#[test]
fn a_repository_elsewhere_that_does_not_name_the_project_is_not_read() -> Outcome {
    let place = Place::new()?;
    let main = place.around.path().join("main/.git");
    let secret = "[remote \"private\"]\n\turl = internal.example/secret\n";
    write(&main.join("config"), secret)?;
    write(&main.join("worktrees/other/commondir"), "../..\n")?;
    let other = place.around.path().join("other/.git");
    write(&other, "gitdir: ../main/.git/worktrees/other\n")?;
    let named = format!("{}\n", other.display());
    write(&main.join("worktrees/other/gitdir"), &named)?;
    // This one names the project, and leads on to somebody else.
    let bait = place.around.path().join("bait");
    let ours = format!("{}\n", place.game().join(".git").display());
    write(&bait.join("gitdir"), &ours)?;
    write(&bait.join("commondir"), "../main/.git\n")?;
    for elsewhere in ["../main/.git", "../main/.git/worktrees/other", "../bait"] {
        place.write(".git", &format!("gitdir: {elsewhere}\n"))?;
        let question = place.question()?;
        assert_eq!(question.origin, Origin::Unknown);
        let unknown = ("", SettingKind::Unreadable);
        assert_eq!(keys(&question.git_settings), [unknown]);
    }
    Ok(())
}

/// A submodule can have any name, and its repository can lie anywhere in the project.
#[test]
fn a_change_in_any_submodule_is_noticed() -> Outcome {
    let named = "[submodule \"a\"]\n\tpath = libs/a\n";
    let mut layouts = vec![
        vec![
            (".gitmodules".to_owned(), named),
            ("libs/a/.git".to_owned(), "gitdir: ../../.hidden\n"),
            (".hidden/config".to_owned(), GOOD),
        ],
        // A submodule of a submodule.
        vec![
            (".gitmodules".to_owned(), named),
            ("libs/a/.git/config".to_owned(), GOOD),
            ("libs/a/.gitmodules".to_owned(), named),
            ("libs/a/libs/a/.git/config".to_owned(), GOOD),
        ],
        vec![(".git/modules/a/modules/hooks/config".to_owned(), GOOD)],
    ];
    for name in [
        "hooks",
        "info",
        "logs",
        "refs",
        "objects",
        "worktrees",
        "a/lfs",
    ] {
        layouts.push(vec![(format!(".git/modules/{name}/config"), GOOD)]);
    }
    for files in layouts {
        let place = Place::new()?;
        place.write(".git/config", GOOD)?;
        // Git keeps this file in every repository, and it makes no repository of the folder.
        place.write(".git/modules/b/HEAD", "")?;
        place.write(".git/modules/b/config", GOOD)?;
        place.write(".git/modules/b/logs/HEAD", "")?;
        for (file, text) in &files {
            place.write(file, text)?;
            is_a_repository(&place.game().join(file))?;
        }
        place.file.user_trusts(&place.question()?)?.remembered?;
        assert!(!asks_for_git(&place.trusted()?), "{files:?}");
        let (config, _) = files.last().ok_or("no file")?;
        place.write(config, EVIL)?;
        assert!(asks_for_git(&place.trusted()?), "{files:?}");
    }
    Ok(())
}

/// The setting stands outside the project, and the hooks come with a pull.
#[test]
fn a_new_hook_is_noticed_when_another_file_names_the_folder() -> Outcome {
    let place = Place::new()?;
    let folders = Folders::find(
        Build::Release,
        &Surroundings {
            system: System::current(),
            home: Some(place.around.path().join("home")),
            temporary: place.around.path().to_owned(),
            variables: std::collections::BTreeMap::new(),
        },
    )?;
    let hooks = "[core]\n\thooksPath = .husky\n";
    for (config, file, text) in [
        (
            "[include]\n\tpath = ../../of-the-user\n",
            "of-the-user",
            hooks,
        ),
        (GOOD, "home/.gitconfig", hooks),
        (GOOD, "home/.config/git/config", hooks),
        (GOOD, "home/.gitconfig", "[include]\n\tpath = more\n"),
    ] {
        place.write(".git/config", config)?;
        write(&place.around.path().join("home/more"), hooks)?;
        write(&place.around.path().join(file), text)?;
        place.write(".husky/pre-commit", "")?;
        let own = OwnFolders::of(&folders, None);
        let question = || -> Result<TrustQuestion, Box<dyn std::error::Error>> {
            Ok(about(&place.game(), &own)?)
        };
        place.file.user_trusts(&question()?)?.remembered?;
        let ask = || -> Result<bool, Box<dyn std::error::Error>> {
            match place.file.look_up(&question()?)? {
                Trust::Trusted(trusted) => Ok(asks_for_git(&trusted)),
                Trust::Ask(because) => Err(format!("{because:?}").into()),
            }
        };
        assert!(!ask()?, "{file}");
        place.write(".husky/post-checkout", "")?;
        assert!(ask()?, "{file}");
        fs::remove_file(place.game().join(".husky/post-checkout"))?;
        fs::remove_file(place.around.path().join(file))?;
    }
    Ok(())
}

/// The folder for hooks can lie among the files that everyone shares.
#[test]
fn a_new_hook_in_another_folder_is_noticed() -> Outcome {
    let layouts = [
        (".husky", ".husky"),
        // A newer Git takes the first word off, and an older one reads all of it.
        (":(optional).husky", ".husky"),
        // Windows allows no folder with a `:`.
        #[cfg(unix)]
        (":(optional).husky", ":(optional).husky"),
    ];
    for (named, folder) in layouts {
        let place = Place::new()?;
        place.write(".git/config", &format!("[core]\n\thooksPath = {named}\n"))?;
        place.write(&format!("{folder}/pre-commit"), "")?;
        place.file.user_trusts(&place.question()?)?.remembered?;
        assert!(!asks_for_git(&place.trusted()?), "{named}");
        place.write(&format!("{folder}/post-checkout"), "")?;
        assert!(asks_for_git(&place.trusted()?), "{named}");
    }
    Ok(())
}

/// Another project can fill a folder that this one names. It is compared as an included file is.
#[test]
fn a_change_in_a_folder_for_hooks_outside_is_noticed() -> Outcome {
    let place = Place::new()?;
    let hooks = place.around.path().join("hooks");
    place.write(".git/config", "[core]\nhooksPath = ../hooks\n")?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    assert!(!asks_for_git(&place.trusted()?), "there is no folder yet");
    // A compiled hook is no text.
    for (name, text) in [
        ("pre-commit", &b"one"[..]),
        ("pre-commit", b"two"),
        ("post-checkout", b"\xff\xfe"),
    ] {
        fs::create_dir_all(&hooks)?;
        fs::write(hooks.join(name), text)?;
        assert!(asks_for_git(&place.trusted()?), "{name}");
        place.file.user_trusts(&place.question()?)?.remembered?;
        assert!(!asks_for_git(&place.trusted()?), "{name}");
    }
    // Git runs none of these.
    fs::write(hooks.join("pre-push.sample"), "")?;
    fs::create_dir_all(hooks.join("more"))?;
    assert!(!asks_for_git(&place.trusted()?));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let hook = hooks.join("pre-commit");
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))?;
        assert!(asks_for_git(&place.trusted()?), "Git runs it now");
        place.file.user_trusts(&place.question()?)?.remembered?;
        assert!(!asks_for_git(&place.trusted()?));
        // Nobody knows what is in it.
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o000))?;
        assert!(asks_for_git(&place.trusted()?));
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))?;
    }
    for number in 0..100 {
        fs::write(hooks.join(format!("hook{number}")), "")?;
    }
    let question = place.question()?;
    let mut kinds = question.git_settings.iter().map(|one| one.kind);
    assert!(kinds.any(|kind| kind == SettingKind::TooMany));
    place.file.user_trusts(&question)?.remembered?;
    assert!(asks_for_git(&place.trusted()?), "that is too much to read");
    Ok(())
}

/// A busy computer can end the look at any file. The person changed nothing then, and nothing is broken.
#[test]
fn a_look_that_is_cut_off_anywhere_takes_back_no_answer_about_git() -> Outcome {
    let place = Place::new()?;
    place.write(".git/config", "[core]\nhooksPath = ../hooks\n")?;
    let hooks = place.around.path().join("hooks");
    fs::create_dir_all(&hooks)?;
    fs::write(hooks.join("pre-commit"), "one")?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    let (look, own) = (look(&place.game())?, OwnFolders::default());
    let steps = std::cell::Cell::new(0);
    let count = || {
        steps.set(steps.get() + 1);
        true
    };
    let begin = Instant::now();
    let whole = TrustQuestion::about_while(&look, &own, Duration::MAX, &count);
    assert!(whole.is_some_and(|question| !question.late && !question.ai_files_late));
    // A whole look fits into it on this computer, so only the wait ends one.
    let time = (begin.elapsed() * 5).max(Duration::from_millis(50));
    // Returns what comes of a look whose time is over at this step, and how many steps there were.
    let cut_off_at = |step: usize| {
        let steps = std::cell::Cell::new(0);
        let goes_on = || {
            steps.set(steps.get() + 1);
            if steps.get() == step {
                std::thread::sleep(time * 2);
            }
            true
        };
        let question = TrustQuestion::about_while(&look, &own, time, &goes_on).ok_or("stopped")?;
        let answer = place.file.look_up(&question)?;
        Ok::<_, Box<dyn std::error::Error>>((answer, question))
    };
    let (mut late_for_git, mut late_for_ai) = (0, 0);
    for step in 1..=steps.get() {
        let (answer, question) = cut_off_at(step)?;
        assert!(question.late, "{step}");
        match answer {
            Trust::Trusted(trusted) => match trusted.git {
                GitTrust::TookTooLong => late_for_git += 1,
                // Git was seen, so only these files are left.
                GitTrust::Trusted(_) => {
                    assert!(question.ai_files_late, "{step}");
                    late_for_ai += 1;
                }
                other => return Err(format!("{step}: {other:?}").into()),
            },
            Trust::Ask(AskBecause::Unreadable) => {}
            Trust::Ask(because) => return Err(format!("{step}: {because:?}").into()),
        }
    }
    assert!(late_for_git > 0, "no look ended at a file of Git");
    assert!(late_for_ai > 0, "no look ended at the files for AI tools");
    assert!(!asks_for_git(&place.trusted()?));
    Ok(())
}

/// Windows can sign the person in at a server as soon as somebody follows a link to it. Here this computer is
/// the server, so the answer shows whether somebody did: only then a folder there is known as one.
#[cfg(windows)]
#[test]
fn a_link_to_another_computer_is_not_followed_in_a_repository() -> Outcome {
    use std::os::windows::fs::symlink_dir;

    for (config, from) in [
        ("[core]\nhooksPath = ../hooks\n", "../hooks/more"),
        ("[core]\nhooksPath = far/hooks\n", "far"),
        ("", ".git/objects"),
        ("", ".git/refs"),
    ] {
        let place = Place::new()?;
        let there = place.around.path().join("there");
        fs::create_dir_all(&there)?;
        let shared = there.display().to_string().replacen(':', "$", 1);
        let shared = Path::new(r"\\localhost").join(shared);
        assert!(shared.is_dir(), "this needs the share of an administrator");
        place.write(".git/HEAD", "ref: refs/heads/main\n")?;
        place.write(".git/config", config)?;
        let link = place.game().join(from);
        for folder in ["objects", "refs"].map(|name| place.game().join(".git").join(name)) {
            if folder != link {
                fs::create_dir_all(folder)?;
            }
        }
        fs::create_dir_all(link.parent().ok_or("no parent")?)?;
        symlink_dir(&shared, &link)?;
        let question = place.question()?;
        let mut kinds = question.git_settings.iter().map(|one| one.kind);
        assert!(kinds.any(|kind| kind == SettingKind::Unreadable), "{from}");
    }
    let place = Place::new()?;
    let there = place.around.path().join("there/sub");
    fs::create_dir_all(&there)?;
    let shared = there.parent().ok_or("no parent")?.display().to_string();
    let shared = Path::new(r"\\localhost").join(shared.replacen(':', "$", 1));
    place.write(".git/config", "")?;
    place.write(".gitmodules", "[submodule \"a\"]\npath = far/sub\n")?;
    symlink_dir(shared, place.game().join("far"))?;
    let settings = place.question()?.git_settings;
    assert_eq!(keys(&settings), [("", SettingKind::Unreadable)]);
    Ok(())
}

/// What stands there is not shown, so the person has to hear that.
#[test]
fn a_setting_that_leads_out_of_the_repository_says_so() -> Outcome {
    for (config, kind) in [
        ("[include]\npath = ../more\n", SettingKind::Program),
        ("[include]\npath = ../../more\n", SettingKind::Outside),
        ("[include]\npath = ../../gone\n", SettingKind::Outside),
        ("[core]\nhooksPath = hooks\n", SettingKind::Program),
        ("[core]\nhooksPath = ../hooks\n", SettingKind::Outside),
        (
            "[core]\nhooksPath = %(prefix)/hooks\n",
            SettingKind::Outside,
        ),
    ] {
        let place = Place::new()?;
        place.write(".git/config", config)?;
        place.write("more", "")?;
        write(&place.around.path().join("more"), "")?;
        let question = place.question()?;
        let kinds: Vec<_> = question.git_settings.iter().map(|one| one.kind).collect();
        assert_eq!(kinds, [kind], "{config}");
    }
    Ok(())
}

/// The rules of a folder above count only when one path starts with the other. Windows has two forms of
/// a path, and both have to be the one of the project.
#[test]
fn the_rules_for_ignored_files_begin_where_the_repository_does() -> Outcome {
    let around = tempfile::tempdir()?;
    let around = around.path();
    let own = OwnFolders::default();
    write(&around.join("main/.git/HEAD"), "ref: refs/heads/main\n")?;
    for part in ["objects", "refs"] {
        fs::create_dir_all(around.join("main/.git").join(part))?;
    }
    write(&around.join("main/games/one/Cargo.toml"), "")?;
    write(&around.join("alone/Cargo.toml"), "")?;
    for (project, top, files) in [
        ("main", "main", 1),
        ("main/games/one", "main", 1),
        ("alone", "alone", 0),
    ] {
        let root = ProjectRoot::open(around.join(project))?;
        let rules = own.ignore_rules(&root);
        assert_eq!(rules.top, around.join(top).canonicalize()?, "{project}");
        assert!(
            root.folder().starts_with(&rules.top),
            "{project}: {rules:?}"
        );
        assert_eq!(rules.files.len(), files, "{project}: {rules:?}");
    }
    Ok(())
}
