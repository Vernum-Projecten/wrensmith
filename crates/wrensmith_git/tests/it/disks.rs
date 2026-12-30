// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks that are full, and folders of a project that lie on another one. Only macOS lets a person without
//! more rights make a disk, so these run there.

use std::error::Error;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use wrensmith_git::{ChosenLines, NextStep, Problem};

use crate::support::{Answer, App, Game, problem, quiet, throw, whole};
use crate::throwing::Everything;

/// A small disk of its own. It goes away with this value.
struct Disk(PathBuf);

impl Disk {
    fn at(app: &App, place: &Path, kind: &str) -> Result<Self, Box<dyn Error>> {
        let image = app.path("disk.dmg");
        fs::create_dir_all(place)?;
        let image = image.display().to_string();
        let words = [
            "create", "-quiet", "-size", "8m", "-fs", kind, "-volname", "small",
        ];
        hdiutil(&[&words[..], &[&image]].concat())?;
        let place = place.canonicalize()?;
        let mount = ["attach", "-quiet", "-nobrowse", "-mountpoint"];
        hdiutil(&[&mount[..], &[&place.display().to_string(), &image]].concat())?;
        Ok(Self(place))
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        drop(hdiutil(&[
            "detach",
            "-quiet",
            "-force",
            &self.0.display().to_string(),
        ]));
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "the test itself makes a disk, and is not the app"
)]
fn hdiutil(words: &[&str]) -> Answer {
    let status = std::process::Command::new("hdiutil").args(words).status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("hdiutil {words:?}: {status}").into())
}

#[test]
fn a_folder_on_another_disk_says_so() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let _disk = Disk::at(&app, &game.folder.join("levels"), "HFS+")?;
    game.write(".gitignore", ".*\n")?;
    game.write("levels/one", "one\n")?;
    game.save("A level")?;
    game.write("levels/one", "two\n")?;
    game.write("src/main.rs", "changed\n")?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["src/main.rs", "levels/one"])?;
    let thrown = problem(throw(&repository, &what, false, &Everything))?;
    assert!(
        matches!(&thrown, Problem::OnAnotherDisk(files) if files.len() == 1),
        "{thrown:?}"
    );
    assert_eq!(game.read("levels/one")?, "two\n");
    assert_eq!(game.read("src/main.rs")?, "changed\n");
    // A file that only comes back has the same problem.
    fs::remove_file(game.folder.join("levels/one"))?;
    let what = whole(&repository.state(&quiet())?, &["levels/one"])?;
    let thrown = problem(throw(&repository, &what, false, &Everything))?;
    assert!(matches!(thrown, Problem::OnAnotherDisk(_)), "{thrown:?}");
    Ok(())
}

#[test]
fn a_full_disk_says_so_and_changes_nothing() -> Answer {
    let app = App::new()?;
    let place = app.path("game");
    let _disk = Disk::at(&app, &place, "HFS+")?;
    app.git(&place, &["init", "--quiet"])?;
    let game = Game {
        app: &app,
        folder: place,
    };
    let large = "0123456789abcde\n".repeat(60_000);
    game.write("large", &large)?;
    game.write("lines", "a\nb\n".repeat(20_000))?;
    game.save("Before")?;
    game.write("large", "small\n")?;
    game.write("lines", format!("A\n{}", "a\nb\n".repeat(20_000)))?;
    let repository = game.open()?;
    let state = repository.state(&quiet())?;
    let whole = whole(&state, &["large"])?;
    let changes = crate::changes::changes_of(&repository, "lines")?;
    let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
    lines.choose_part(0, true);
    let lines = vec![wrensmith_git::Choice::Lines(lines)];
    // Some room is left for Git itself, and not enough for the files.
    for (what, room) in [(&whole, 300_000), (&lines, 40_000), (&whole, 0)] {
        let filler = game.folder.join(".git/filler");
        fill(&filler, room)?;
        let thrown = problem(throw(&repository, what, false, &Everything))?;
        assert!(matches!(thrown, Problem::DiskFull), "{room}: {thrown:?}");
        assert_eq!(thrown.next_step(), NextStep::MakeRoom);
        fs::remove_file(&filler)?;
        assert_eq!(game.read("large")?, "small\n");
        assert!(game.read("lines")?.starts_with("A\n"));
    }
    throw(&repository, &whole, false, &Everything)?;
    assert_eq!(game.read("large")?, large);
    Ok(())
}

/// Fills the disk up to so many bytes.
fn fill(filler: &Path, room: u64) -> std::io::Result<()> {
    let mut file = fs::File::create(filler)?;
    for size in [65_536, 512] {
        while file
            .write_all(&vec![7; size])
            .and_then(|()| file.sync_data())
            .is_ok()
        {}
    }
    let length = file.metadata()?.len();
    file.set_len(length.saturating_sub(room))?;
    file.sync_all()
}

/// Such a disk has no attributes, no second names and no move that spares another file.
#[test]
fn files_come_back_on_a_disk_with_few_abilities() -> Answer {
    let app = App::new()?;
    let place = app.path("game");
    let _disk = Disk::at(&app, &place, "ExFAT")?;
    app.git(&place, &["init", "--quiet"])?;
    let game = Game {
        app: &app,
        folder: place,
    };
    game.write("known", "old\n")?;
    game.save("Before")?;
    game.write("level/new", "mine\n")?;
    let (repository, left) = crate::throwing::left_with(&game, "level/new")?;
    let names: Vec<String> = left.files.iter().map(ToString::to_string).collect();
    assert_eq!(names, ["level/new"]);
    game.write("level/new", "newer\n")?;
    assert_eq!(repository.put_back(&left, &quiet())?.len(), 1);
    assert_eq!(game.read("level/new")?, "newer\n");
    fs::remove_file(game.folder.join("level/new"))?;
    assert_eq!(repository.put_back(&left, &quiet())?, []);
    assert_eq!(game.read("level/new")?, "mine\n");
    assert!(!left.folder.exists());
    assert_eq!(app.notes()?, 0);
    Ok(())
}
