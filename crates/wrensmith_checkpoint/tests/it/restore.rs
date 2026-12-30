// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::time::{Duration, SystemTime};

use wrensmith_checkpoint::{Cause, RestoreError, WhyKept};

use crate::support::{Answer, World, asked, differences, link, quiet};

#[test]
fn restoring_records_the_present_state_first() -> Answer {
    let world = World::new()?;
    world.write("scene.ron", "a tree")?;
    let made = world.record()?;
    world.write("scene.ron", "no tree")?;
    world.write("new.rs", "new")?;
    let present = world.there()?;
    let restored = world.restore(made.id)?;
    assert_eq!(fs::read(world.game().join("scene.ron"))?, b"a tree");
    assert!(!world.game().join("new.rs").exists());
    let shown: Vec<String> = restored.removed.iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["new.rs"]);
    let (list, _) = world.open()?.list()?;
    let newest = list.first().ok_or("no checkpoint")?;
    assert_eq!(
        (newest.id, newest.cause),
        (restored.before, Cause::Restore(made.id))
    );
    world.restore(restored.before)?;
    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
    Ok(())
}

#[test]
fn everything_comes_back_as_it_was() -> Answer {
    let world = World::new()?;
    world.write("windows.txt", "one\r\ntwo\r\n")?;
    world.write("mixed.txt", "one\r\ntwo\n\0\u{feff}")?;
    world.write(
        ".gitattributes",
        "* text=auto eol=lf\n*.glb filter=lfs diff=lfs merge=lfs -text\n",
    )?;
    world.write(
        "pointer.glb",
        "version https://git-lfs.github.com/spec/v1\noid sha256:00\nsize 1\n",
    )?;
    world.write("model.glb", vec![9; 700_000])?;
    world.write("empty", "")?;
    world.write("a file/that becomes a folder", "")?;
    world.write("a folder", "that becomes a file")?;
    world.write("deep/er/est/file", "")?;
    fs::create_dir_all(world.game().join("nothing/in/here"))?;
    link("windows.txt".as_ref(), &world.game().join("link"))?;
    link("deep".as_ref(), &world.game().join("link to a folder"))?;
    link(
        "no such file".as_ref(),
        &world.game().join("link to nothing"),
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        world.write("run.sh", "#!/bin/sh\n")?;
        fs::set_permissions(
            world.game().join("run.sh"),
            fs::Permissions::from_mode(0o755),
        )?;
    }
    let then = world.there()?;
    let made = world.record()?;
    for entry in world.game().read_dir()? {
        let path = entry?.path();
        if path.symlink_metadata()?.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(&path).or_else(|_| fs::remove_dir(&path))?;
        }
    }
    world.write("a file", "")?;
    world.write("a folder/with a file", "")?;
    world.write("link/is a folder now", "")?;
    world.write("nothing", "")?;
    world.write("run.sh", "#!/bin/sh\n")?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    assert_eq!(differences(&then, &world.there()?), Vec::<String>::new());
    Ok(())
}

/// Windows removes a link to a folder in another way than one to a file.
#[test]
fn a_link_to_a_folder_that_goes_leaves_nothing_of_ours() -> Answer {
    let world = World::new()?;
    world.write("folder/file", "1")?;
    let made = world.record()?;
    let then = world.there()?;
    link("folder".as_ref(), &world.game().join("link"))?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    assert_eq!(differences(&then, &world.there()?), Vec::<String>::new());
    Ok(())
}

/// The disk of macOS and Windows takes both names for one, and the other disks do not.
#[test]
fn a_name_comes_back_in_the_same_letters() -> Answer {
    let world = World::new()?;
    world.write("Assets/Tree.png", "tree")?;
    let then = world.there()?;
    let made = world.record()?;
    fs::rename(
        world.game().join("Assets/Tree.png"),
        world.game().join("Assets/tree.png"),
    )?;
    fs::rename(world.game().join("Assets"), world.game().join("assets"))?;
    // This one keeps the folder there, because no checkpoint has it.
    world.write("assets/.env", "KEY=1")?;
    let restored = world.restore(made.id)?;
    assert_eq!(fs::read(world.game().join("Assets/Tree.png"))?, b"tree");
    let mut now = world.there()?;
    now.retain(|name, _| !name.contains(".env"));
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(differences(&then, &now), Vec::<String>::new());
    } else {
        now.retain(|name, _| name != "assets");
        assert_eq!(differences(&then, &now), Vec::<String>::new());
    }
    assert_eq!(restored.kept, []);
    Ok(())
}

#[test]
fn what_is_not_recorded_stays_and_is_told() -> Answer {
    let world = World::new()?;
    world.write("kept", "1")?;
    world.write("becomes a repository/file", "1")?;
    world.write("thing", "1")?;
    let made = world.record()?;
    fs::remove_dir_all(world.game().join("becomes a repository"))?;
    fs::remove_file(world.game().join("thing"))?;
    world.write("becomes a repository/.git/HEAD", "ref: refs/heads/main\n")?;
    world.write("becomes a repository/file", "2")?;
    world.write(".gitignore", "/thing\n*.log\n")?;
    world.write("thing/inside", "an ignored folder where a file was")?;
    world.write(".env", "KEY=1")?;
    world.write("a.log", "log")?;
    let restored = world.restore(made.id)?;
    let read = |name: &str| fs::read_to_string(world.game().join(name));
    assert_eq!(read("becomes a repository/file")?, "2");
    assert_eq!(read("thing/inside")?, "an ignored folder where a file was");
    assert_eq!(read(".env")?, "KEY=1");
    assert_eq!(read("a.log")?, "log");
    let kept: Vec<_> = restored
        .kept
        .iter()
        .map(|(path, why)| (path.to_string().replace('\\', "/"), *why))
        .collect();
    let expected = [
        (
            "becomes a repository/file".to_owned(),
            WhyKept::AnotherRepository,
        ),
        ("thing".to_owned(), WhyKept::InTheWay),
    ];
    assert_eq!(kept, expected);
    Ok(())
}

/// A rule can come after the checkpoint. The present file is recorded all the same before it goes.
#[test]
fn a_file_that_is_ignored_by_now_can_be_brought_back_too() -> Answer {
    let world = World::new()?;
    world.write("level.dat", "1")?;
    world.write("bin/tool.dat", "1")?;
    let made = world.record()?;
    world.write(".gitignore", "*.dat\nbin/\n")?;
    world.write("level.dat", "2")?;
    world.write("bin/tool.dat", "2")?;
    let restored = world.restore(made.id)?;
    assert_eq!(fs::read(world.game().join("level.dat"))?, b"1");
    assert_eq!(fs::read(world.game().join("bin/tool.dat"))?, b"1");
    world.restore(restored.before)?;
    assert_eq!(fs::read(world.game().join("level.dat"))?, b"2");
    assert_eq!(fs::read(world.game().join("bin/tool.dat"))?, b"2");
    Ok(())
}

/// The other way round, a file that was ignored then was there, and nobody knows what it held.
#[test]
fn a_file_that_was_ignored_then_does_not_go() -> Answer {
    let world = World::new()?;
    world.write(".gitignore", "*.dat\nbin/\n")?;
    world.write("level.dat", "1")?;
    world.write("bin/tool", "1")?;
    let made = world.record()?;
    world.write(".gitignore", "")?;
    let restored = world.restore(made.id)?;
    assert!(restored.removed.is_empty(), "{restored:?}");
    assert_eq!(restored.kept.len(), 2, "{restored:?}");
    assert!(world.game().join("level.dat").exists());
    assert!(world.game().join("bin/tool").exists());
    Ok(())
}

/// Cargo builds again only what is newer than its last build.
#[test]
fn a_file_that_comes_back_is_new_for_cargo() -> Answer {
    let world = World::new()?;
    world.write("small.rs", "1")?;
    world.write("large.rs", vec![b'1'; 500_000])?;
    let old = SystemTime::now() - Duration::from_hours(24);
    for name in ["small.rs", "large.rs"] {
        let file = fs::File::options()
            .write(true)
            .open(world.game().join(name))?;
        file.set_modified(old)?;
    }
    let made = world.record()?;
    world.write("small.rs", "2")?;
    world.write("large.rs", "2")?;
    let built = SystemTime::now() - Duration::from_secs(1);
    world.restore(made.id)?;
    for name in ["small.rs", "large.rs"] {
        assert!(
            world.game().join(name).metadata()?.modified()? > built,
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn a_damaged_checkpoint_changes_nothing() -> Answer {
    let world = World::new()?;
    world.write("large", vec![1; 500_000])?;
    world.write("small", "1")?;
    let made = world.record()?;
    let store = world.path("app").canonicalize()?;
    let mut waiting = vec![store];
    let mut damaged = 0;
    while let Some(folder) = waiting.pop() {
        for entry in folder.read_dir()? {
            let path = entry?.path();
            let is_large = path
                .parent()
                .and_then(|above| above.parent())
                .is_some_and(|above| above.ends_with("files"));
            if path.is_dir() {
                waiting.push(path);
            } else if is_large {
                let mut bytes = fs::read(&path)?;
                bytes[10] = 2;
                fs::write(&path, bytes)?;
                damaged += 1;
            }
        }
    }
    assert_eq!(damaged, 1);
    world.write("large", "2")?;
    world.write("small", "2")?;
    let present = world.there()?;
    let restored = world.open()?.restore(made.id, SystemTime::now(), &quiet());
    let Err(RestoreError::Damaged(damaged)) = restored else {
        return Err(format!("{restored:?}").into());
    };
    let damaged: Vec<_> = damaged.iter().map(ToString::to_string).collect();
    assert_eq!(damaged, ["large"]);
    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
    assert_eq!(world.open()?.unfinished(&quiet())?, None);
    Ok(())
}

#[test]
fn a_restore_to_the_same_state_changes_nothing() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    let checkpoints = world.open()?;
    let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
    let modified = world.game().join("a").metadata()?.modified()?;
    let restored = world.restore(made.id)?;
    assert!(restored.written.is_empty() && restored.removed.is_empty());
    assert_eq!(world.game().join("a").metadata()?.modified()?, modified);
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_file_that_a_program_holds_is_told_before_anything_changes() -> Answer {
    use std::os::windows::fs::OpenOptionsExt as _;
    let world = World::new()?;
    world.write("a", "1")?;
    world.write("held", "1")?;
    let made = world.record()?;
    world.write("a", "2")?;
    world.write("held", "2")?;
    // Reading is allowed and removing is not, as with most programs.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(world.game().join("held"))?;
    let restored = world.open()?.restore(made.id, SystemTime::now(), &quiet());
    let Err(RestoreError::InUse(files)) = &restored else {
        return Err(format!("{restored:?}").into());
    };
    assert_eq!(
        files.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["held"]
    );
    assert_eq!(fs::read(world.game().join("a"))?, b"2");
    drop(held);
    world.restore(made.id)?;
    assert_eq!(fs::read(world.game().join("held"))?, b"1");
    Ok(())
}

#[cfg(windows)]
#[test]
fn the_mark_for_read_only_files_comes_back() -> Answer {
    let world = World::new()?;
    let mark = |name: &str, is_read_only| -> std::io::Result<()> {
        let path = world.game().join(name);
        let mut permissions = path.metadata()?.permissions();
        permissions.set_readonly(is_read_only);
        fs::set_permissions(&path, permissions)
    };
    world.write("a", "1")?;
    world.write("b", "1")?;
    mark("b", true)?;
    let made = world.record()?;
    world.write("a", "2")?;
    mark("a", true)?;
    mark("b", false)?;
    world.write("b", "2")?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    for (name, is_read_only) in [("a", false), ("b", true)] {
        let path = world.game().join(name);
        assert_eq!(fs::read(&path)?, b"1", "{name}");
        let now = path.metadata()?.permissions().readonly();
        assert_eq!(now, is_read_only, "{name}");
    }
    mark("b", false)?;
    Ok(())
}
