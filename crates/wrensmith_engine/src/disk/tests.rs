// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saving, changes from outside and what is kept for a crash (SAV-2 to SAV-5, SAV-7), over a real
//! connection.

use std::fs;
use std::time::{Duration, Instant};

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    AnswerFileChange, CloseScene, FileAnswer, ForgetWork, LoadScene, Redo, Refusal, SaveScene,
    SceneEdit, SceneFile, ThingNumber, Undo,
};
use wrensmith_scene::file::Recovery;

use super::finish;
use crate::desk::{Desk, LONG, Outcome, Room, scene};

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
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1500) {
        desk.round();
    }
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
    desk.ask(CloseScene { scene: scene() })?;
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
    assert_eq!(room.kept(), 1);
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
    let [file] = &Recovery::left_behind(&room.work())?[..] else {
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
    desk.ask(CloseScene { scene: scene() })?;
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
    wait_for_kept(&mut desk, &room, 0)
}
