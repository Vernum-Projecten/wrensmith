// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saving never leaves half a file (issue 52, "Data that lasts").

use std::env;
use std::fs;
use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use wrensmith_project::{Access, SaveError, save};

use crate::{Outcome, link};

#[test]
fn a_new_file_gets_its_folder() -> Outcome {
    let around = tempfile::tempdir()?;
    let path = around.path().join("a/b/settings.toml");
    save(&path, b"new", Access::OnlyUser)?;
    assert_eq!(fs::read(&path)?, b"new");
    assert_eq!(names(path.parent().ok_or("no folder")?)?, ["settings.toml"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn permissions_stay_and_new_files_are_private() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = |path: &Path| fs::metadata(path).map(|found| found.permissions().mode() & 0o777);
    let around = tempfile::tempdir()?;
    let path = around.path().join("folder/a.toml");
    save(&path, b"one", Access::OnlyUser)?;
    assert_eq!(mode(&path)?, 0o600);
    assert_eq!(mode(&around.path().join("folder"))?, 0o700);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640))?;
    save(&path, b"two", Access::OnlyUser)?;
    assert_eq!(mode(&path)?, 0o640);

    let ordinary = around.path().join("ordinary");
    fs::write(&ordinary, "")?;
    let shared = around.path().join("wrensmith.toml");
    save(&shared, b"one", Access::LikeOtherFiles)?;
    assert_eq!(mode(&shared)?, mode(&ordinary)?);
    Ok(())
}

#[test]
fn a_link_stays_a_link() -> Outcome {
    let around = tempfile::tempdir()?;
    let dotfiles = around.path().join("dotfiles");
    let config = around.path().join("config");
    fs::create_dir_all(&dotfiles)?;
    fs::create_dir_all(&config)?;
    fs::write(dotfiles.join("settings.toml"), "old")?;
    let path = config.join("settings.toml");
    link(
        &Path::new("..").join("dotfiles").join("settings.toml"),
        &path,
    )?;
    save(&path, b"new", Access::OnlyUser)?;
    assert!(fs::symlink_metadata(&path)?.is_symlink());
    assert_eq!(fs::read(dotfiles.join("settings.toml"))?, b"new");
    assert_eq!(names(&config)?, ["settings.toml"]);
    Ok(())
}

#[test]
fn a_link_to_a_file_that_is_not_there_yet_makes_that_file() -> Outcome {
    let around = tempfile::tempdir()?;
    let path = around.path().join("settings.toml");
    link(&around.path().join("later.toml"), &path)?;
    save(&path, b"new", Access::OnlyUser)?;
    assert!(fs::symlink_metadata(&path)?.is_symlink());
    assert_eq!(fs::read(around.path().join("later.toml"))?, b"new");
    Ok(())
}

#[test]
fn links_in_a_circle_are_an_error() -> Outcome {
    let around = tempfile::tempdir()?;
    let (one, two) = (around.path().join("one"), around.path().join("two"));
    link(&one, &two)?;
    link(&two, &one)?;
    let result = save(&one, b"new", Access::OnlyUser);
    assert!(matches!(result, Err(SaveError::Lookup { .. })));
    Ok(())
}

#[test]
fn a_read_only_file_is_refused() -> Outcome {
    let around = tempfile::tempdir()?;
    let path = around.path().join("a.toml");
    fs::write(&path, "old")?;
    let mut permissions = fs::metadata(&path)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone())?;
    let result = save(&path, b"new", Access::OnlyUser);
    assert!(matches!(result, Err(SaveError::ReadOnly(_))));
    assert_eq!(fs::read(&path)?, b"old");
    // Windows cannot remove the temporary folder with such a file in it.
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the file is removed right after this"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_folder_that_refuses_a_new_file_leaves_the_old_one() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let around = tempfile::tempdir()?;
    let path = around.path().join("a.toml");
    fs::write(&path, "old")?;
    fs::set_permissions(around.path(), fs::Permissions::from_mode(0o500))?;
    let result = save(&path, b"new", Access::OnlyUser);
    fs::set_permissions(around.path(), fs::Permissions::from_mode(0o700))?;
    assert!(matches!(result, Err(SaveError::Write { .. })));
    assert_eq!(fs::read(&path)?, b"old");
    Ok(())
}

const VICTIM: &str = "WRENSMITH_TEST_SAVES_TO";
const LENGTH: usize = 3_000_000;

/// The process that the next test kills. On its own it does nothing.
#[test]
#[ignore = "another test starts it"]
fn saves_for_ever() -> Outcome {
    let Some(path) = env::var_os(VICTIM) else {
        return Ok(());
    };
    for letter in (b'a'..=b'z').cycle() {
        save(path.as_ref(), &vec![letter; LENGTH], Access::OnlyUser)?;
        println!("\nsaved");
    }
    Ok(())
}

#[test]
fn a_process_that_dies_while_saving_leaves_a_whole_file() -> Outcome {
    let around = tempfile::tempdir()?;
    let path = around.path().join("a.toml");
    for round in 0..20_u32 {
        let mut victim = Command::new(env::current_exe()?)
            .args(["saving::saves_for_ever", "--exact", "--ignored"])
            .arg("--nocapture")
            .env(VICTIM, &path)
            .stdout(Stdio::piped())
            .spawn()?;
        let output = victim.stdout.take().ok_or("no output")?;
        let mut lines = BufReader::new(output).lines();
        // The first file is there, so from now on every moment has a whole one.
        lines
            .find(|line| line.as_ref().is_ok_and(|line| line == "saved"))
            .ok_or("it did not save")??;
        // Another number of steps each time, to die at another point of a save.
        for _ in 0..round * 20_000 {
            std::hint::spin_loop();
        }
        victim.kill()?;
        victim.wait()?;
        let contents = fs::read(&path)?;
        assert_eq!(contents.len(), LENGTH, "round {round}");
        let first = contents[0];
        assert!(contents.iter().all(|byte| *byte == first), "round {round}");
    }
    Ok(())
}

fn names(folder: &Path) -> std::io::Result<Vec<String>> {
    let entries = fs::read_dir(folder)?;
    let mut names = entries
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<std::io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}
