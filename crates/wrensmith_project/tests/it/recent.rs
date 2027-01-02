// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of projects that were opened last (DSK-5).

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use jiff::Timestamp;
use semver::Version;
use wrensmith_project::recent::{ProjectPlace, RecentFile, RecentProject};
use wrensmith_project::{Build, ChangeError, Folders, ListError, ProjectRoot};

use crate::{Outcome, link, waits_for_another_process, write};

struct Place {
    around: tempfile::TempDir,
    file: RecentFile,
}

impl Place {
    fn new() -> std::io::Result<Self> {
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        Ok(Self {
            file: RecentFile::new(&folders),
            around,
        })
    }

    fn project(&self, name: &str) -> Result<ProjectRoot, Box<dyn std::error::Error>> {
        let folder = self.around.path().join(name);
        write(&folder.join("Cargo.toml"), "")?;
        Ok(ProjectRoot::open(folder)?)
    }

    fn open(&self, name: &str, second: i64) -> Outcome {
        let project = self.project(name)?;
        let now = Timestamp::from_second(second)?;
        self.file.opened(&project, name, name, now)?;
        Ok(())
    }

    fn names(&self) -> Result<Vec<String>, ListError> {
        let list = self.file.read()?;
        Ok(list
            .into_iter()
            .map(|project| project.name.into_raw())
            .collect())
    }

    fn stored(&self) -> PathBuf {
        self.around.path().join("app/data/recent.toml")
    }
}

#[test]
fn the_project_that_was_opened_last_stands_first() -> Outcome {
    let place = Place::new()?;
    assert_eq!(place.names()?, Vec::<String>::new());
    for (name, second) in [("one", 100), ("two", 200), ("three", 300), ("one", 50)] {
        place.open(name, second)?;
    }
    // The clock went back before the last one, and it is still the last.
    assert_eq!(place.names()?, ["one", "three", "two"]);
    let first = place.file.read()?.into_iter().next().ok_or("no project")?;
    assert_eq!(first.opened, Some(Timestamp::from_second(50)?));
    place.file.remove(first.folder.raw())?;
    assert_eq!(place.names()?, ["three", "two"]);
    assert!(place.around.path().join("one/Cargo.toml").exists());
    Ok(())
}

#[test]
fn one_folder_has_one_entry_however_it_is_opened() -> Outcome {
    let place = Place::new()?;
    place.open("game", 1)?;
    let other = place.around.path().join("GAME");
    link(
        &place.around.path().join("game"),
        &place.around.path().join("way"),
    )?;
    let mut ways = vec![place.around.path().join("way")];
    // Only where the system sees no difference between large and small letters.
    ways.extend(other.exists().then_some(other));
    for way in ways {
        let project = ProjectRoot::open(&way)?;
        place
            .file
            .opened(&project, "game", "game", Timestamp::UNIX_EPOCH)?;
        assert_eq!(place.names()?, ["game"], "{}", way.display());
    }
    Ok(())
}

/// Someone gives the folder above another name, and leaves a link at the old place.
#[test]
fn a_folder_that_is_reached_in_a_new_way_keeps_one_entry() -> Outcome {
    let place = Place::new()?;
    let (old, new) = (
        place.around.path().join("old"),
        place.around.path().join("new"),
    );
    fs::create_dir_all(old.join("game"))?;
    for way in [&old, &new] {
        let project = ProjectRoot::open(way.join("game"))?;
        place
            .file
            .opened(&project, "game", "game", Timestamp::UNIX_EPOCH)?;
        if way == &old {
            fs::rename(&old, &new)?;
            link(&new, &old)?;
        }
    }
    assert_eq!(place.names()?, ["game"]);
    Ok(())
}

/// The form of version 1. Another form gets the next number.
#[test]
fn the_first_version_of_the_file_is_read_and_written() -> Outcome {
    let place = Place::new()?;
    place.open("game", 1_798_625_702)?;
    let project = place.project("game")?;
    let folder = wrensmith_project::readable(project.folder()).into_owned();
    let folder = toml_edit::value(folder.to_string_lossy().into_owned()).to_string();
    let expected = format!(
        "version = 1\n\n[[project]]\nfolder = {}\nname = \"game\"\nopened = 2026-12-30T10:15:02Z\n",
        folder.trim()
    );
    assert_eq!(fs::read_to_string(place.stored())?, expected);
    Ok(())
}

#[test]
fn a_project_that_was_made_here_stays_so_after_it_opens_again() -> Outcome {
    let place = Place::new()?;
    let project = place.project("mine")?;
    let now = Timestamp::UNIX_EPOCH;
    place.file.made(&project, "mine", "mine", now)?;
    place.open("other", 1)?;
    place.open("mine", 2)?;
    let made = place.file.read()?.into_iter();
    let made: Vec<_> = made
        .map(|it| (it.name.into_raw(), it.is_made_here))
        .collect();
    assert_eq!(
        made,
        [("mine".to_owned(), true), ("other".to_owned(), false)]
    );
    Ok(())
}

#[test]
fn only_the_last_made_project_counts_when_an_older_one_opens() -> Outcome {
    let place = Place::new()?;
    let (first, last) = (place.project("first")?, place.project("last")?);
    let now = Timestamp::UNIX_EPOCH;
    place.file.made(&first, "first", "first", now)?;
    place.file.made(&last, "last", "last", now)?;
    place.open("first", 1)?;
    let made = place.file.read()?.into_iter();
    let made: Vec<_> = made
        .map(|it| (it.name.into_raw(), it.is_made_here))
        .collect();
    assert_eq!(
        made,
        [("first".to_owned(), false), ("last".to_owned(), true)]
    );
    Ok(())
}

#[test]
fn an_entry_that_makes_no_sense_is_left_out() -> Outcome {
    let place = Place::new()?;
    let text =
        "[[project]]\nname = \"no folder\"\n[[project]]\nfolder = \"/games/dunes\"\nopened = 3\n";
    write(&place.stored(), text)?;
    let expected = RecentProject {
        folder: Path::new("/games/dunes").into(),
        name: "dunes".into(),
        package: "dunes".into(),
        opened: None,
        is_made_here: false,
    };
    assert_eq!(place.file.read()?, [expected]);
    fs::write(place.stored(), "project = 3")?;
    assert_eq!(place.names()?, Vec::<String>::new());
    fs::write(place.stored(), "broken = ")?;
    assert!(matches!(place.file.read(), Err(ListError::Broken { .. })));
    place.open("game", 1)?;
    assert_eq!(place.names()?, ["game"]);
    fs::write(place.stored(), "version = 9")?;
    assert!(matches!(place.file.read(), Err(ListError::Newer { .. })));
    let game = place.project("game")?;
    let refused = place
        .file
        .opened(&game, "game", "game", Timestamp::UNIX_EPOCH);
    assert!(matches!(refused, Err(ChangeError::Newer { .. })));
    Ok(())
}

#[test]
fn a_hundred_projects_are_kept() -> Outcome {
    let place = Place::new()?;
    let text: Vec<String> = (0..150)
        .map(|number| {
            format!(
                "[[project]]
folder = \"/games/{number}\"
"
            )
        })
        .collect();
    write(&place.stored(), &text.concat())?;
    place.open("new", 1)?;
    let names = place.names()?;
    assert_eq!(names.len(), 100);
    assert_eq!(names.first().map(String::as_str), Some("new"));
    assert_eq!(names.get(1).map(String::as_str), Some("149"));
    Ok(())
}

#[test]
fn a_project_says_whether_it_is_there() -> Outcome {
    let place = Place::new()?;
    let look = |folder: &Path| {
        let project = RecentProject {
            folder: folder.into(),
            name: "".into(),
            package: "".into(),
            opened: None,
            is_made_here: false,
        };
        project.place()
    };
    let game = place.project("game")?;
    assert_eq!(look(game.folder()), ProjectPlace::Present);
    fs::remove_file(game.folder().join("Cargo.toml"))?;
    assert_eq!(look(game.folder()), ProjectPlace::NoProject);
    fs::remove_dir(game.folder())?;
    assert_eq!(look(game.folder()), ProjectPlace::Gone);
    let away = if cfg!(windows) {
        // The last letter that is free, because a computer has its disks at the start.
        let free = ('D'..='Z').rev().map(|letter| format!("{letter}:\\"));
        let free = free.into_iter().find(|disk| !Path::new(disk).exists());
        format!("{}game", free.ok_or("every letter is in use")?)
    } else if cfg!(target_os = "macos") {
        "/Volumes/no-such-disk/game".to_owned()
    } else {
        "/run/media/ann/no-such-disk/game".to_owned()
    };
    assert_eq!(look(Path::new(&away)), ProjectPlace::DiskMissing);
    Ok(())
}

#[test]
fn two_windows_that_write_at_once_lose_nothing() -> Outcome {
    let place = Place::new()?;
    let projects: Vec<ProjectRoot> = (0..24)
        .map(|number| place.project(&format!("game-{number}")))
        .collect::<Result<_, _>>()?;
    let folders = Folders::inside(&place.around.path().join("app"), Build::Release);
    thread::scope(|scope| {
        for part in projects.chunks(6) {
            let folders = &folders;
            scope.spawn(move || {
                let file = RecentFile::new(folders);
                for project in part {
                    let opened = file.opened(project, "game", "game", Timestamp::UNIX_EPOCH);
                    assert!(opened.is_ok(), "{opened:?}");
                }
            });
        }
    });
    assert_eq!(place.names()?.len(), 24);
    Ok(())
}

#[test]
fn a_change_waits_for_another_app() -> Outcome {
    let place = Place::new()?;
    let game = place.project("game")?;
    let app = place.around.path().join("app");
    waits_for_another_process(&app, || {
        drop(
            place
                .file
                .opened(&game, "game", "game", Timestamp::UNIX_EPOCH),
        );
    })?;
    assert_eq!(place.names()?, ["game"]);
    Ok(())
}

#[test]
fn a_library_that_a_person_does_not_want_is_remembered_for_its_project() -> Outcome {
    let place = Place::new()?;
    let (island, herd) = (place.project("island")?, place.project("herd")?);
    let version = Version::new(0, 2, 0);
    place.file.refuse_library(&island, &version)?;
    assert_eq!(place.names()?, Vec::<String>::new(), "it adds no project");
    assert_eq!(place.file.refused_library(&island), None);
    place.open("island", 1)?;
    place.open("herd", 2)?;
    place.file.refuse_library(&island, &version)?;
    place.open("island", 3)?;
    assert_eq!(place.file.refused_library(&island), Some(version));
    assert_eq!(place.file.refused_library(&herd), None);
    assert_eq!(place.names()?, ["island", "herd"]);
    Ok(())
}
