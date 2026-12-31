// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What another program does to the files and the folder of an open project, over a real connection.
//!
//! The engine only follows. Saves, unsaved edits and the choice of the person are in `wrensmith_desk`.

use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    CloseScene, FolderFound, LoadScene, OpenProject, PathInProject, ProjectFolder, Refusal,
    UnsavedEdits,
};
use wrensmith_project::ProjectPath;
use wrensmith_project::trust::FolderMark;
use wrensmith_scene::OpenScene;
use wrensmith_scene::file::Look;

use super::take_look;
use super::watch::Seen;
use crate::desk::{Desk, LONG, Outcome, Room, scene};
use crate::scene::Scenes;

const TEXT: &str = "#Door // of oak\nvillage::Size(1)\n";

/// Longer than the engine needs to look at a file that rests.
const LOOKS: Duration = Duration::from_millis(1500);

fn door(size: u8) -> String {
    TEXT.replace('1', &size.to_string())
}

fn close(desk: &mut Desk, scene: PathInProject) -> Result<(), AskError> {
    let unsaved = UnsavedEdits::Keep;
    desk.ask(CloseScene { scene, unsaved }).map(drop)
}

/// Moves a folder as soon as the system allows it.
///
/// Windows refuses while a file in it is open, with "access denied" or a sharing violation. The engine looks
/// at the files of its scenes twice a second, and opens the folder only for that moment.
fn move_folder(from: &Path, to: &Path) -> io::Result<()> {
    let start = Instant::now();
    loop {
        let moved = fs::rename(from, to);
        let is_open = |error: &io::Error| matches!(error.raw_os_error(), Some(5 | 32));
        if !cfg!(windows) || !moved.as_ref().is_err_and(is_open) || start.elapsed() > LONG {
            println!("moved after {:?}: {moved:?}", start.elapsed());
            return moved;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_file_that_changed_outside_is_read_again() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    for size in [5, 6] {
        room.write(door(size))?;
        desk.wait("the new text", |desk| desk.text() == door(size))?;
    }
    close(&mut desk, scene())?;
    Ok(())
}

/// The thread looks at both changes before the engine takes the first one. The second look knows too little then, so
/// another one has to come.
#[test]
fn two_changes_while_the_engine_is_busy_are_both_seen() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    desk.work_for(LOOKS);
    for size in [5, 6] {
        room.write(door(size))?;
        thread::sleep(LOOKS);
    }
    desk.wait("the newest text", |desk| desk.text() == door(6))
}

#[test]
fn a_file_that_is_no_scene_any_more_changes_nothing() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    for content in [b"#Door\nvillage::Size(".as_slice(), b"#Door\n\n\xff\xfe\0"] {
        room.write(content)?;
        desk.work_for(LOOKS);
        assert_eq!(desk.text(), TEXT);
    }
    // The other program can finish what it wrote.
    room.write(door(8))?;
    desk.wait("the end", |desk| desk.text() == door(8))
}

fn place(desk: &Desk) -> ProjectPath {
    let scenes = desk.app.world().resource::<Scenes>();
    scenes.get(&scene()).expect("an open scene").place.clone()
}

/// Both projects have the same file at the same path, and the disk of the first one is slow.
#[test]
fn a_late_look_never_reaches_another_project() -> Outcome {
    let (room, next) = (Room::with(TEXT)?, Room::with(TEXT)?);
    let mut desk = room.start()?;
    let first = place(&desk);
    desk.ask(OpenProject {
        folder: next.project()?,
        unsaved: UnsavedEdits::Keep,
    })?;
    desk.ask(LoadScene { scene: scene() })?;
    let known = OpenScene::from_file(TEXT)?.known();
    for (place, text) in [(first, TEXT.to_owned()), (place(&desk), door(7))] {
        let look = Seen {
            path: scene(),
            place,
            known: known.clone(),
            look: Ok(Look::Changed(door(7))),
        };
        take_look(desk.app.world_mut(), look);
        assert_eq!(desk.text(), text);
    }
    Ok(())
}

/// The scene can close and open again while the thread still reads the file.
#[test]
fn an_old_look_at_a_file_changes_nothing() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let old = OpenScene::from_file(&door(3))?;
    let place = place(&desk);
    let look = |known| Seen {
        path: scene(),
        place: place.clone(),
        known,
        look: Ok(Look::Changed(door(4))),
    };
    take_look(desk.app.world_mut(), look(old.known()));
    assert_eq!(desk.text(), TEXT);
    let now = OpenScene::from_file(TEXT)?;
    take_look(desk.app.world_mut(), look(now.known()));
    assert_eq!(desk.text(), door(4));
    Ok(())
}

/// As when somebody changes the branch in Git and goes back.
#[test]
fn a_file_that_goes_and_comes_back_is_read_again() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    for size in [5, 6] {
        let before = desk.text();
        fs::remove_file(room.file())?;
        desk.work_for(LOOKS);
        assert_eq!(desk.text(), before, "the view has the only copy");
        let scenes = vec![scene()];
        let refused = Err(AskError::Refused(Refusal::HasUnsavedEdits { scenes }));
        assert_eq!(close(&mut desk, scene()), refused);
        room.write(door(size))?;
        desk.wait("the file", |desk| desk.text() == door(size))?;
    }
    close(&mut desk, scene())?;
    Ok(())
}

/// The app shows one file in one place.
#[test]
fn a_file_is_open_by_one_name_only() -> Outcome {
    let room = Room::with(TEXT)?;
    let folder = room.file();
    let folder = folder.parent().ok_or("a folder")?;
    let mut names = Vec::new();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("a.bsn", folder.join("link.bsn"))?;
        names.push("assets/link.bsn");
    }
    // Most disks of macOS and Windows find a file by other letters too.
    if folder.join("A.BSN").exists() {
        names.push("assets/A.BSN");
    }
    let mut desk = room.start()?;
    for name in names {
        let mut turns = [scene(), PathInProject::try_from(name.to_owned())?];
        for _ in 0..2 {
            let [open, next] = turns.clone();
            let load = LoadScene {
                scene: next.clone(),
            };
            let open_as = Refusal::OpenAs {
                scene: open.clone(),
            };
            let refused = desk.ask(load.clone());
            assert_eq!(refused, Err(AskError::Refused(open_as)), "{name}");
            // Alone it opens, and then the first name waits.
            close(&mut desk, open)?;
            desk.ask(load)?;
            assert_eq!(desk.text_of(&next), TEXT);
            turns.reverse();
        }
    }
    Ok(())
}

/// The folder that the person trusted is moved away, and another one stands in its place.
#[test]
fn another_folder_in_the_place_is_not_read() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let file = room.file();
    let game = file.ancestors().nth(2).ok_or("a folder")?;
    let ours = game.with_file_name("ours");
    let load = LoadScene {
        scene: PathInProject::try_from("assets/b.bsn".to_owned())?,
    };
    let other = "#Other\nvillage::Size(7)\n";
    move_folder(game, &ours)?;
    let away = Err(AskError::Refused(Refusal::FolderAway));
    assert_eq!(desk.ask(load.clone()), away);
    desk.work_for(LOOKS);
    assert_eq!(desk.found(), [FolderFound::Nothing], "told once");
    fs::create_dir_all(game.join("assets"))?;
    room.write(other)?;
    fs::write(game.join("assets/b.bsn"), other)?;
    let refused = Err(AskError::Refused(Refusal::NotTheTrustedFolder));
    assert_eq!(desk.ask(load), refused);
    desk.work_for(LOOKS);
    assert_eq!(desk.found(), [FolderFound::Another]);
    assert_eq!(desk.text(), TEXT, "the scene stays");

    move_folder(game, &game.with_file_name("other"))?;
    move_folder(&ours, game)?;
    room.write(door(2))?;
    desk.wait("the trusted folder", |desk| desk.text() == door(2))
}

#[test]
fn a_project_opens_only_with_the_mark_of_its_folder() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let file = room.file();
    let game = file.ancestors().nth(2).ok_or("a folder")?.canonicalize()?;
    let mark = FolderMark::of(&game, false).ok_or("a folder without a mark")?;
    move_folder(&game, &game.with_file_name("ours"))?;
    fs::create_dir_all(game.join("assets"))?;
    room.write(TEXT)?;
    let opened = desk.ask(OpenProject {
        folder: ProjectFolder::new(&*game, mark)?,
        unsaved: UnsavedEdits::Keep,
    });
    assert_eq!(opened, Err(AskError::Refused(Refusal::NotTheTrustedFolder)));
    let loaded = desk.ask(LoadScene { scene: scene() });
    assert_eq!(loaded, Err(AskError::Refused(Refusal::NoProject)));
    Ok(())
}
