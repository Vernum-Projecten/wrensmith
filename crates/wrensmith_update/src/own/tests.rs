// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;

use super::*;

type Tried = Result<(), Box<dyn Error>>;

const BEGIN: &str = ".Wrensmith.app.update-501-";

#[test]
fn only_a_whole_name_is_ours() {
    let is = |name: &str| is_name(OsStr::new(name), OsStr::new(BEGIN));
    assert!(is(".Wrensmith.app.update-501-aB3dE9"));
    for name in [
        ".Wrensmith.app.update-501-",
        ".Wrensmith.app.update-501-holiday",
        ".Wrensmith.app.update-501-aB3d.9",
        ".Wrensmith.app.update-502-aB3dE9",
        ".wrensmith.app.update-501-aB3dE9",
        "aB3dE9",
    ] {
        assert!(!is(name), "{name}");
    }
}

#[test]
fn a_folder_goes_away_with_its_value_unless_it_stays() -> Tried {
    let around = tempfile::tempdir()?;
    let folder = OwnFolder::new(around.path(), OsStr::new(BEGIN))?;
    let path = folder.path().to_owned();
    if !is_name(path.file_name().ok_or("no name")?, OsStr::new(BEGIN)) {
        return Err(format!("{} is no name of ours", path.display()).into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if fs::metadata(&path)?.permissions().mode() & 0o777 != 0o700 {
            return Err("others can open it".into());
        }
    }
    fs::create_dir_all(path.join("deep"))?;
    fs::write(path.join("deep").join("one"), "one")?;
    drop(folder);
    if path.exists() {
        return Err("it stays".into());
    }
    #[cfg(unix)]
    {
        let folder = OwnFolder::new(around.path(), OsStr::new(BEGIN))?;
        let path = folder.path().to_owned();
        fs::write(path.join("one"), "one")?;
        folder.keep();
        fs::read(path.join("one"))?;
    }
    Ok(())
}

/// Another user who can change the folder around it moves a folder of the person to its place, or puts a link there.
/// That can happen before the app has it open, and after.
#[cfg(unix)]
#[test]
fn what_took_its_place_stays() -> Tried {
    let around = tempfile::tempdir()?;
    let holiday = around.path().join("holiday");
    let swap = |path: &Path, is_link: bool| -> io::Result<()> {
        fs::create_dir_all(&holiday)?;
        fs::write(holiday.join("beach"), "sand")?;
        fs::rename(path, around.path().join("moved"))?;
        if is_link {
            std::os::unix::fs::symlink(&holiday, path)
        } else {
            fs::rename(&holiday, path)
        }
    };
    let stays = |path: &Path| -> Tried {
        if fs::read(path.join("beach"))? == b"sand" && fs::read_dir(path)?.count() == 1 {
            // It is empty, because ours is gone or never had anything.
            Ok(fs::remove_dir(around.path().join("moved"))?)
        } else {
            Err("another folder went away".into())
        }
    };
    for is_link in [false, true] {
        let folder = OwnFolder::new(around.path(), OsStr::new(BEGIN))?;
        let path = folder.path().to_owned();
        fs::write(path.join("one"), "ours")?;
        swap(&path, is_link)?;
        drop(folder);
        stays(&path)?;

        let made = tempfile::Builder::new().tempdir_in(around.path())?.keep();
        swap(&made, is_link)?;
        if OwnFolder::take(made.clone()).is_ok() {
            return Err("it takes a folder of the person".into());
        }
        stays(&made)?;
    }
    Ok(())
}

/// macOS has an empty folder that belongs to the administrator.
#[cfg(target_os = "macos")]
#[test]
fn an_empty_folder_of_somebody_else_is_not_taken() -> Tried {
    let theirs = Path::new("/var/empty");
    if rustix::process::getuid().is_root() {
        return Ok(());
    }
    if fs::read_dir(theirs)?.next().is_some() {
        return Err("the folder is not empty, so this shows nothing".into());
    }
    if OwnFolder::take(theirs.to_owned()).is_ok() {
        return Err("it takes a folder of somebody else".into());
    }
    Ok(())
}
