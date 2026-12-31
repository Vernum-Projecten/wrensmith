// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::fs;
use std::io::Write as _;

use super::*;

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

/// A junction, which each user of Windows can make.
#[cfg(windows)]
#[expect(
    clippy::disallowed_types,
    reason = "only a command of Windows makes one"
)]
fn link(to: &Path, at: &Path) -> io::Result<()> {
    let done = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .args([at, to])
        .output()?;
    if done.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{done:?}")))
    }
}

fn at(folder: &AppFolder, name: &str) -> Result<At, io::ErrorKind> {
    folder.at(OsStr::new(name)).map_err(|error| error.kind())
}

/// The owner can only be another one in the numbers, because a test cannot make a folder of somebody else.
#[cfg(unix)]
#[test]
fn a_folder_is_private_when_it_is_mine_and_closed() {
    assert!(is_private_to(501, 501, 0o40_700));
    for (owner, rights) in [
        (0, 0o40_700),
        (502, 0o40_700),
        (501, 0o40_750),
        (501, 0o40_701),
    ] {
        assert!(!is_private_to(501, owner, rights), "{owner} {rights:o}");
    }
}

#[test]
fn a_link_or_a_file_is_no_folder_of_the_app() -> io::Result<()> {
    let around = tempfile::tempdir()?;
    let real = around.path().join("real");
    fs::create_dir_all(real.join("inside"))?;
    assert_eq!(AppFolder::open(&real)?.names()?.len(), 1);
    let linked = around.path().join("link");
    link(&real, &linked)?;
    let file = around.path().join("file");
    fs::write(&file, "")?;
    for wrong in [&linked, &file] {
        let error = AppFolder::open(wrong).err().map(|error| error.kind());
        assert_eq!(
            error,
            Some(io::ErrorKind::NotADirectory),
            "{}",
            wrong.display()
        );
    }
    let gone = AppFolder::open(&around.path().join("gone"));
    assert!(matches!(gone, Err(error) if error.kind() == io::ErrorKind::NotFound));
    // A person can keep the folders above it elsewhere.
    assert_eq!(AppFolder::open(&linked.join("inside"))?.names()?.len(), 0);
    Ok(())
}

#[test]
fn what_a_link_leads_to_stays() -> io::Result<()> {
    let around = tempfile::tempdir()?;
    let (theirs, ours) = (around.path().join("theirs"), around.path().join("ours"));
    fs::create_dir_all(&theirs)?;
    fs::write(theirs.join("one"), "one")?;
    // `mklink` takes a slash for an option.
    let deep = ours.join("old").join("deep");
    fs::create_dir_all(&deep)?;
    link(&theirs, &deep.join("link"))?;
    link(&theirs, &ours.join("link"))?;
    fs::write(ours.join("file"), "file")?;
    let folder = AppFolder::open(&ours)?;
    assert_eq!(at(&folder, "link"), Ok(At::Link));
    assert_eq!(at(&folder, "old"), Ok(At::Folder));
    assert_eq!(at(&folder, "file"), Ok(At::File));
    assert_eq!(at(&folder, "gone"), Err(io::ErrorKind::NotFound));
    folder.remove(OsStr::new("link"))?;
    assert_eq!(at(&folder, "link"), Err(io::ErrorKind::NotFound));
    folder.empty()?;
    assert_eq!(folder.names()?.len(), 0);
    assert_eq!(fs::read(theirs.join("one"))?, b"one");
    Ok(())
}

/// Somebody can have the old file open, or have put a link to a file of a person there.
#[test]
fn a_new_file_never_writes_into_an_old_one() -> io::Result<()> {
    let around = tempfile::tempdir()?;
    let (theirs, ours) = (around.path().join("theirs"), around.path().join("ours"));
    fs::create_dir_all(&ours)?;
    fs::write(&theirs, "theirs")?;
    fs::hard_link(&theirs, ours.join("same"))?;
    #[cfg(unix)]
    link(&theirs, &ours.join("link"))?;
    let folder = AppFolder::open(&ours)?;
    for name in ["same", "link", "new"] {
        folder.new_file(name)?.write_all(b"ours")?;
        assert_eq!(fs::read(ours.join(name))?, b"ours", "{name}");
        assert_eq!(at(&folder, name), Ok(At::File), "{name}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let rights = fs::metadata(ours.join(name))?.permissions().mode();
            assert_eq!(rights & 0o777, 0o600, "{name}");
        }
    }
    assert_eq!(fs::read(&theirs)?, b"theirs");
    fs::create_dir_all(ours.join("folder"))?;
    let refused = folder.new_file("folder").err().map(|error| error.kind());
    assert_eq!(refused, Some(io::ErrorKind::IsADirectory));
    Ok(())
}

#[test]
fn only_a_real_file_is_read() -> io::Result<()> {
    let around = tempfile::tempdir()?;
    let ours = around.path().join("ours");
    fs::create_dir_all(ours.join("folder"))?;
    fs::write(ours.join("file"), "file")?;
    #[cfg(unix)]
    {
        link(Path::new("file"), &ours.join("link"))?;
        rustix::fs::mkfifoat(rustix::fs::CWD, ours.join("pipe"), rustix::fs::Mode::RWXU)?;
    }
    let folder = AppFolder::open(&ours)?;
    assert_eq!(io::read_to_string(folder.read("file")?)?, "file");
    let others: &[&str] = if cfg!(unix) {
        &["folder", "link", "pipe"]
    } else {
        &["folder"]
    };
    for name in others {
        let refused = folder.read(name).err().map(|error| error.kind());
        assert_eq!(refused, Some(io::ErrorKind::InvalidInput), "{name}");
    }
    Ok(())
}

/// Another user who can change the folder around ours moves ours away, and puts a link to a folder of the person
/// in its place.
#[cfg(unix)]
#[test]
fn everything_happens_in_the_folder_that_was_opened() -> io::Result<()> {
    let around = tempfile::tempdir()?;
    let [ours, moved, theirs] = ["ours", "moved", "theirs"].map(|name| around.path().join(name));
    for folder in [&ours, &theirs] {
        fs::create_dir_all(folder)?;
        for name in ["file", "old", "part"] {
            fs::write(folder.join(name), name)?;
        }
    }
    let folder = AppFolder::open(&ours)?;
    fs::rename(&ours, &moved)?;
    link(&theirs, &ours)?;
    folder.new_file("file")?.write_all(b"new")?;
    folder.rename("part", "whole")?;
    folder.remove(OsStr::new("old"))?;
    folder.make_private()?;
    assert_eq!(fs::read(moved.join("file"))?, b"new");
    assert_eq!(fs::read(moved.join("whole"))?, b"part");
    folder.empty()?;
    assert_eq!(fs::read_dir(&moved)?.count(), 0);
    for name in ["file", "old", "part"] {
        assert_eq!(fs::read(theirs.join(name))?, name.as_bytes());
    }
    assert_eq!(fs::read_dir(&theirs)?.count(), 3);
    assert!(folder.is_private()? && !AppFolder::open(&theirs)?.is_private()?);
    Ok(())
}

/// Windows lists and removes by the path, so nobody may move the folder meanwhile.
#[cfg(windows)]
#[test]
fn nobody_can_move_the_folder_while_it_is_open() -> io::Result<()> {
    let around = tempfile::tempdir()?;
    let ours = around.path().join("ours");
    fs::create_dir_all(&ours)?;
    let folder = AppFolder::open(&ours)?;
    assert!(fs::rename(&ours, around.path().join("moved")).is_err());
    assert!(fs::remove_dir(&ours).is_err());
    drop(folder);
    fs::rename(&ours, around.path().join("moved"))
}
