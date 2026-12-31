// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A program swaps the folder of a project all the time while we read and save.

use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_project::trust::FolderMark;
use wrensmith_project::{
    Access, Kind, PathError, ProjectRoot, SaveError, Saving, WrongFolder, save_in_project,
};

type Outcome = Result<(), Box<dyn Error>>;

const OTHER: &str = "the other one";

fn make(folder: &Path, text: &str) -> io::Result<()> {
    fs::create_dir_all(folder.join("assets"))?;
    fs::write(folder.join("assets/a.bsn"), text)?;
    fs::write(folder.join("assets").join(text), "")
}

fn trusted(folder: &Path) -> Result<ProjectRoot, Box<dyn Error>> {
    let root = ProjectRoot::open(folder)?;
    let mark = FolderMark::of(root.folder(), false).ok_or("a folder without a mark")?;
    Ok(root.trusted(mark)?)
}

/// Puts one folder after the other in the place, until it is told to stop.
fn swap_all_the_time(place: &Path, ours: &Path, other: &Path, stop: &AtomicBool) -> usize {
    let mut swaps = 0;
    let mut here = ours;
    while !stop.load(Ordering::Relaxed) {
        let next = if here == ours { other } else { ours };
        // Windows refuses while a file in it is open. Then it tries again.
        if fs::rename(place, here).is_ok() {
            while fs::rename(next, place).is_err() {
                thread::yield_now();
            }
            here = next;
            swaps += 1;
        }
        thread::yield_now();
    }
    while here != ours && fs::rename(place, here).is_err() {}
    while here != ours && fs::rename(ours, place).is_err() {}
    swaps
}

#[test]
fn nothing_is_read_or_written_in_a_folder_that_takes_the_place() -> Outcome {
    let around = tempfile::tempdir()?;
    let around = around.path().canonicalize()?;
    let (place, ours, other) = (
        around.join("game"),
        around.join("ours"),
        around.join("other"),
    );
    make(&place, "ours 0")?;
    make(&other, OTHER)?;
    let project = trusted(&place)?;
    let file = project.resolve("assets/a.bsn")?;
    let folder = project.resolve("assets")?;
    let stop = AtomicBool::new(false);
    let (mut saves, mut reads, mut lists, mut refused) = (0, 0, 0, 0);
    let mut newest = "ours 0".to_owned();
    let swaps = thread::scope(|scope| -> Result<usize, Box<dyn Error>> {
        let swapper = scope.spawn(|| swap_all_the_time(&place, &ours, &other, &stop));
        let end = Instant::now() + Duration::from_secs(60);
        let mut work = || -> Outcome {
            for turn in 1_u32.. {
                let is_enough = saves > 50 && reads > 50 && lists > 50 && refused > 50;
                if is_enough || Instant::now() > end {
                    break;
                }
                let text = format!("ours {turn}");
                let look = || Ok::<_, SaveError>(true);
                match save_in_project(&file, text.as_bytes(), Access::LikeOtherFiles, look) {
                    Ok(Saving::Saved) => {
                        saves += 1;
                        newest = text;
                    }
                    Ok(Saving::Stopped) => return Err("nobody stopped it".into()),
                    Err(SaveError::Lookup { source, .. }) if WrongFolder::of(&source).is_some() => {
                        refused += 1;
                    }
                    Err(_) => {}
                }
                if let Ok(found) = file.open().and_then(io::read_to_string) {
                    reads += 1;
                    if found != newest {
                        return Err(format!("read {found} and not {newest}").into());
                    }
                }
                if let Ok(names) = folder.names() {
                    lists += 1;
                    if names.iter().any(|name| name == OTHER) {
                        return Err("listed the other folder".into());
                    }
                }
            }
            Ok(())
        };
        let worked = work();
        stop.store(true, Ordering::Relaxed);
        let swaps = swapper.join().map_err(|_panic| "the swapper ended")?;
        worked.map(|()| swaps)
    })?;
    println!("{swaps} swaps, {saves} saves, {reads} reads, {lists} lists, {refused} refused");
    if fs::read_to_string(other.join("assets/a.bsn"))? != OTHER
        || fs::read_dir(other.join("assets"))?.count() != 2
    {
        return Err("something was written in the other folder".into());
    }
    if fs::read_to_string(place.join("assets/a.bsn"))? != newest {
        return Err("the last save is not in our folder".into());
    }
    if [swaps, saves, reads, lists, refused].contains(&0) {
        return Err("it tried too little".into());
    }
    Ok(())
}

#[test]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
fn another_folder_is_refused_and_ours_works_again() -> Outcome {
    let around = tempfile::tempdir()?;
    let (place, ours) = (around.path().join("game"), around.path().join("ours"));
    make(&place, "ours")?;
    let project = trusted(&place)?;
    let file = project.resolve("assets/a.bsn")?;
    assert_eq!(file.about()?.kind, Kind::File);
    fs::rename(&place, &ours)?;
    let away = file.open().expect_err("the folder is away");
    assert_eq!(WrongFolder::of(&away), Some(WrongFolder::Away));
    assert_eq!(project.take_seen(), [WrongFolder::Away]);
    assert!(
        file.open().is_err() && project.take_seen().is_empty(),
        "told once"
    );
    // It is told each time that the folder goes, also when it came back in between.
    for _ in 0..2 {
        fs::rename(&ours, &place)?;
        assert_eq!(io::read_to_string(file.open()?)?, "ours");
        fs::rename(&place, &ours)?;
        assert!(file.open().is_err());
        assert_eq!(project.take_seen(), [WrongFolder::Away], "away again");
    }
    make(&place, OTHER)?;
    for error in [
        file.open().map(drop),
        file.about().map(drop),
        project.resolve("assets")?.names().map(drop),
    ] {
        let error = error.expect_err("another folder");
        assert_eq!(WrongFolder::of(&error), Some(WrongFolder::Another));
    }
    // The other folder has no such file, and that is not the reason.
    fs::remove_dir_all(place.join("assets"))?;
    fs::write(place.join("assets"), "")?;
    match project.resolve("assets/a.bsn") {
        Err(PathError::Lookup { source, .. }) => assert!(WrongFolder::of(&source).is_some()),
        Ok(found) => assert!(
            found
                .open()
                .is_err_and(|error| WrongFolder::of(&error).is_some())
        ),
        Err(error) => return Err(error.into()),
    }
    fs::remove_dir_all(&place)?;
    fs::rename(&ours, &place)?;
    assert_eq!(io::read_to_string(file.open()?)?, "ours");
    assert_eq!(
        project.take_seen(),
        [WrongFolder::Another],
        "also when it is back"
    );
    assert_eq!(project.take_seen(), [], "told once");
    Ok(())
}

/// The person can give the rights back, so this is another answer than a folder that is away.
#[cfg(unix)]
#[test]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
fn a_folder_without_rights_is_not_away() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;

    let around = tempfile::tempdir()?;
    let place = around.path().join("game");
    make(&place, "ours")?;
    let project = trusted(&place)?;
    let file = project.resolve("assets/a.bsn")?;
    fs::set_permissions(&place, fs::Permissions::from_mode(0o000))?;
    let opened = file.open();
    // The administrator may look everywhere, and some containers run tests as one.
    let is_refused = fs::read_dir(&place).is_err();
    fs::set_permissions(&place, fs::Permissions::from_mode(0o755))?;
    if is_refused {
        let error = opened.expect_err("a closed folder");
        assert_eq!(WrongFolder::of(&error), None);
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(project.take_seen(), []);
    }
    assert_eq!(io::read_to_string(file.open()?)?, "ours");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_save_fails_when_its_folder_moves_away_in_the_project() -> Outcome {
    let around = tempfile::tempdir()?;
    let place = around.path().canonicalize()?.join("game");
    make(&place, "ours")?;
    let project = trusted(&place)?;
    let file = project.resolve("assets/a.bsn")?;
    let look = || {
        // Git does this when somebody goes to another branch.
        let moved = fs::rename(place.join("assets"), place.join("moved"));
        moved.and_then(|()| make(&place, "ours")).is_ok()
    };
    let look = || Ok::<_, SaveError>(look());
    let saved = save_in_project(&file, b"new", Access::LikeOtherFiles, look);
    if !matches!(saved, Err(SaveError::Replace { .. })) {
        return Err(format!("{saved:?}").into());
    }
    if fs::read_to_string(place.join("assets/a.bsn"))? != "ours" {
        return Err("the old file is gone".into());
    }
    Ok(())
}

/// Some file systems take no name with more than 255 bytes, and the new file has a longer one for a moment.
#[test]
fn a_file_with_a_long_name_is_saved() -> Outcome {
    let around = tempfile::tempdir()?;
    let place = around.path().join("game");
    make(&place, "ours")?;
    let file = trusted(&place)?.resolve(format!("{}.bsn", "a".repeat(229)))?;
    let look = || Ok::<_, SaveError>(true);
    save_in_project(&file, b"new", Access::LikeOtherFiles, look)?;
    if io::read_to_string(file.open()?)? != "new" {
        return Err("another text".into());
    }
    Ok(())
}

/// A save hides nothing of this, and only a power cut would show it.
#[cfg(unix)]
#[test]
fn the_folder_of_a_save_can_be_flushed() -> Outcome {
    let around = tempfile::tempdir()?;
    let place = around.path().join("game");
    make(&place, "ours")?;
    let folder = trusted(&place)?.resolve("assets/a.bsn")?.enter_to_write()?;
    let folder = folder.ok_or("a project with a mark")?;
    folder
        .make_folder("assets".as_ref())?
        .to_flush()?
        .sync_all()?;
    Ok(())
}

/// The share with the whole disk is on every Windows, for people who may administer it.
#[cfg(windows)]
#[test]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
fn a_project_on_a_network_share_is_read_and_saved() -> Outcome {
    let around = tempfile::tempdir()?;
    let place = around.path().join("game");
    make(&place, "ours")?;
    let local = place.to_str().ok_or("a path in Unicode")?;
    let (disk, rest) = local.split_once(':').ok_or("a path with a letter")?;
    let share = format!(r"\\localhost\{disk}${rest}");
    if fs::read_dir(&share).is_err() && std::env::var_os("CI").is_none() {
        println!("not tried, because this user may not use the share");
        return Ok(());
    }
    let project = trusted(Path::new(&share))?;
    let look = || Ok::<_, SaveError>(true);
    for name in ["assets/a.bsn", "assets/new/deeper/b.bsn", "c.bsn"] {
        let file = project.resolve(name)?;
        for text in ["one", "two"] {
            save_in_project(&file, text.as_bytes(), Access::LikeOtherFiles, look)?;
            assert_eq!(io::read_to_string(file.open()?)?, text, "{name}");
        }
        assert_eq!(fs::read_to_string(place.join(name))?, "two", "{name}");
    }
    let names = |folder: &str| -> Result<Vec<_>, Box<dyn Error>> {
        let mut names = project.resolve(folder)?.names()?;
        names.sort();
        Ok(names)
    };
    // Nothing of a save stays.
    assert_eq!(names("assets")?, ["a.bsn", "new", "ours"]);
    assert_eq!(names("assets/new/deeper")?, ["b.bsn"]);
    assert_eq!(names("")?, ["assets", "c.bsn"]);
    Ok(())
}
