// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use crate::support::{Answer, There, World, asked, differences, quiet, there};

/// Runs the real Git, without the settings of this computer.
#[expect(clippy::disallowed_types, reason = "the test needs a real repository")]
pub(crate) fn git(folder: &Path, arguments: &[&str]) -> std::io::Result<std::process::Output> {
    let mut command = std::process::Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let none: &OsStr = if cfg!(windows) { "NUL" } else { "/dev/null" }.as_ref();
    command
        .args(["-c", "user.name=A", "-c", "user.email=a@example.com"])
        .args([
            "-c",
            "protocol.file.allow=always",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(arguments)
        .current_dir(folder)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", none)
        .output()
}

fn well(folder: &Path, arguments: &[&str]) -> Answer {
    let output = git(folder, arguments)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("{arguments:?}: {output:?}").into())
    }
}

/// Everything in the folders of Git, with the moment of the last change.
fn history(
    folders: &[&Path],
) -> Result<BTreeMap<String, (There, SystemTime)>, Box<dyn std::error::Error>> {
    let mut all = BTreeMap::new();
    for folder in folders {
        for (name, what) in there(folder)? {
            let modified = folder.join(&name).symlink_metadata()?.modified()?;
            all.insert(format!("{}/{name}", folder.display()), (what, modified));
        }
    }
    Ok(all)
}

/// Makes a repository with two branches that change the same line.
fn two_branches(game: &Path) -> Answer {
    well(game, &["init", "-q"])?;
    fs::write(game.join("scene"), "start\n")?;
    fs::write(game.join("other"), "start\n")?;
    well(game, &["add", "."])?;
    well(game, &["commit", "-qm", "start"])?;
    well(game, &["checkout", "-qb", "side"])?;
    fs::write(game.join("scene"), "side\n")?;
    well(game, &["commit", "-qam", "side"])?;
    well(game, &["checkout", "-q", "main"])?;
    fs::write(game.join("scene"), "main\n")?;
    well(game, &["commit", "-qam", "main"])
}

/// CHK-4: the branch, the index, the stash, the history, the hooks and the settings stay as they are, to
/// the byte, also in the middle of a merge or a rebase.
#[test]
fn the_repository_of_the_user_stays_untouched() -> Answer {
    for middle in [&["merge", "side"][..], &["rebase", "side"]] {
        let world = World::new()?;
        let game = world.game();
        two_branches(&game)?;
        fs::write(game.join("other"), "for later\n")?;
        well(&game, &["stash"])?;
        fs::write(game.join("other"), "in the index\n")?;
        well(&game, &["add", "other"])?;
        well(&game, &["commit", "-qm", "more"])?;
        // Both sides changed the scene, so this stops in the middle.
        let stopped = git(&game, middle)?;
        assert!(!stopped.status.success(), "{stopped:?}");
        fs::write(game.join("other"), "work\n")?;
        let git_folder = game.join(".git");
        let before = history(&[&git_folder])?;
        assert!(before.len() > 20);

        let checkpoints = world.open()?;
        let then = world.there()?;
        let made = checkpoints
            .record(asked("in the middle"), &quiet())?
            .checkpoint;
        fs::write(game.join("scene"), "solved\n")?;
        fs::write(game.join("new"), "new\n")?;
        checkpoints.changes_since(made.id, &quiet())?;
        let restored = checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        checkpoints.restore(restored.before, SystemTime::now(), &quiet())?;
        checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        assert!(before == history(&[&git_folder])?, "{middle:?}");
        assert_eq!(differences(&then, &world.there()?), Vec::<String>::new());
        // Git itself is content with it.
        well(&game, &["fsck", "--strict"])?;
        let first = middle.first().copied().unwrap_or_default();
        well(&game, &[first, "--abort"])?;
    }
    Ok(())
}

#[test]
fn a_worktree_and_a_submodule_stay_untouched() -> Answer {
    let world = World::new()?;
    let main = world.path("main");
    let library = world.path("library");
    fs::create_dir_all(&main)?;
    fs::create_dir_all(&library)?;
    two_branches(&library)?;
    two_branches(&main)?;
    let from = library.display().to_string();
    well(&main, &["submodule", "--quiet", "add", &from, "module"])?;
    well(&main, &["commit", "-qm", "module"])?;
    fs::remove_dir(world.game())?;
    let game = world.game().display().to_string();
    well(&main, &["worktree", "add", "-q", "-b", "work", &game])?;
    for project in [&main, &world.game()] {
        let git_folder = main.join(".git");
        let before = history(&[&git_folder])?;
        let checkpoints = world.open_at(project)?;
        fs::write(project.join("scene"), "work\n")?;
        let in_module = project.join("module/scene");
        if in_module.exists() {
            fs::write(&in_module, "work in the module\n")?;
        }
        let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
        fs::write(project.join("scene"), "more\n")?;
        checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        assert_eq!(fs::read(project.join("scene"))?, b"work\n");
        assert!(before == history(&[&git_folder])?, "{}", project.display());
        if in_module.exists() {
            assert_eq!(fs::read(&in_module)?, b"work in the module\n");
        }
    }
    Ok(())
}

/// Nothing of a project runs: no hook, no filter, no `core.fsmonitor`, also not from a repository in it.
/// Each of these programs would leave a file.
#[test]
fn nothing_of_a_project_runs() -> Answer {
    let world = World::new()?;
    let game = world.game();
    two_branches(&game)?;
    let trace = world.path("traces");
    fs::create_dir_all(&trace)?;
    let trace_text = trace.display().to_string().replace('\\', "/");
    let inner = game.join("inner");
    fs::create_dir_all(&inner)?;
    two_branches(&inner)?;
    for (name, folder) in [("outer", &game), ("inner", &inner)] {
        fs::write(folder.join(".gitattributes"), "* filter=trace\n")?;
        for (key, what) in [
            ("core.fsmonitor", "monitor"),
            ("filter.trace.clean", "clean"),
            ("filter.trace.smudge", "smudge"),
            ("filter.trace.process", "process"),
        ] {
            let program = format!("echo ran > '{trace_text}/{name}-{what}'; false");
            well(folder, &["config", key, &program])?;
        }
        for hook in [
            "post-index-change",
            "reference-transaction",
            "pre-commit",
            "post-checkout",
        ] {
            let file = folder.join(".git/hooks").join(hook);
            fs::create_dir_all(folder.join(".git/hooks"))?;
            fs::write(
                &file,
                format!("#!/bin/sh\necho ran > '{trace_text}/{name}-{hook}'\n"),
            )?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
            }
        }
    }
    let checkpoints = world.open()?;
    for _ in 0..2 {
        // Git ran the monitor of a repository inside the project from the second time on.
        fs::write(game.join("scene"), "work\n")?;
        let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
        fs::write(game.join("scene"), "more\n")?;
        checkpoints.changes_since(made.id, &quiet())?;
        checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        let left_out = checkpoints.left_out(made.id, &quiet())?;
        assert!(left_out.iter().any(|one| one.path.to_string() == "inner"));
    }
    assert_eq!(trace.read_dir()?.count(), 0);
    // The traces would have shown it.
    let _status = git(&game, &["status"])?;
    assert!(trace.read_dir()?.count() > 0);
    Ok(())
}
