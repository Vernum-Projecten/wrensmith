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
#[cfg(unix)]
#[test]
fn what_took_its_place_stays() -> Tried {
    let around = tempfile::tempdir()?;
    let holiday = around.path().join("holiday");
    for is_link in [false, true] {
        let folder = OwnFolder::new(around.path(), OsStr::new(BEGIN))?;
        let path = folder.path().to_owned();
        fs::write(path.join("one"), "ours")?;
        let moved = around.path().join("moved");
        fs::rename(&path, &moved)?;
        fs::create_dir_all(&holiday)?;
        fs::write(holiday.join("beach"), "sand")?;
        if is_link {
            std::os::unix::fs::symlink(&holiday, &path)?;
        } else {
            fs::rename(&holiday, &path)?;
        }
        drop(folder);
        if fs::read(path.join("beach"))? != b"sand" || fs::read_dir(&moved)?.count() != 0 {
            return Err("another folder went away".into());
        }
        fs::remove_dir(&moved)?;
    }
    Ok(())
}
