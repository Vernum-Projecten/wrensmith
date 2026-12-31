// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::fs;

use wrensmith_project::Build;

use super::*;

type Tried = Result<(), Box<dyn Error>>;

/// What a person can have there. Some of it has a name that is nearly ours.
const THEIRS: [&str; 10] = [
    "Wrensmith-summer/one",
    "Wrensmith-backup/one",
    "wrensmith.PART",
    "Wrensmith.msi",
    "versions.json",
    "install.cmd",
    "eu-wrensmith-update-trial-holiday/one",
    "eu-wrensmith-update-package",
    "eu-wrensmith-update-trial-aB3dE9.txt",
    // We make a folder with such a name, and no file.
    "eu-wrensmith-update-trial-bbbbbb",
];

const TRIED: &str = "eu-wrensmith-update-trial-aB3dE9";

/// Has one of everything that is ours, and files and folders of a person beside it.
fn full(around: &Path) -> Result<Downloads, Box<dyn Error>> {
    let downloads = Downloads::of(&Folders::inside(around, Build::Release));
    let ours = FILES.map(|(name, _)| name.to_owned());
    let tried = format!("{TRIED}/deep/one");
    let theirs = THEIRS.map(ToOwned::to_owned);
    for name in theirs.into_iter().chain(ours).chain([tried]) {
        let path = downloads.0.join(&name);
        fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        fs::write(path, name)?;
    }
    #[cfg(unix)]
    rights(&downloads, 0o700)?;
    Ok(downloads)
}

#[cfg(unix)]
fn rights(downloads: &Downloads, rights: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(&downloads.0, fs::Permissions::from_mode(rights))
}

/// Returns the names in the folder that are not of the person, after a look at every file of that one.
fn left(downloads: &Downloads) -> Result<Vec<String>, Box<dyn Error>> {
    for name in THEIRS {
        if fs::read(downloads.0.join(name))? != name.as_bytes() {
            return Err(format!("{name} is another one").into());
        }
    }
    let mut left = Vec::new();
    for entry in fs::read_dir(&downloads.0)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if !THEIRS
            .iter()
            .any(|theirs| theirs.split('/').next() == Some(&name))
        {
            left.push(name);
        }
    }
    left.sort();
    Ok(left)
}

fn so(found: &[String], wanted: &[&str]) -> Tried {
    let mut wanted = wanted.to_vec();
    wanted.sort_unstable();
    if found == wanted {
        Ok(())
    } else {
        Err(format!("{found:?}, and not {wanted:?}").into())
    }
}

/// All of ours is in the list, or a file would stay for good.
#[test]
fn each_name_is_one_that_no_person_gives() -> Tried {
    let names = FILES.map(|(name, _)| name);
    for name in names.into_iter().chain([TRIAL]) {
        if !name.starts_with("eu-wrensmith-update-") {
            return Err(format!("a person can have {name}").into());
        }
    }
    Ok(())
}

#[test]
fn only_what_has_a_name_of_ours_goes_away() -> Tried {
    let around = tempfile::tempdir()?;
    let downloads = full(around.path())?;
    let files = FILES.map(|(name, _)| name);
    so(&left(&downloads)?, &[&files[..], &[TRIED]].concat())?;
    downloads.remove(|ours| ours == Ours::Trial);
    so(&left(&downloads)?, &files)?;
    downloads.remove(|ours| ours != Ours::Package);
    so(&left(&downloads)?, &[PACKAGE])?;
    downloads.remove(|_| true);
    so(&left(&downloads)?, &[])
}

/// The disk says whether two names are the same. So the same letters in another case are ours exactly where they are
/// the same file, and a new file of ours goes to no other one.
#[test]
fn the_disk_says_which_names_are_the_same() -> Tried {
    let around = tempfile::tempdir()?;
    let downloads = Downloads::of(&Folders::inside(around.path(), Build::Release));
    let open = downloads.make().map_err(|problem| problem.whole())?;
    let other = downloads.0.join(PART.to_uppercase());
    fs::write(&other, "other")?;
    let is_the_same = downloads.0.join(PART).exists();
    open.write(PART, "ours")
        .map_err(|problem| problem.whole())?;
    let found = fs::read(downloads.0.join(PART))?;
    if found != b"ours" || (!is_the_same && fs::read(&other)? != b"other") {
        return Err("it is another file".into());
    }
    open.remove(|_| true);
    if other.exists() == is_the_same {
        return Err(format!("the disk says {is_the_same}, and the app another thing").into());
    }
    Ok(())
}

/// A person can make a folder with any name. Ours are files.
#[test]
fn a_folder_with_the_name_of_a_file_stays() -> Tried {
    let around = tempfile::tempdir()?;
    let downloads = Downloads::of(&Folders::inside(around.path(), Build::Release));
    let open = downloads.make().map_err(|problem| problem.whole())?;
    let one = downloads.0.join(PACKAGE).join("one");
    fs::create_dir_all(downloads.0.join(PACKAGE))?;
    fs::write(&one, "one")?;
    open.remove(|_| true);
    fs::read(one)?;
    if open.write(PACKAGE, "ours").is_ok() || open.read(PACKAGE).is_ok() {
        return Err("a folder is no file".into());
    }
    Ok(())
}

/// Somebody else can still have one of our files open, or have made a link with a name of ours.
#[cfg(unix)]
#[test]
fn a_folder_that_was_open_to_others_loses_our_names_and_is_closed() -> Tried {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let around = tempfile::tempdir()?;
    let downloads = full(around.path())?;
    let theirs = downloads.0.join(THEIRS[0]);
    for (name, to) in [
        (VERSIONS, &*theirs),
        ("eu-wrensmith-update-trial-aaaaaa", around.path()),
    ] {
        let at = downloads.0.join(name);
        let _none = fs::remove_file(&at);
        symlink(to, at)?;
    }
    rights(&downloads, 0o775)?;
    if downloads.open().is_ok() {
        return Err("it trusts what others can change".into());
    }
    downloads.make().map_err(|problem| problem.whole())?;
    so(&left(&downloads)?, &[])?;
    let found = fs::metadata(&downloads.0)?.permissions().mode() & 0o777;
    so(&[format!("{found:o}")], &["700"])?;
    // Its own files stay the next time.
    fs::write(downloads.0.join(PACKAGE), "package")?;
    downloads.make().map_err(|problem| problem.whole())?;
    so(&left(&downloads)?, &[PACKAGE])
}
