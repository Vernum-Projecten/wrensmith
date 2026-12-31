// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A disk that is full.

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use wrensmith_project::{Build, Folders};
use wrensmith_update::{Problem, State, Step};

use crate::disk::{Disk, VARIABLE};
use crate::package::{self, SIZE};
use crate::support::{Answer, App, OLD, World, failed, setup};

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

/// Names what could not go away. The system itself only says that somebody holds it.
fn remove(path: &Path) -> Answer {
    let done = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    done.map_err(|error| format!("{} stays: {error}", path.display()).into())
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
    remove(&filler)?;
    app.updates.download();
    let state = app.rest()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    drop(app);
    remove(&disk.place.join("app"))?;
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
    remove(&filler)?;
    remove(&place)?;
    Ok(())
}
