// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::fs;

use wrensmith_project::Build;

use super::*;

type Tried = Result<(), Box<dyn Error>>;

const THEIRS: [&str; 5] = [
    "holiday/one",
    "Wrensmith.txt",
    "versions",
    "Wrensmith-notes/one",
    "my versions.json",
];

/// Has one of everything that is ours, and files and folders of a person beside it.
fn full(around: &Path) -> Result<Downloads, Box<dyn Error>> {
    let downloads = Downloads::of(&Folders::inside(around, Build::Release));
    let package = package_name();
    let ours = ["Wrensmith-aB3dE9/deep/one", &package, "Wrensmith.part"];
    let more = ["versions.json", "versions.json.minisig", "install.log"];
    for name in THEIRS.iter().chain(&ours).chain(&more) {
        let path = downloads.path().join(name);
        fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        fs::write(path, *name)?;
    }
    Ok(downloads)
}

/// Returns the names in the folder that are not of the person, after a look at every file of that one.
fn left(downloads: &Downloads) -> Result<Vec<String>, Box<dyn Error>> {
    for name in THEIRS {
        if fs::read(downloads.path().join(name))? != name.as_bytes() {
            return Err(format!("{name} is another one").into());
        }
    }
    let mut left = Vec::new();
    for entry in fs::read_dir(downloads.path())? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|name| format!("no text: {}", name.display()))?;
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
    if found == wanted {
        Ok(())
    } else {
        Err(format!("{found:?}, and not {wanted:?}").into())
    }
}

#[test]
fn only_what_has_a_name_of_ours_goes_away() -> Tried {
    let around = tempfile::tempdir()?;
    let downloads = full(around.path())?;
    let package = package_name();
    downloads.remove(|ours| ours == Ours::ForTheMoment);
    let files = [
        "Wrensmith.part",
        "install.log",
        "versions.json",
        "versions.json.minisig",
    ];
    let mut all = [&files[..], &[&package]].concat();
    all.sort_unstable();
    so(&left(&downloads)?, &all)?;
    downloads.remove(|ours| ours != Ours::Package);
    so(&left(&downloads)?, &[&package])?;
    downloads.remove_all();
    so(&left(&downloads)?, &[])
}

#[test]
fn a_folder_with_nothing_else_goes_away_too() -> Tried {
    let around = tempfile::tempdir()?;
    let downloads = Downloads::of(&Folders::inside(around.path(), Build::Release));
    downloads
        .make_private()
        .map_err(|problem| problem.whole())?;
    fs::write(downloads.package(), "package")?;
    downloads.remove_all();
    if downloads.path().exists() {
        return Err("it stays".into());
    }
    // Without the folder there is nothing to do.
    downloads.remove_all();
    Ok(())
}

/// We make no links, so one with a name of ours is not from us.
#[cfg(unix)]
#[test]
fn a_link_with_a_name_of_ours_stays() -> Tried {
    let around = tempfile::tempdir()?;
    let downloads = full(around.path())?;
    let links = ["Wrensmith-aaaaaa", "unpack.log"];
    for (name, to) in links.iter().zip(["holiday", "Wrensmith.txt"]) {
        std::os::unix::fs::symlink(to, downloads.path().join(name))?;
    }
    downloads.remove_all();
    so(&left(&downloads)?, &links)
}

/// Also a link with the name of a file that we write: it goes away, and what it leads to stays.
#[test]
fn an_old_file_is_replaced_and_not_written_to() -> Tried {
    let around = tempfile::tempdir()?;
    let (theirs, ours) = (around.path().join("theirs"), around.path().join("ours"));
    fs::write(&theirs, "theirs")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&theirs, &ours)?;
    #[cfg(windows)]
    fs::hard_link(&theirs, &ours)?;
    write(&ours, "ours")?;
    so(
        &[fs::read_to_string(&theirs)?, fs::read_to_string(&ours)?],
        &["theirs", "ours"],
    )
}

/// Somebody else can still have one of our files open.
#[cfg(unix)]
#[test]
fn a_folder_that_was_open_to_others_loses_our_files_and_is_closed() -> Tried {
    use std::os::unix::fs::PermissionsExt as _;
    let around = tempfile::tempdir()?;
    let downloads = full(around.path())?;
    fs::set_permissions(downloads.path(), fs::Permissions::from_mode(0o775))?;
    if downloads.kept().is_some() {
        return Err("it trusts a file that others can change".into());
    }
    downloads
        .make_private()
        .map_err(|problem| problem.whole())?;
    so(&left(&downloads)?, &[])?;
    let rights = fs::metadata(downloads.path())?.permissions().mode() & 0o777;
    so(&[format!("{rights:o}")], &["700"])?;
    // Its own files stay the next time.
    fs::write(downloads.package(), "package")?;
    downloads
        .make_private()
        .map_err(|problem| problem.whole())?;
    so(&left(&downloads)?, &[&package_name()])
}
