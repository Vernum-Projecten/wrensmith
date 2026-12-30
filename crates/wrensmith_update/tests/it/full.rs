// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A disk that is full. macOS lets everybody make a small one. On Linux and Windows CI makes it, and
//! gives its place in `WRENSMITH_SMALL_DISK`.

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use wrensmith_project::{Build, Folders};
use wrensmith_update::{Problem, State, Step};

use crate::package::{self, SIZE};
use crate::support::{Answer, App, OLD, World, failed, setup};

const VARIABLE: &str = "WRENSMITH_SMALL_DISK";

/// A small disk. The one that the test made goes away with this value.
struct Disk {
    place: PathBuf,
    #[cfg(target_os = "macos")]
    _folder: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl Disk {
    fn find() -> Result<Option<Self>, Box<dyn std::error::Error>> {
        use crate::package::macos::tool;
        let folder = tempfile::tempdir()?;
        let text = |name: &str| folder.path().join(name).display().to_string();
        let (image, place) = (text("disk.dmg"), text("disk"));
        fs::create_dir_all(&place)?;
        tool(
            "hdiutil",
            &[
                "create", "-quiet", "-size", "40m", "-fs", "HFS+", "-volname", "small", &image,
            ],
        )?;
        tool(
            "hdiutil",
            &[
                "attach",
                "-quiet",
                "-nobrowse",
                "-mountpoint",
                &place,
                &image,
            ],
        )?;
        Ok(Some(Self {
            place: place.into(),
            _folder: folder,
        }))
    }
}

#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        let place = self.place.display().to_string();
        drop(package::macos::tool(
            "hdiutil",
            &["detach", "-quiet", "-force", &place],
        ));
    }
}

#[cfg(not(target_os = "macos"))]
impl Disk {
    fn find() -> Result<Option<Self>, Box<dyn std::error::Error>> {
        match std::env::var_os(VARIABLE) {
            Some(place) => Ok(Some(Self {
                place: place.into(),
            })),
            None if std::env::var_os("CI").is_some() => {
                Err(format!("{VARIABLE} is missing").into())
            }
            None => Ok(None),
        }
    }
}

/// Fills the disk until so many bytes are left.
fn fill(disk: &Path, left: usize) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = disk.join("filler");
    let mut file = File::create(&path)?;
    let piece = vec![7; 256 * 1024];
    let mut length = 0_u64;
    loop {
        match file.write_all(&piece).and_then(|()| file.sync_all()) {
            Ok(()) => length += u64::try_from(piece.len())?,
            Err(error) if error.kind() == ErrorKind::StorageFull => break,
            Err(error) => return Err(error.into()),
        }
    }
    file.set_len(length.saturating_sub(u64::try_from(left)?))?;
    file.sync_all()?;
    Ok(path)
}

#[test]
fn a_full_disk_is_named_and_the_app_stays_whole() -> Answer {
    let Some(disk) = Disk::find()? else {
        eprintln!("not tested: {VARIABLE} does not name a small disk");
        return Ok(());
    };
    // The download does not fit.
    let world = World::new()?;
    let filler = fill(&disk.place, SIZE.div_ceil(2))?;
    let folders = Folders::inside(&disk.place.join("app"), Build::Release);
    let app = App::open(setup(OLD, world.source(), folders, world.app.clone())?);
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert!(matches!(*problem, Problem::DiskFull(_)), "{problem:?}");
    assert_eq!(world.installed()?, "0.1.0");
    // With room again, the same app goes on.
    fs::remove_file(&filler)?;
    app.updates.download();
    let state = app.rest()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    drop(app);
    fs::remove_dir_all(disk.place.join("app"))?;
    if cfg!(windows) {
        return Ok(());
    }

    // The new app does not fit beside the old one.
    let mut world = World::new()?;
    let place = disk.place.join("Applications");
    fs::create_dir_all(&place)?;
    world.app = package::app(&place, "0.1.0")?;
    let filler = fill(&disk.place, SIZE.div_ceil(2))?;
    let app = world.start(OLD)?;
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Prepare);
    assert!(matches!(*problem, Problem::DiskFull(_)), "{problem:?}");
    assert_eq!(world.installed()?, "0.1.0");
    assert_eq!(world.beside()?, Vec::<String>::new());
    fs::remove_file(filler)?;
    fs::remove_dir_all(place)?;
    Ok(())
}
