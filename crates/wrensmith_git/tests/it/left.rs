// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says about files that are left in one of its folders, and when it says nothing.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use wrensmith_git::{LeftState, Problem};

use crate::support::{Answer, App, Game, listed, problem, quiet, told};
use crate::throwing::left_with;

fn note_of(app: &App, folder: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let name = folder.file_name().ok_or("a name")?;
    Ok(app.folders().data().join("thrown-away").join(name))
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in from.read_dir()? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_all(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Two windows look at the same project all the time.
#[test]
fn every_look_names_the_folder_and_none_stops_the_way_back() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    let is_done = AtomicBool::new(false);
    thread::scope(|scope| -> Answer {
        let looks: Vec<_> = (0..3)
            .map(|_| {
                let look = || {
                    repository
                        .state(&quiet())
                        .map(|state| state.left_behind.len())
                };
                scope.spawn(move || (0..20).map(|_| look()).collect::<Result<Vec<_>, _>>())
            })
            .collect();
        for look in looks {
            let named = look.join().map_err(|_panic| "a look failed")??;
            assert_eq!(named, [1; 20]);
        }
        let others: Vec<_> = (0..3)
            .map(|_| {
                scope.spawn(|| {
                    while !is_done.load(Ordering::Relaxed) {
                        drop(repository.state(&quiet()));
                    }
                })
            })
            .collect();
        let back = repository.put_back(&left, &quiet());
        is_done.store(true, Ordering::Relaxed);
        for other in others {
            other.join().map_err(|_panic| "a look failed")?;
        }
        assert_eq!(back.map_err(|error| told(&error))?, []);
        Ok(())
    })?;
    assert_eq!(game.read("new")?, "mine\n");
    Ok(())
}

/// The person gives the project another name and clones it again to the old place.
#[test]
fn a_project_with_another_name_keeps_what_is_left() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let _left = left_with(&game, "new")?;
    let old = app.path("game-old");
    fs::rename(&game.folder, &old)?;
    app.git(&app.path(""), &["clone", "--quiet", "game-old", "game"])?;
    assert_eq!(game.open()?.state(&quiet())?.left_behind, []);
    let old = Game {
        app: &app,
        folder: old,
    };
    let repository = old.open()?;
    let left = repository.state(&quiet())?.left_behind;
    assert_eq!(
        repository.put_back(left.first().ok_or("nothing is named")?, &quiet())?,
        []
    );
    assert_eq!(old.read("new")?, "mine\n");
    Ok(())
}

#[test]
fn a_copied_project_takes_nothing_from_the_first_one() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let _left = left_with(&game, "new")?;
    copy_all(&game.folder, &app.path("copy"))?;
    let copy = Game {
        app: &app,
        folder: app.path("copy"),
    };
    for game in [&copy, &game] {
        let repository = game.open()?;
        let left = repository.state(&quiet())?.left_behind;
        assert_eq!(
            repository.put_back(left.first().ok_or("nothing is named")?, &quiet())?,
            []
        );
        assert_eq!(game.read("new")?, "mine\n");
    }
    assert_eq!(app.notes()?, 0);
    Ok(())
}

#[test]
fn a_folder_that_is_away_for_a_moment_is_named_again() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    fs::rename(&left.folder, app.path("away"))?;
    assert_eq!(repository.state(&quiet())?.left_behind, []);
    assert!(repository.put_back(&left, &quiet()).is_err());
    fs::rename(app.path("away"), &left.folder)?;
    assert_eq!(repository.put_back(&left, &quiet())?, []);
    assert_eq!(game.read("new")?, "mine\n");
    Ok(())
}

/// Its own `.gitignore` hides such a folder from Git, so nobody else would tell.
#[test]
fn a_folder_without_its_note_is_named_and_left_alone() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    fs::remove_file(note_of(&app, &left.folder)?)?;
    let state = repository.state(&quiet())?;
    assert_eq!(state.left_behind.len(), 1);
    assert_eq!(state.left_behind[0].folder, left.folder);
    assert_eq!(state.left_behind[0].state, LeftState::NotKnown);
    let back = problem(repository.put_back(&left, &quiet()))?;
    assert!(matches!(back, Problem::NotOurFolder(_)), "{back:?}");
    assert_eq!(fs::read_to_string(left.folder.join("files/new"))?, "mine\n");
    Ok(())
}

/// Another window is still throwing away or putting back.
#[test]
fn a_folder_that_is_in_use_is_named_as_that() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    assert_eq!(left.state, LeftState::CanComeBack);
    let lock = fs::File::open(note_of(&app, &left.folder)?)?;
    lock.lock()?;
    let named = repository.state(&quiet())?.left_behind;
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].state, LeftState::InUse);
    let back = problem(repository.put_back(&left, &quiet()))?;
    assert!(matches!(back, Problem::Locked), "{back:?}");
    drop(lock);
    assert_eq!(repository.put_back(&left, &quiet())?, []);
    Ok(())
}

/// Somebody can put such a folder into a project that others pull.
#[test]
fn a_folder_that_came_with_a_commit_is_an_ordinary_one() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let planted = ".wrensmith-thrown-away-abc/files/planted";
    game.write(planted, "from a stranger\n")?;
    game.save("Planted")?;
    let state = game.open()?.state(&quiet())?;
    assert_eq!(state.left_behind, []);
    assert_eq!(listed(&state), [""; 0]);
    Ok(())
}

/// macOS keeps what a disk has no room for in a second file, such as `._rock.glb` for `rock.glb`. It moves
/// and goes with the first one.
#[test]
fn a_second_file_of_macos_is_no_work_of_the_person() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    let files = left.folder.join("files");
    let second = b"\0\x05\x16\x07\0\x02\0\0Mac OS X        ";
    fs::write(files.join("._new"), second)?;
    // These two have nothing that they belong to, or are something else.
    fs::write(files.join("._alone"), second)?;
    fs::write(files.join("._other"), "text")?;
    fs::write(files.join("other"), "text")?;
    let named =
        |repository: &wrensmith_git::Repository| -> Result<Vec<String>, wrensmith_git::GitError> {
            let left = repository.state(&quiet())?.left_behind;
            Ok(left
                .iter()
                .flat_map(|left| &left.files)
                .map(ToString::to_string)
                .collect())
        };
    assert_eq!(named(&repository)?, ["._alone", "._other", "new", "other"]);
    // Here nothing removes it with the first one, so it comes back as well.
    assert_eq!(repository.put_back(&left, &quiet())?, []);
    assert_eq!(fs::read(game.folder.join("._new"))?, second);
    assert!(!left.folder.exists());
    Ok(())
}

/// Something in our folder cannot be removed. Then Git still passes over the folder, so nobody commits it.
#[test]
fn a_folder_that_has_to_stay_is_still_ignored() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("new", "mine\n")?;
    let (repository, left) = left_with(&game, "new")?;
    fs::create_dir_all(left.folder.join("room/of somebody"))?;
    assert_eq!(repository.put_back(&left, &quiet())?, []);
    assert!(left.folder.join(".gitignore").exists());
    assert_eq!(listed(&repository.state(&quiet())?), ["new New"]);
    Ok(())
}

/// What stays of such a folder must never look like new files of the person.
#[cfg(unix)]
#[test]
fn a_folder_that_nobody_may_write_in_goes_too() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;

    use crate::support::{throw, whole};
    use crate::throwing::Everything;
    let app = App::new()?;
    let game = app.game()?;
    game.write("new/a", "1\n")?;
    game.write("new/closed/a", "1\n")?;
    let closed = game.folder.join("new/closed");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555))?;
    let repository = game.open()?;
    let what = whole(&repository.state(&quiet())?, &["new/a", "new/closed/a"])?;
    let thrown = throw(&repository, &what, false, &Everything);
    thrown.map_err(|error| told(&error))?;
    let state = repository.state(&quiet())?;
    assert_eq!(
        (listed(&state), state.left_behind),
        (Vec::new(), Vec::new())
    );
    let ours = fs::read_dir(&game.folder)?.flatten();
    let ours = ours.filter(|entry| entry.file_name().to_string_lossy().contains("thrown"));
    assert_eq!(ours.count(), 0);
    Ok(())
}
