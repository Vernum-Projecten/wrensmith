// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saving, changes from outside and what is kept for a crash (SAV-2 to SAV-5, SAV-7), over a real
//! connection.

use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    AnswerFileChange, CloseProject, CloseScene, EditScene, FileAnswer, FolderFound, ForgetWork,
    LoadScene, OpenProject, PathInProject, ProjectFolder, Redo, Refusal, SaveScene, SceneAuthor,
    SceneCommand, SceneEdit, SceneFile, ThingNumber, Undo, UnsavedEdits,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;
use wrensmith_scene::file::Recovery;

use super::finish;
use crate::desk::{Desk, LONG, Outcome, Room, scene};
use crate::scene::Scenes;

const TEXT: &str = "#Door // of oak\nvillage::Size(1)\n";

/// Sets the size of the door, which is the first thing.
fn size(desk: &mut Desk, value: &str) -> Outcome {
    let part = "village::Size".into();
    desk.edit(SceneEdit::SetValue {
        things: vec![ThingNumber(1)],
        part,
        field: "0".into(),
        value: value.into(),
    })?;
    Ok(())
}

fn door(size: u8) -> String {
    TEXT.replace('1', &size.to_string())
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

/// Works until the disk has what is kept for a crash, or no longer has it.
fn wait_for_kept(desk: &mut Desk, room: &Room, count: usize) -> Outcome {
    let start = Instant::now();
    while room.kept() != count || !desk.app.world().resource::<super::Disk>().is_idle() {
        if start.elapsed() > LONG {
            return Err(format!("{} scenes are kept", room.kept()).into());
        }
        desk.round();
    }
    Ok(())
}

#[test]
fn a_scene_is_saved_and_undo_comes_back_to_it() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    assert!(!desk.state()?.is_unsaved);
    size(&mut desk, "2")?;
    assert!(desk.state()?.is_unsaved);
    let state = desk.ask(SaveScene { scene: scene() })?;
    assert!(!state.is_unsaved);
    assert_eq!(room.read()?, door(2));
    size(&mut desk, "3")?;
    assert!(desk.state()?.is_unsaved);
    desk.ask(Undo { scene: scene() })?;
    assert!(!desk.state()?.is_unsaved);
    // The engine knows its own saves, so nobody is asked about them.
    desk.work_for(Duration::from_millis(1500));
    assert_eq!(desk.state()?.file, SceneFile::Known);
    let steps = desk.state()?;
    assert!(steps.undo.is_some() && steps.redo.is_some());
    Ok(())
}

#[test]
fn a_file_that_changed_outside_is_read_again_as_a_step() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    desk.changes();
    room.write(door(5))?;
    desk.wait("the new text", |state| state.undo.is_some())?;
    assert_eq!(desk.text(), door(5));
    let changes = desk.changes();
    let [(changes, state)] = &changes[..] else {
        return Err(format!("{changes:?}").into());
    };
    assert_eq!(changes.parts[0].thing, ThingNumber(1));
    assert!(!state.is_unsaved);
    desk.ask(Undo { scene: scene() })?;
    assert_eq!(desk.text(), TEXT);
    assert!(desk.state()?.is_unsaved);
    Ok(())
}

#[test]
fn the_person_chooses_when_both_changed() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let answer = |answer| AnswerFileChange {
        scene: scene(),
        answer,
    };
    let refused = desk.ask(answer(FileAnswer::TakeFile));
    assert_eq!(refused, Err(AskError::Refused(Refusal::NothingAsked)));
    size(&mut desk, "2")?;
    room.write(door(5))?;
    let refused = desk.ask(SaveScene { scene: scene() });
    assert_eq!(refused, Err(AskError::Refused(Refusal::FileChanged)));
    assert_eq!(room.read()?, door(5), "nobody chose yet");
    desk.wait("the question", |state| state.file == SceneFile::Changed)?;
    desk.ask(answer(FileAnswer::TakeFile))?;
    assert_eq!(desk.text(), door(5));
    assert!(!desk.state()?.is_unsaved);
    desk.ask(Undo { scene: scene() })?;
    assert_eq!(desk.text(), door(2), "the own edits are not lost");

    room.write(door(6))?;
    desk.wait("the question", |state| state.file == SceneFile::Changed)?;
    desk.ask(answer(FileAnswer::KeepScene))?;
    let state = desk.state()?;
    assert!(
        state.is_unsaved && state.file == SceneFile::Known,
        "{state:?}"
    );
    assert_eq!(room.read()?, door(6), "only a save replaces it");
    desk.ask(SaveScene { scene: scene() })?;
    assert_eq!(room.read()?, door(2));
    Ok(())
}

#[test]
fn a_file_that_is_no_scene_any_more_changes_nothing() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    for (content, line) in [
        (b"#Door\nvillage::Size(".as_slice(), Some(2)),
        (b"#Door\n\n\xff\xfe\0", Some(3)),
    ] {
        room.write(content)?;
        desk.wait("the news", |state| {
            state.file == SceneFile::NoScene { line }
        })?;
        assert_eq!(desk.text(), TEXT);
    }
    let refused = desk.ask(AnswerFileChange {
        scene: scene(),
        answer: FileAnswer::TakeFile,
    });
    assert!(
        matches!(
            refused,
            Err(AskError::Refused(Refusal::SceneNotReadable {
                line: Some(3),
                ..
            }))
        ),
        "{refused:?}"
    );
    desk.ask(AnswerFileChange {
        scene: scene(),
        answer: FileAnswer::KeepScene,
    })?;
    desk.ask(SaveScene { scene: scene() })?;
    assert_eq!(room.read()?, TEXT);
    // Another program can also finish what it wrote.
    room.write("#Door\nvillage::Size(")?;
    desk.wait("the news", |state| state.file != SceneFile::Known)?;
    room.write(door(8))?;
    desk.wait("the end", |state| state.file == SceneFile::Known)?;
    assert_eq!(desk.text(), door(8));
    Ok(())
}

#[test]
fn a_file_that_is_gone_is_made_again() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    fs::remove_file(room.file())?;
    desk.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert!(desk.state()?.is_unsaved);
    desk.ask(SaveScene { scene: scene() })?;
    assert_eq!(room.read()?, TEXT);
    // Something that is no file cannot be replaced, and the reason has words.
    fs::remove_file(room.file())?;
    fs::create_dir_all(room.file())?;
    size(&mut desk, "2")?;
    let refused = desk.ask(SaveScene { scene: scene() });
    let Err(AskError::Refused(Refusal::NotSaved { problem, .. })) = refused else {
        return Err(format!("{refused:?}").into());
    };
    assert!(
        problem.as_str().contains("not a file"),
        "{}",
        problem.as_str()
    );
    Ok(())
}

#[test]
fn unsaved_edits_come_back_after_a_crash() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    size(&mut desk, "3")?;
    desk.ask(Undo { scene: scene() })?;
    wait_for_kept(&mut desk, &room, 1)?;
    // An engine that crashes closes nothing.
    drop(desk);
    let mut desk = room.start()?;
    let state = desk.state()?;
    assert!(state.came_back && state.is_unsaved, "{state:?}");
    assert_eq!(desk.text(), door(2));
    desk.ask(Redo { scene: scene() })?;
    assert_eq!(desk.text(), door(3));
    let state = desk.ask(SaveScene { scene: scene() })?;
    assert!(!state.came_back);
    wait_for_kept(&mut desk, &room, 0)?;
    assert_eq!(room.read()?, door(3));

    // A scene that was closed on purpose does not come back.
    size(&mut desk, "4")?;
    wait_for_kept(&mut desk, &room, 1)?;
    desk.ask(CloseScene {
        scene: scene(),
        unsaved: UnsavedEdits::ThrowAway,
    })?;
    desk.ask(LoadScene { scene: scene() })?;
    assert_eq!(desk.text(), door(3));
    assert_eq!(room.kept(), 0);
    Ok(())
}

/// The file can change while no engine runs.
#[test]
fn after_a_crash_a_changed_file_is_noticed_too() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    // The last edits are kept at once when the engine ends.
    finish(desk.app.world_mut());
    wait_for_kept(&mut desk, &room, 1)?;
    drop(desk);
    room.write(door(7))?;
    let mut desk = room.start()?;
    assert_eq!(desk.text(), door(2));
    desk.wait("the question", |state| state.file == SceneFile::Changed)?;
    drop(desk);
    fs::remove_file(room.file())?;
    let mut desk = room.start()?;
    desk.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert_eq!(desk.text(), door(2), "the edits are all that is left");
    drop(desk);
    room.write(door(7))?;

    // A scene that ends the engine each time comes back without its edits.
    let mut desk = room.start_empty()?;
    desk.ask(ForgetWork { scene: scene() })?;
    desk.ask(LoadScene { scene: scene() })?;
    assert_eq!(desk.text(), door(7));
    assert!(!desk.state()?.came_back);
    Ok(())
}

#[test]
fn kept_edits_that_cannot_be_read_are_told() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    finish(desk.app.world_mut());
    drop(desk);
    // The end of an engine waits a moment for a slow disk, and the thread that writes goes on.
    let start = Instant::now();
    let files = loop {
        let files = Recovery::left_behind(&room.work())?;
        if !files.is_empty() {
            break files;
        }
        if start.elapsed() > LONG {
            return Err("no file".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let [file] = &files[..] else {
        return Err("one file".into());
    };
    let kept = fs::read(file)?;
    // The version stands behind the first eight bytes.
    let mut newer = kept.clone();
    newer[8] = 9;
    fs::write(file, &newer)?;
    let mut desk = room.start()?;
    let told = desk.problems();
    assert!(told.iter().any(|text| text.contains("newer")), "{told:?}");
    assert_eq!(desk.text(), TEXT);
    size(&mut desk, "3")?;
    finish(desk.app.world_mut());
    desk.ask(CloseScene {
        scene: scene(),
        unsaved: UnsavedEdits::ThrowAway,
    })?;
    drop(desk);
    assert_eq!(
        fs::read(file)?,
        newer,
        "a newer Wrensmith can still read it"
    );

    fs::write(file, &kept[..kept.len() - 1])?;
    let mut desk = room.start()?;
    let told = desk.problems();
    assert!(told.iter().any(|text| text.contains("crash")), "{told:?}");
    assert_eq!(desk.text(), TEXT);
    // Somebody may still get something out of it, and new edits do not go over it.
    size(&mut desk, "4")?;
    wait_for_kept(&mut desk, &room, 1)?;
    let mut aside = Vec::new();
    for entry in fs::read_dir(room.work())? {
        let path = entry?.path();
        if path.extension().is_some_and(|ending| ending == "damaged") {
            aside.push(path);
        }
    }
    let [aside] = &aside[..] else {
        return Err(format!("{aside:?}").into());
    };
    assert_eq!(fs::read(aside)?, &kept[..kept.len() - 1]);
    let place = aside.display().to_string();
    assert!(told.iter().any(|text| text.contains(&place)), "{told:?}");
    Ok(())
}

/// Two scenes of one file would go over the edits of each other.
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
    size(&mut desk, "2")?;
    for name in names {
        let other = PathInProject::try_from(name.to_owned())?;
        let load = LoadScene {
            scene: other.clone(),
        };
        let refused = desk.ask(load.clone());
        let open_as = Refusal::OpenAs { scene: scene() };
        assert_eq!(refused, Err(AskError::Refused(open_as)), "{name}");
        assert_eq!(desk.text(), door(2));
        // Alone it opens, and then the first name waits.
        desk.ask(CloseScene {
            scene: scene(),
            unsaved: UnsavedEdits::ThrowAway,
        })?;
        desk.ask(load)?;
        let refused = desk.ask(LoadScene { scene: scene() });
        let open_as = Refusal::OpenAs {
            scene: other.clone(),
        };
        assert_eq!(refused, Err(AskError::Refused(open_as)));
        assert_eq!(desk.text_of(&other), TEXT);
        desk.ask(CloseScene {
            scene: other,
            unsaved: UnsavedEdits::Keep,
        })?;
        desk.ask(LoadScene { scene: scene() })?;
        size(&mut desk, "2")?;
    }
    Ok(())
}

#[test]
fn edits_of_an_open_scene_are_kept_again_after_they_were_forgotten() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    wait_for_kept(&mut desk, &room, 1)?;
    desk.ask(ForgetWork { scene: scene() })?;
    wait_for_kept(&mut desk, &room, 0)?;
    wait_for_kept(&mut desk, &room, 1)?;
    drop(desk);
    let desk = room.start()?;
    assert_eq!(desk.text(), door(2));
    Ok(())
}

/// As when somebody changes the branch in Git and goes back.
#[test]
fn a_file_that_goes_and_comes_back_asks_nobody() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    for size in [5, 6] {
        fs::remove_file(room.file())?;
        desk.wait("the news", |state| state.file == SceneFile::Gone)?;
        room.write(door(size))?;
        desk.wait("the file", |state| state.file != SceneFile::Gone)?;
        let state = desk.state()?;
        assert!(
            state.file == SceneFile::Known && !state.is_unsaved,
            "{state:?}"
        );
        assert_eq!(desk.text(), door(size));
    }
    fs::remove_file(room.file())?;
    desk.wait("the news", |state| state.file == SceneFile::Gone)?;
    size(&mut desk, "7")?;
    room.write(door(8))?;
    desk.wait("the question", |state| state.file == SceneFile::Changed)?;
    assert_eq!(desk.text(), door(7), "the person decides");
    Ok(())
}

/// No order of messages loses an edit. The app hears of a save that failed when it wants.
#[test]
fn closing_never_loses_an_edit_that_nobody_threw_away() -> Outcome {
    let room = Room::with(TEXT)?;
    fs::write(room.file().with_file_name("b.bsn"), TEXT)?;
    let mut desk = room.start()?;
    let save = || SaveScene { scene: scene() };
    let close = |unsaved| CloseScene {
        scene: scene(),
        unsaved,
    };
    size(&mut desk, "2")?;
    let (saved, closed) = desk.ask_both(save(), close(UnsavedEdits::Keep));
    assert!(!saved?.is_unsaved);
    closed?;
    assert_eq!(room.read()?, door(2), "it waits for the save");

    desk.ask(LoadScene { scene: scene() })?;
    size(&mut desk, "3")?;
    room.write(door(9))?;
    let refused = || {
        let scenes = vec![scene()];
        Err(AskError::Refused(Refusal::HasUnsavedEdits { scenes }))
    };
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    for rounds in 0..6 {
        let (saved, closed) = desk.ask_while(save(), |desk| {
            (0..rounds).for_each(|_| desk.round());
            let scene = other.clone();
            desk.ask(LoadScene { scene })?;
            desk.ask(close(UnsavedEdits::Keep))
        });
        assert_eq!(closed, refused(), "after {rounds} rounds");
        assert_eq!(saved, Err(AskError::Refused(Refusal::FileChanged)));
    }
    let folder = room.file();
    let folder = folder.ancestors().nth(2).ok_or("a folder")?;
    let folder = ProjectRoot::open(folder)?;
    let mark = FolderMark::of(folder.folder(), false).ok_or("a folder without a mark")?;
    let folder = ProjectFolder::new(folder.folder(), mark)?;
    let open = |unsaved| OpenProject {
        folder: folder.clone(),
        unsaved,
    };
    let unsaved = UnsavedEdits::Keep;
    let (_, closed) = desk.ask_both(save(), CloseProject { unsaved });
    assert_eq!(closed, refused());
    let (_, opened) = desk.ask_both(save(), open(unsaved));
    assert_eq!(opened, refused());
    assert_eq!(desk.text(), door(3), "the edits are still there");
    wait_for_kept(&mut desk, &room, 1)?;

    let unsaved = UnsavedEdits::ThrowAway;
    desk.ask(close(unsaved))?;
    wait_for_kept(&mut desk, &room, 0)?;
    assert_eq!(room.read()?, door(9));
    desk.ask(LoadScene { scene: scene() })?;
    size(&mut desk, "4")?;
    desk.ask(open(unsaved))?;
    desk.ask(LoadScene { scene: scene() })?;
    size(&mut desk, "5")?;
    desk.ask(CloseProject { unsaved })?;
    wait_for_kept(&mut desk, &room, 0)
}

/// A mistake of ours in the thread that writes must not keep a scene open for ever.
#[test]
fn closing_does_not_wait_for_a_thread_that_is_gone() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    let mut threads = desk.app.world_mut().resource_mut::<super::Disk>();
    threads.worker.lose_the_thread();
    threads.saving.push(scene());
    desk.ask(CloseScene {
        scene: scene(),
        unsaved: UnsavedEdits::ThrowAway,
    })?;
    // The next save gets another thread.
    desk.ask(LoadScene { scene: scene() })?;
    size(&mut desk, "3")?;
    desk.ask(SaveScene { scene: scene() })?;
    assert_eq!(room.read()?, door(3));
    Ok(())
}

/// After a crash the kept edits are never older than the file.
#[test]
fn a_crash_right_after_a_save_brings_nothing_older_back() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    wait_for_kept(&mut desk, &room, 1)?;
    size(&mut desk, "3")?;
    // The edit comes while the save is on its way, and the crash before it is kept.
    let edit = EditScene {
        scene: scene(),
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![SceneEdit::SetValue {
                things: vec![ThingNumber(1)],
                part: "village::Size".into(),
                field: "0".into(),
                value: "4".into(),
            }],
            gesture: None,
        },
    };
    let (saved, edited) = desk.ask_both(SaveScene { scene: scene() }, edit);
    edited?;
    assert!(saved?.is_unsaved);
    assert_eq!(room.read()?, door(3));
    drop(desk);
    let mut desk = room.start()?;
    assert_eq!(desk.text(), door(3));
    desk.work_for(Duration::from_millis(1500));
    let state = desk.state()?;
    assert!(
        state.file == SceneFile::Known && !state.is_unsaved && !state.came_back,
        "{state:?}"
    );
    desk.ask(Undo { scene: scene() })?;
    assert_eq!(desk.text(), door(2), "the list of undo came back too");
    Ok(())
}

/// The folder that the person trusted is moved away, and another one stands in its place.
#[test]
fn another_folder_in_the_place_is_neither_read_nor_written() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    let file = room.file();
    let game = file.ancestors().nth(2).ok_or("a folder")?;
    let ours = game.with_file_name("ours");
    let b = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let other = "#Other\nvillage::Size(7)\n";
    desk.changes();
    move_folder(game, &ours)?;
    desk.wait("a look at the file", |state| {
        state.file == SceneFile::Unknown
    })?;
    let away = Err(AskError::Refused(Refusal::FolderAway));
    assert_eq!(desk.ask(SaveScene { scene: scene() }).map(drop), away);
    assert_eq!(desk.found(), [FolderFound::Nothing], "told once");
    std::fs::create_dir_all(game.join("assets"))?;
    room.write(other)?;
    std::fs::write(game.join("assets/b.bsn"), other)?;
    let refused = |answer: Result<(), AskError>| {
        assert_eq!(answer, Err(AskError::Refused(Refusal::NotTheTrustedFolder)));
    };
    refused(desk.ask(SaveScene { scene: scene() }).map(drop));
    refused(desk.ask(LoadScene { scene: b }).map(drop));
    assert_eq!(desk.found(), [FolderFound::Another]);
    assert_eq!(desk.state()?.file, SceneFile::Unknown);
    assert_eq!(room.read()?, other);
    assert_eq!(desk.text(), door(2), "the edits are still there");
    wait_for_kept(&mut desk, &room, 1)?;

    move_folder(game, &game.with_file_name("other"))?;
    move_folder(&ours, game)?;
    desk.wait("the trusted folder", |state| state.file == SceneFile::Known)?;
    desk.ask(SaveScene { scene: scene() })?;
    assert_eq!(room.read()?, door(2));
    Ok(())
}

#[test]
fn a_project_opens_only_with_the_mark_of_its_folder() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let file = room.file();
    let game = file.ancestors().nth(2).ok_or("a folder")?.canonicalize()?;
    let mark = FolderMark::of(&game, false).ok_or("a folder without a mark")?;
    move_folder(&game, &game.with_file_name("ours"))?;
    std::fs::create_dir_all(game.join("assets"))?;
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

/// The edits on their way go with the thread, and the next one writes them.
#[test]
fn edits_are_kept_after_the_thread_that_writes_is_gone() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    size(&mut desk, "2")?;
    let world = desk.app.world_mut();
    world.resource_scope(
        |world, mut disk: bevy::ecs::change_detection::Mut<super::Disk>| {
            disk.lose_the_thread(world.resource::<Scenes>());
        },
    );
    assert_eq!(room.kept(), 0);
    wait_for_kept(&mut desk, &room, 1)
}
