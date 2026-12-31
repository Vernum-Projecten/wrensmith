// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Other disks, and folders of another user. Both need the rights of an administrator on Linux and Windows, so only
//! `cargo nextest run -p wrensmith_update --run-ignored only disks` runs them there.

use std::fs;

use wrensmith_test_disks::{Disk, Kind};
use wrensmith_update::{Problem, State, Step};

use crate::support::{Answer, NEW, OLD, World, failed};

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "it makes a disk")]
fn a_disk_in_the_place_of_the_folder_stays_as_it_is() -> Answer {
    let world = World::new()?;
    let folder = world.folders().cache().join("update");
    fs::create_dir_all(world.folders().cache())?;
    let disk = Disk::make(Kind::Usual, 40, &world.path().join("one.dmg"), &folder)?;
    let name = "eu-wrensmith-update-package.part";
    fs::write(folder.join(name), "theirs")?;
    for version in [OLD, NEW] {
        let data = world.folders().data().to_owned();
        fs::create_dir_all(&data)?;
        fs::write(data.join("updates.json"), r#"{"placing":"0.2.0"}"#)?;
        drop(world.start(version)?);
    }
    let app = world.start(OLD)?;
    assert!(matches!(app.updates.state(), State::Unknown));
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert!(
        matches!(&*problem, Problem::NotAFolder(at) if *at == folder),
        "{problem:?}"
    );
    assert_eq!(fs::read(folder.join(name))?, b"theirs");
    drop(disk);
    Ok(())
}

/// Such a disk has no letter, so its path stays inside the profile. Another user could change the script there.
#[cfg(windows)]
#[test]
#[ignore = "it makes a disk"]
fn a_disk_on_the_way_to_the_folder_is_refused() -> Answer {
    for is_the_cache in [false, true] {
        let world = World::new()?;
        let cache = world.folders().cache().to_owned();
        let own = cache.parent().ok_or("no folder")?;
        let place = if is_the_cache { cache.as_path() } else { own };
        fs::create_dir_all(place.parent().ok_or("no folder")?)?;
        let disk = Disk::make(Kind::Usual, 40, &world.path().join("one.dmg"), place)?;
        let (step, problem) = failed(world.start(OLD)?.fetch()?)?;
        assert_eq!(step, Step::Download);
        let folder = cache.join("update");
        assert!(
            matches!(&*problem, Problem::OutsideOfTheProfile(at) if *at == folder),
            "{problem:?}"
        );
        drop(disk);
    }
    Ok(())
}

/// The app never makes a disk there, so it is of a person.
#[cfg(unix)]
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "it makes a disk")]
fn a_disk_below_a_folder_of_ours_stays_as_it_is() -> Answer {
    let world = World::new()?;
    let folder = world.folders().cache().join("update");
    let place = folder.join("eu-wrensmith-update-trial-aB3dE9").join("disk");
    fs::create_dir_all(place.parent().ok_or("no folder")?)?;
    let _disk = Disk::make(Kind::Usual, 40, &world.path().join("one.dmg"), &place)?;
    fs::write(place.join("one"), "theirs")?;
    drop(world.start(OLD)?);
    assert_eq!(fs::read(place.join("one"))?, b"theirs");
    Ok(())
}

/// Such a disk says that everything is open to everybody, and Linux refuses to change that.
#[cfg(unix)]
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "it makes a disk")]
fn an_app_and_its_downloads_on_a_disk_without_rights_are_updated() -> Answer {
    let mut world = World::new()?;
    let place = world.path().join("disk");
    let disk = Disk::make(Kind::Fat, 80, &world.path().join("one.dmg"), &place)?;
    updates_on(&mut world, &place)?;
    drop(disk);
    Ok(())
}

/// A shared disk can be connected for the administrator, and open to everybody.
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_types,
    reason = "only the administrator connects a disk"
)]
#[test]
#[ignore = "it makes a disk"]
fn a_disk_that_gives_everything_to_the_administrator_is_updated_too() -> Answer {
    use std::os::unix::fs::MetadataExt as _;
    let mut world = World::new()?;
    let place = world.path().join("disk");
    let image = world.path().join("one.dmg");
    let disk = Disk::make(Kind::Fat, 80, &image, &place)?;
    let sudo = |words: &[&std::ffi::OsStr]| -> Answer {
        let done = std::process::Command::new("sudo")
            .arg("-n")
            .args(words)
            .status()?;
        assert!(done.success(), "{words:?}: {done:?}");
        Ok(())
    };
    sudo(&["umount".as_ref(), place.as_ref()])?;
    let options = "loop,uid=0,gid=0,umask=000";
    sudo(&[
        "mount".as_ref(),
        "-o".as_ref(),
        options.as_ref(),
        image.as_ref(),
        place.as_ref(),
    ])?;
    assert_eq!(fs::metadata(&place)?.uid(), 0);
    updates_on(&mut world, &place)?;
    drop(disk);
    Ok(())
}

/// Updates an app on this disk, after an update there that ended in the middle.
#[cfg(unix)]
fn updates_on(world: &mut World, place: &std::path::Path) -> Answer {
    use wrensmith_project::{Build, Folders};
    use wrensmith_update::Next;

    use crate::support::{App, setup};

    let around = place.join("Applications");
    fs::create_dir_all(&around)?;
    world.app = crate::package::app(&around, "0.1.0")?;
    let mut name = std::ffi::OsString::from(".");
    name.push(world.app.file_name().ok_or("no name")?);
    name.push(format!(
        ".update-{}-aB3dE9",
        rustix::process::getuid().as_raw()
    ));
    fs::create_dir_all(around.join(name).join("new"))?;
    let folders = Folders::inside(&place.join("app"), Build::Release);
    let app = App::open(setup(OLD, world.source(), folders, world.app.clone())?);
    assert_eq!(world.beside()?, Vec::<String>::new());
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    app.updates.put_in_place(Next::End)?;
    assert_eq!(world.installed()?, "0.2.0");
    assert_eq!(world.beside()?, Vec::<String>::new());
    Ok(())
}

/// Another user can make a folder with a name of ours where a whole group may write. Nothing in it becomes the app,
/// goes away or is trusted, also when everybody may change it.
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_types,
    reason = "only the administrator gives a folder to somebody else"
)]
#[test]
#[ignore = "it needs the administrator"]
fn folders_of_another_user_are_left_alone() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;

    use wrensmith_update::Asked;

    let world = World::new()?;
    let me = rustix::process::getuid().as_raw();
    let mut name = std::ffi::OsString::from(".");
    name.push(world.app.file_name().ok_or("no name")?);
    name.push(format!(".update-{me}-aB3dE9"));
    let beside = world.app.with_file_name(name);
    let downloads = world.folders().cache().join("update");
    let files = [
        beside.join("old"),
        downloads.join("eu-wrensmith-update-package.part"),
        downloads.join("eu-wrensmith-update-versions.json"),
    ];
    for folder in [&beside, &downloads] {
        fs::create_dir_all(folder)?;
    }
    for file in &files {
        fs::write(file, "theirs")?;
    }
    for folder in [&beside, &downloads] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o777))?;
        let given = std::process::Command::new("sudo")
            .args(["-n", "chown", "root"])
            .arg(folder)
            .status()?;
        assert!(given.success(), "{given:?}");
    }
    let away = world.path().join("away");
    fs::rename(&world.app, &away)?;
    drop(world.start(OLD)?);
    assert!(!world.app.exists(), "a file of another user became the app");
    fs::rename(&away, &world.app)?;
    let app = world.start(NEW)?;
    app.check(Asked::ByPerson)?;
    drop(app);
    let (step, problem) = failed(world.start(OLD)?.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert!(
        matches!(&*problem, Problem::NoFolder { folder, .. } if *folder == downloads),
        "{problem:?}"
    );
    for file in &files {
        assert_eq!(fs::read(file)?, b"theirs", "{}", file.display());
    }
    Ok(())
}
