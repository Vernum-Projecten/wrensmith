// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app is really killed while it throws files away or puts them back. No work is lost.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use crate::support::{Answer, App, Game, quiet, throw, until_git_is_gone};
use crate::throwing::Everything;

const COMPUTER: &str = "WRENSMITH_KILLED_ON";
const DOES: &str = "WRENSMITH_KILLED_WHILE";
/// So many files, that a kill lands between two of them.
const FILES: usize = 200;

/// When the app is killed.
#[derive(Clone, Copy, Debug)]
enum Moment {
    /// Our folder has this.
    OurFolderHas(&'static str),
    /// Our folder is gone.
    OurFolderIsGone,
    /// This file left its place.
    Gone(usize),
    /// This file is in its place.
    There(usize),
    /// The version of the last commit is in its place.
    Old(usize),
}

impl Moment {
    fn is_here(self, folder: &Path) -> bool {
        let file = |number| folder.join(name(number)).symlink_metadata().is_ok();
        match self {
            Self::OurFolderHas(part) => ours(folder).is_some_and(|ours| ours.join(part).exists()),
            Self::OurFolderIsGone => ours(folder).is_none(),
            Self::Gone(number) => !file(number),
            Self::There(number) => file(number),
            Self::Old(number) => {
                fs::read(folder.join(name(number))).is_ok_and(|text| text == b"old\n")
            }
        }
    }
}

fn name(number: usize) -> String {
    format!("work/{number:03}")
}

fn ours(folder: &Path) -> Option<PathBuf> {
    let mut entries = folder.read_dir().ok()?.flatten();
    let ours = |name: &std::ffi::OsStr| name.to_string_lossy().starts_with(".wrensmith-thrown");
    entries
        .find(|entry| ours(&entry.file_name()))
        .map(|entry| entry.path())
}

/// Makes many changed files, and one that says how Git treats the others.
fn changed(app: &App) -> Result<Game<'_>, Box<dyn Error>> {
    let game = app.game()?;
    for number in (0..FILES).step_by(2) {
        game.write(name(number), "old\n")?;
    }
    game.write(".gitattributes", "# old\n")?;
    game.save("Before")?;
    for number in 0..FILES {
        game.write(name(number), format!("work {number}\n"))?;
    }
    game.write(".gitattributes", "# work\n")?;
    Ok(game)
}

/// It is the app, in a program of its own. Without the variables it does nothing.
#[test]
fn the_app_that_is_killed() -> Answer {
    let Some(computer) = std::env::var_os(COMPUTER) else {
        return Ok(());
    };
    let app = App::again(computer.into());
    let game = Game {
        app: &app,
        folder: app.path("game"),
    };
    let repository = game.open()?;
    let state = repository.state(&quiet())?;
    app.write("begins", "")?;
    if std::env::var_os(DOES).is_some_and(|does| does == "back") {
        for left in &state.left_behind {
            repository.put_back(left, &quiet())?;
        }
    } else {
        let files = state.files.iter();
        let what: Vec<_> = files
            .map(|file| wrensmith_git::Choice::Whole(file.path.clone()))
            .collect();
        throw(&repository, &what, false, &Everything)?;
    }
    Ok(())
}

/// Starts the app, kills it in this moment, and says whether it was still at work.
#[expect(
    clippy::disallowed_types,
    reason = "the test itself starts the app, to kill it"
)]
fn kill(app: &App, folder: &Path, does: &str, moment: Moment) -> Result<bool, Box<dyn Error>> {
    drop(fs::remove_file(app.path("begins")));
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "killed::the_app_that_is_killed"])
        .env(COMPUTER, app.path(""))
        .env(DOES, does)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let begins = app.path("begins");
    let start = Instant::now();
    let mut has_ended = false;
    while !(has_ended || begins.exists() && moment.is_here(folder)) {
        has_ended = child.try_wait()?.is_some();
        if start.elapsed() > Duration::from_mins(2) {
            child.kill()?;
            return Err(format!("{moment:?} never came").into());
        }
        thread::yield_now();
    }
    child.kill()?;
    let ended = child.wait()?;
    // A Git that it had started ends right after it, also one without a lock.
    thread::sleep(Duration::from_millis(300));
    until_git_is_gone(
        &Game {
            app,
            folder: folder.to_owned(),
        }
        .open()?,
    )?;
    Ok(!ended.success())
}

/// Counts the files whose work is in its place, and those in the folder that the app names.
fn work(game: &Game<'_>) -> Result<(usize, usize), Box<dyn Error>> {
    let left = game.open()?.state(&quiet())?.left_behind;
    let is_work = |place: PathBuf, number: usize| {
        fs::read_to_string(place).is_ok_and(|text| text == format!("work {number}\n"))
    };
    let (mut in_place, mut named) = (0, 0);
    for number in 0..FILES {
        let is_there = is_work(game.folder.join(name(number)), number);
        let holds = left.iter().filter(|left| {
            let is_named = left
                .files
                .iter()
                .any(|file| file.to_string() == name(number));
            is_named && is_work(left.folder.join("files").join(name(number)), number)
        });
        let holds = holds.count();
        assert!(
            usize::from(is_there) + holds <= 1,
            "{number} is twice there"
        );
        in_place += usize::from(is_there);
        named += holds;
    }
    Ok((in_place, named))
}

#[test]
fn no_work_is_lost_when_the_app_is_killed_while_files_go() -> Answer {
    let in_the_middle = kill_while_it_throws_away(&[
        Moment::OurFolderHas(""),
        Moment::OurFolderHas("coming/.gitattributes"),
        Moment::OurFolderHas("coming/work/000"),
        Moment::OurFolderHas("coming/work/198"),
        Moment::Gone(0),
        Moment::Gone(100),
    ])?;
    assert!(in_the_middle >= 1, "{in_the_middle}");
    Ok(())
}

#[test]
fn no_work_is_lost_when_the_app_is_killed_while_others_come() -> Answer {
    let in_the_middle = kill_while_it_throws_away(&[
        Moment::Gone(FILES - 1),
        Moment::Old(0),
        Moment::Old(100),
        Moment::Old(FILES - 2),
        Moment::OurFolderHas("done/work"),
    ])?;
    assert!(in_the_middle >= 1, "{in_the_middle}");
    Ok(())
}

/// Says how often work was in our folder afterwards.
fn kill_while_it_throws_away(moments: &[Moment]) -> Result<usize, Box<dyn Error>> {
    let mut in_the_middle = 0;
    for &moment in moments {
        let app = App::new()?;
        let game = changed(&app)?;
        kill(&app, &game.folder, "throw", moment)?;
        let (in_place, named) = work(&game)?;
        in_the_middle += usize::from(named > 0);
        // Either every file is somewhere, or the app was done and all of them went as agreed.
        if in_place + named != FILES {
            assert_eq!((in_place, named), (0, 0), "{moment:?}");
            assert_eq!(game.read(&name(0))?, "old\n");
            assert!(ours(&game.folder).is_none(), "{moment:?}");
        }
        for left in game.open()?.state(&quiet())?.left_behind {
            let repository = game.open()?;
            let taken = repository.put_back(&left, &quiet())?;
            // Only an old version that had come back already is in the way.
            for file in &taken {
                assert!(game.read(&file.to_string())?.contains("old"), "{file}");
            }
        }
        if named > 0 {
            let (back, stayed) = work(&game)?;
            assert_eq!(back + stayed, FILES, "{moment:?}");
        }
    }
    Ok(in_the_middle)
}

#[test]
fn no_work_is_lost_when_the_app_is_killed_while_it_puts_back() -> Answer {
    let mut in_the_middle = 0;
    for moment in [
        Moment::There(0),
        Moment::There(50),
        Moment::There(100),
        Moment::There(FILES - 1),
        Moment::OurFolderIsGone,
    ] {
        let app = App::new()?;
        let game = changed(&app)?;
        kill(&app, &game.folder, "throw", Moment::Gone(FILES - 1))?;
        // Old versions that came back already make room, and somebody wrote one file again.
        for number in 0..FILES {
            if game.read(&name(number)).is_ok_and(|text| text == "old\n") {
                fs::remove_file(game.folder.join(name(number)))?;
            }
        }
        let (in_place, named) = work(&game)?;
        assert_eq!(in_place + named, FILES);
        // The files go side by side, so any of them can still be in its place.
        let gone = (0..FILES).find(|number| !game.folder.join(name(*number)).exists());
        let gone = gone.ok_or("no file is gone")?;
        game.write(name(gone), "newer\n")?;
        kill(&app, &game.folder, "back", moment)?;
        let (in_place, named) = work(&game)?;
        assert_eq!(in_place + named, FILES, "{moment:?}");
        in_the_middle += usize::from(named > 1);
        for left in game.open()?.state(&quiet())?.left_behind {
            game.open()?.put_back(&left, &quiet())?;
        }
        assert_eq!(work(&game)?, (FILES - 1, 1), "{moment:?}");
        assert_eq!(game.read(&name(gone))?, "newer\n");
    }
    assert!(in_the_middle >= 1, "{in_the_middle}");
    Ok(())
}
