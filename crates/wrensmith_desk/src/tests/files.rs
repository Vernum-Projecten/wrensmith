// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saving, changes from outside and what is kept for a crash (SAV-2 to SAV-5, SAV-7).

use std::error::Error;
use std::fs;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use wrensmith_link::message::{
    AnswerFileChange, EditScene, FileAnswer, ForgetWork, LoadScene, PathInProject, ReasonCode,
    Redo, Refusal, SaveScene, SceneAuthor, SceneCommand, SceneEdit, SceneFile, ThingNumber, Undo,
    UnixMillis,
};
use wrensmith_project::{ProjectRoot, move_folder};
use wrensmith_scene::file::{Known, Recovery, SaveSceneError, SceneName};
use wrensmith_scene::{Author, Command, Edit, OpenScene};

use super::{App, Outcome, Place, SCENE, scene, wait};
use crate::room::Room;
use crate::{DeskError, Kept, Unsaved, kept_scenes};

const TEXT: &str = "#Door // of oak\nvillage::Size(1)\n";

/// Sets the size of the door, which is the first thing.
fn size(app: &App, value: &str) -> Outcome {
    let part = "village::Size".into();
    app.edit(SceneEdit::SetValue {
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

#[test]
fn a_scene_is_saved_and_undo_comes_back_to_it() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    assert!(!app.state()?.is_unsaved);
    size(&app, "2")?;
    assert!(app.state()?.is_unsaved);
    let state = app.ask(SaveScene { scene: scene() })?;
    assert!(!state.is_unsaved);
    assert_eq!(place.read()?, door(2));
    size(&app, "3")?;
    assert!(app.state()?.is_unsaved);
    app.ask(Undo { scene: scene() })?;
    assert!(!app.state()?.is_unsaved);
    // The engine knows its own saves, so nobody is asked about them.
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(app.state()?.file, SceneFile::Known);
    let steps = app.state()?;
    assert!(steps.undo.is_some() && steps.redo.is_some());
    Ok(())
}

/// The game can lack a type for a while, such as when it does not compile.
#[test]
fn what_nobody_knows_is_saved_as_it_was() -> Outcome {
    let unknown = "village::Gone { name: \"a\", deep: village::Old::<f32>(1, 0x02) } // kept\n\
                   bevy_transform::components::transform::Transform { spin: 3.0 }\n\
                   bevy_camera::visibility::Visibility::Ghost\n";
    let text = format!("{TEXT}{unknown}");
    let place = Place::with(&text)?;
    let app = place.start()?;
    size(&app, "2")?;
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, text.replacen('1', "2", 1));
    Ok(())
}

#[test]
fn a_file_that_changed_outside_is_read_again_as_a_step() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    app.changes();
    place.write(door(5))?;
    app.wait("the new text", |state| state.undo.is_some())?;
    assert_eq!(app.text(), door(5));
    let changes = app.changes();
    let [(changes, state)] = &changes[..] else {
        return Err(format!("{changes:?}").into());
    };
    assert_eq!(changes.parts[0].thing, ThingNumber(1));
    assert!(!state.is_unsaved);
    app.ask(Undo { scene: scene() })?;
    assert_eq!(app.text(), TEXT);
    assert!(app.state()?.is_unsaved);
    Ok(())
}

#[test]
fn the_person_chooses_when_both_changed() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let answer = |answer| AnswerFileChange {
        scene: scene(),
        answer,
        seen: None,
    };
    let refused = app.ask(answer(FileAnswer::TakeFile));
    assert_eq!(refused, Err(DeskError::Refused(Refusal::NothingAsked)));
    size(&app, "2")?;
    place.write(door(5))?;
    let refused = app.ask(SaveScene { scene: scene() });
    assert_eq!(refused, Err(DeskError::Refused(Refusal::FileChanged)));
    assert_eq!(place.read()?, door(5), "nobody chose yet");
    app.wait("the question", |state| state.file == SceneFile::Changed)?;
    app.ask(answer(FileAnswer::TakeFile))?;
    assert_eq!(app.text(), door(5));
    assert!(!app.state()?.is_unsaved);
    app.ask(Undo { scene: scene() })?;
    assert_eq!(app.text(), door(2), "the own edits are not lost");

    place.write(door(6))?;
    app.wait("the question", |state| state.file == SceneFile::Changed)?;
    app.ask(answer(FileAnswer::KeepScene))?;
    let state = app.state()?;
    assert!(
        state.is_unsaved && state.file == SceneFile::Known,
        "{state:?}"
    );
    assert_eq!(place.read()?, door(6), "only a save replaces it");
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, door(2));
    Ok(())
}

fn refuses_to_save(app: &App, place: &Place) -> Outcome {
    let before = place.read()?;
    let refused = app.ask(SaveScene { scene: scene() });
    assert_eq!(refused, Err(DeskError::Refused(Refusal::FileChanged)));
    assert_eq!(place.read()?, before, "nobody chose yet");
    app.wait("the question", |state| state.file == SceneFile::Changed)
}

/// Undo takes the work of the other program out of the scene, and the file still has it.
#[test]
fn a_save_after_undo_of_the_file_asks_first() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let undo = || app.ask(Undo { scene: scene() });
    size(&app, "2")?;
    place.write(door(5))?;
    app.wait("the question", |state| state.file == SceneFile::Changed)?;
    let answer = |answer| AnswerFileChange {
        scene: scene(),
        answer,
        seen: None,
    };
    app.ask(answer(FileAnswer::TakeFile))?;
    undo()?;
    assert_eq!(app.state()?.file, SceneFile::Changed, "at once");
    refuses_to_save(&app, &place)?;
    app.ask(Redo { scene: scene() })?;
    app.wait("the file", |state| state.file == SceneFile::Known)?;
    assert!(!app.state()?.is_unsaved);

    // Our own save behind it has that work too.
    size(&app, "7")?;
    app.ask(SaveScene { scene: scene() })?;
    undo()?;
    assert_eq!(app.state()?.file, SceneFile::Known, "only our own edit");
    undo()?;
    refuses_to_save(&app, &place)?;
    // An edit ends the way back to it.
    size(&app, "9")?;
    refuses_to_save(&app, &place)?;
    app.wait_for_kept(&place, 1)?;
    app.crash();

    let app = place.start()?;
    assert_eq!(app.text(), door(9));
    refuses_to_save(&app, &place)?;
    app.ask(answer(FileAnswer::KeepScene))?;
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, door(9));
    // The person decided, so this is over.
    app.ask(Undo { scene: scene() })?;
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, door(2));
    Ok(())
}

/// Nobody was asked about this one, because nothing was unsaved.
#[test]
fn undo_of_a_file_that_was_taken_by_itself_asks_too() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    place.write(door(5))?;
    wait("the new text", || Ok(app.text() == door(5)))?;
    app.ask(Undo { scene: scene() })?;
    refuses_to_save(&app, &place)?;
    app.ask(AnswerFileChange {
        scene: scene(),
        answer: FileAnswer::TakeFile,
        seen: None,
    })?;
    assert_eq!(app.text(), door(5));
    assert!(!app.state()?.is_unsaved);

    // The other program can take its work back too, and then there is nothing to ask.
    app.ask(Undo { scene: scene() })?;
    refuses_to_save(&app, &place)?;
    place.write(TEXT)?;
    app.wait("the end of the question", |state| {
        state.file == SceneFile::Known && !state.is_unsaved
    })
}

/// The disk is slow, and the person goes back and saves again before the first save is there.
#[test]
fn a_second_save_waits_for_no_answer_and_takes_nothing_away() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    place.write(door(5))?;
    wait("the new text", || Ok(app.text() == door(5)))?;
    size(&app, "7")?;
    app.look(|room| room.disk.rest(Duration::from_millis(500)));
    let first = app.begin(SaveScene { scene: scene() });
    let undone = [(); 2].map(|()| app.begin(Undo { scene: scene() }));
    let second = app.begin(SaveScene { scene: scene() });
    for undone in undone {
        undone.wait()?;
    }
    assert_eq!(app.text(), TEXT);
    assert_eq!(place.read()?, door(5), "no save wrote yet");
    first.wait()?;
    let refused = second.wait();
    assert_eq!(refused, Err(DeskError::Refused(Refusal::FileChanged)));
    assert_eq!(place.read()?, door(7));
    app.wait("the question", |state| state.file == SceneFile::Changed)
}

#[test]
fn a_file_that_is_no_scene_any_more_changes_nothing() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    for (content, line) in [
        (b"#Door\nvillage::Size(".as_slice(), Some(2)),
        (b"#Door\n\n\xff\xfe\0", Some(3)),
    ] {
        place.write(content)?;
        app.wait("the news", |state| {
            state.file == SceneFile::NoScene { line }
        })?;
        assert_eq!(app.text(), TEXT);
    }
    let refused = app.ask(AnswerFileChange {
        scene: scene(),
        answer: FileAnswer::TakeFile,
        seen: None,
    });
    assert!(
        matches!(
            refused,
            Err(DeskError::Refused(Refusal::SceneNotReadable {
                line: Some(3),
                ..
            }))
        ),
        "{refused:?}"
    );
    app.ask(AnswerFileChange {
        scene: scene(),
        answer: FileAnswer::KeepScene,
        seen: None,
    })?;
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, TEXT);
    // Another program can also finish what it wrote.
    place.write("#Door\nvillage::Size(")?;
    app.wait("the news", |state| state.file != SceneFile::Known)?;
    place.write(door(8))?;
    app.wait("the end", |state| state.file == SceneFile::Known)?;
    assert_eq!(app.text(), door(8));
    Ok(())
}

#[test]
fn a_file_that_is_gone_is_made_again() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    fs::remove_file(place.file())?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert!(app.state()?.is_unsaved);
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, TEXT);
    // Something that is no file cannot be replaced, and the reason has words.
    fs::remove_file(place.file())?;
    fs::create_dir_all(place.file())?;
    size(&app, "2")?;
    let refused = app.ask(SaveScene { scene: scene() });
    let Err(DeskError::Refused(Refusal::NotSaved { problem, .. })) = refused else {
        return Err(format!("{refused:?}").into());
    };
    assert!(
        problem.as_str().contains("not a file"),
        "{}",
        problem.as_str()
    );
    Ok(())
}

fn names(kept: Vec<Kept>) -> Vec<PathInProject> {
    kept.into_iter().map(|kept| kept.scene).collect()
}

/// The work of one game must not get into another one, and the old folder can come back.
#[test]
fn another_project_in_the_same_place_gets_no_edits_of_the_old_one() -> Outcome {
    let place = Place::with(TEXT)?;
    let game = place.folder.path().join("game");
    let listed =
        || Ok::<_, Box<dyn Error>>(kept_scenes(&place.work(), &ProjectRoot::open(&game)?)?);
    let app = place.start()?;
    size(&app, "2")?;
    drop(app.desk.close().wait()?);
    drop(app);
    let ours = game.with_file_name("ours");
    move_folder(&game, &ours)?;
    fs::create_dir_all(game.join("assets"))?;
    place.write(door(7))?;
    assert_eq!(listed()?, []);
    let moved = kept_scenes(&place.work(), &ProjectRoot::open(&ours)?)?;
    assert_eq!(names(moved), [scene()], "it goes along");
    let app = place.start()?;
    assert_eq!(app.text(), door(7));
    assert!(!app.state()?.came_back);
    size(&app, "8")?;
    app.ask(SaveScene { scene: scene() })?;
    app.ask(ForgetWork { scene: scene() })?;
    drop(app.desk.close().wait()?);
    drop(app);

    move_folder(&game, &game.with_file_name("other"))?;
    move_folder(&ours, &game)?;
    assert_eq!(names(listed()?), [scene()]);
    assert!(
        !listed()?
            .iter()
            .any(|kept| kept.is_perhaps_of_another_project)
    );
    let app = place.start()?;
    assert_eq!(app.text(), door(2));
    assert!(app.state()?.came_back);
    assert_eq!(app.problems().len(), 0);
    Ok(())
}

/// As on a disk with FAT, which says too little about its folders.
#[test]
fn edits_of_a_project_that_nobody_knows_are_told_as_such() -> Outcome {
    let place = Place::with(TEXT)?;
    let game = ProjectRoot::open(place.folder.path().join("game"))?;
    let file = game.resolve(SCENE)?.absolute().display().to_string();
    let mut kept = OpenScene::from_file(TEXT)?;
    let things = vec![kept.document().all_things()[0]];
    let edit = Edit::Duplicate { things };
    kept.run(&Command::new(Author::Person, vec![edit]))?;
    let kept_as = SceneName::new(file, None);
    Recovery::of(&kept, &kept_as).save(&place.work())?;
    let listed = || kept_scenes(&place.work(), &game);
    assert_eq!(names(listed()?), [scene()]);
    assert!(
        listed()?
            .iter()
            .all(|kept| kept.is_perhaps_of_another_project)
    );
    let app = place.start()?;
    assert_eq!(app.text(), kept.document().write());
    let told = app.problems();
    assert!(
        told.iter().any(|text| text.contains("nobody knows")),
        "{told:?}"
    );
    app.ask(SaveScene { scene: scene() })?;
    app.wait_for_kept(&place, 0)?;
    app.crash();

    // A scene that ends the engine each time opens without them.
    Recovery::of(&kept, &kept_as).save(&place.work())?;
    let app = place.start_empty()?;
    app.ask(ForgetWork { scene: scene() })?;
    app.wait_for_kept(&place, 0)?;
    Ok(())
}

/// A scene without a tab would look lost after the next start.
#[test]
fn the_scenes_with_kept_edits_are_listed_until_they_are_saved() -> Outcome {
    let place = Place::with(TEXT)?;
    let game = || ProjectRoot::open(place.folder.path().join("game"));
    let kept = || Ok::<_, Box<dyn Error>>(names(kept_scenes(&place.work(), &game()?)?));
    assert!(kept()?.is_empty(), "there is no such folder yet");
    let app = place.start()?;
    size(&app, "2")?;
    app.wait_for_kept(&place, 1)?;
    app.crash();
    assert_eq!(kept()?, [scene()], "the file has older contents");
    fs::remove_file(place.file())?;
    assert_eq!(kept()?, [scene()], "the file is gone");
    fs::write(place.work().join("other.recovery"), "damaged")?;
    assert_eq!(kept()?, [scene()]);
    let other = ProjectRoot::open(place.work())?;
    let none: [PathInProject; 0] = [];
    assert_eq!(names(kept_scenes(&place.work(), &other)?), none);

    let app = place.start()?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert_eq!(app.text(), door(2));
    app.ask(SaveScene { scene: scene() })?;
    wait("the end of the kept edits", || Ok(kept()?.is_empty()))?;
    assert_eq!(place.read()?, door(2));
    Ok(())
}

/// Nobody edited it, and the app still has the last copy.
#[test]
fn a_scene_whose_file_is_gone_is_kept_without_an_edit() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    fs::remove_file(place.file())?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    let missing = app.desk.close().wait()?;
    assert_eq!(missing.len(), 0, "{missing:?}");
    let game = ProjectRoot::open(place.folder.path().join("game"))?;
    assert_eq!(names(kept_scenes(&place.work(), &game)?), [scene()]);
    let app = place.start()?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert_eq!(app.text(), TEXT);
    Ok(())
}

#[test]
fn unsaved_edits_come_back_after_a_crash() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    size(&app, "3")?;
    app.ask(Undo { scene: scene() })?;
    app.wait_for_kept(&place, 1)?;
    // An engine that crashes closes nothing.
    app.crash();
    let app = place.start()?;
    let state = app.state()?;
    assert!(state.came_back && state.is_unsaved, "{state:?}");
    assert_eq!(app.text(), door(2));
    app.ask(Redo { scene: scene() })?;
    assert_eq!(app.text(), door(3));
    let state = app.ask(SaveScene { scene: scene() })?;
    assert!(!state.came_back);
    app.wait_for_kept(&place, 0)?;
    assert_eq!(place.read()?, door(3));

    // A scene that was closed on purpose does not come back.
    size(&app, "4")?;
    app.wait_for_kept(&place, 1)?;
    app.throw_away()?;
    app.ask(LoadScene { scene: scene() })?;
    assert_eq!(app.text(), door(3));
    assert_eq!(place.kept(), 0);
    Ok(())
}

/// The file can change while no engine runs.
#[test]
fn after_a_crash_a_changed_file_is_noticed_too() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    // The last edits are kept at once when the engine ends.
    app.finish();
    app.wait_for_kept(&place, 1)?;
    app.crash();
    place.write(door(7))?;
    let app = place.start()?;
    assert_eq!(app.text(), door(2));
    app.wait("the question", |state| state.file == SceneFile::Changed)?;
    app.crash();
    fs::remove_file(place.file())?;
    let app = place.start()?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert_eq!(app.text(), door(2), "the edits are all that is left");
    app.crash();
    place.write(door(7))?;

    // A scene that ends the engine each time comes back without its edits.
    let app = place.start_empty()?;
    app.ask(ForgetWork { scene: scene() })?;
    app.ask(LoadScene { scene: scene() })?;
    assert_eq!(app.text(), door(7));
    assert!(!app.state()?.came_back);
    Ok(())
}

#[test]
fn kept_edits_that_cannot_be_read_are_told() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    app.finish();
    app.crash();
    let [file] = &Recovery::left_behind(&place.work())?[..] else {
        return Err("one file".into());
    };
    let kept = fs::read(file)?;
    // The version stands behind the first eight bytes.
    let mut newer = kept.clone();
    newer[8] = 9;
    fs::write(file, &newer)?;
    let app = place.start()?;
    let told = app.problems();
    assert!(told.iter().any(|text| text.contains("newer")), "{told:?}");
    assert_eq!(app.text(), TEXT);
    size(&app, "3")?;
    let missing = app.look(|room| {
        let opened = room.scenes.front().expect("a scene");
        room.disk.is_missing(opened)
    });
    assert!(missing, "the person hears of it when the app closes");
    app.finish();
    app.throw_away()?;
    app.crash();
    assert_eq!(
        fs::read(file)?,
        newer,
        "a newer Wrensmith can still read it"
    );

    fs::write(file, &kept[..kept.len() - 1])?;
    let app = place.start()?;
    let told = app.problems();
    assert!(told.iter().any(|text| text.contains("crash")), "{told:?}");
    assert_eq!(app.text(), TEXT);
    // Somebody may still get something out of it, and new edits do not go over it.
    size(&app, "4")?;
    app.wait_for_kept(&place, 1)?;
    let mut aside = Vec::new();
    for entry in fs::read_dir(place.work())? {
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
    let place = Place::with(TEXT)?;
    let folder = place.file();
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
    let app = place.start()?;
    size(&app, "2")?;
    for name in names {
        let other = PathInProject::try_from(name.to_owned())?;
        let load = LoadScene {
            scene: other.clone(),
        };
        let refused = app.ask(load.clone());
        let open_as = Refusal::OpenAs { scene: scene() };
        assert_eq!(refused, Err(DeskError::Refused(open_as)), "{name}");
        assert_eq!(app.text(), door(2));
        // Alone it opens, and then the first name waits.
        app.throw_away()?;
        app.ask(load)?;
        let refused = app.ask(LoadScene { scene: scene() });
        let open_as = Refusal::OpenAs {
            scene: other.clone(),
        };
        assert_eq!(refused, Err(DeskError::Refused(open_as)));
        assert_eq!(app.text_of(&other), TEXT);
        app.project.close_scene(other, Unsaved::Keep).wait()?;
        app.ask(LoadScene { scene: scene() })?;
        size(&app, "2")?;
    }
    Ok(())
}

#[test]
fn edits_of_an_open_scene_are_kept_again_after_they_were_forgotten() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    app.wait_for_kept(&place, 1)?;
    app.ask(ForgetWork { scene: scene() })?;
    app.wait_for_kept(&place, 0)?;
    app.wait_for_kept(&place, 1)?;
    app.crash();
    let app = place.start()?;
    assert_eq!(app.text(), door(2));
    Ok(())
}

/// As when somebody changes the branch in Git and goes back.
#[test]
fn a_file_that_goes_and_comes_back_asks_nobody() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    for size in [5, 6] {
        fs::remove_file(place.file())?;
        app.wait("the news", |state| state.file == SceneFile::Gone)?;
        place.write(door(size))?;
        app.wait("the file", |state| state.file != SceneFile::Gone)?;
        let state = app.state()?;
        assert!(
            state.file == SceneFile::Known && !state.is_unsaved,
            "{state:?}"
        );
        assert_eq!(app.text(), door(size));
    }
    fs::remove_file(place.file())?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    size(&app, "7")?;
    place.write(door(8))?;
    app.wait("the question", |state| state.file == SceneFile::Changed)?;
    assert_eq!(app.text(), door(7), "the person decides");
    Ok(())
}

/// Gives the file of the scene another time, as a program does that unpacks or copies it.
fn touch(place: &Place, time: SystemTime) -> Outcome<Option<UnixMillis>> {
    let file = fs::File::options().write(true).open(place.file())?;
    file.set_modified(time)?;
    written(place)
}

/// Asks the system when the file of the scene was written.
fn written(place: &Place) -> Outcome<Option<UnixMillis>> {
    Ok(UnixMillis::of(fs::metadata(place.file())?.modified()?))
}

#[test]
fn a_scene_says_when_its_file_was_written() -> Outcome {
    const DAY: Duration = Duration::from_hours(24);
    let place = Place::with(TEXT)?;
    let now = SystemTime::now();
    let old = touch(&place, now - 30 * DAY)?;
    let app = place.start()?;
    assert!(
        old.is_some() && app.state()?.saved_at == old,
        "before it was opened"
    );
    size(&app, "2")?;
    assert_eq!(app.state()?.saved_at, old, "an edit is no save");
    let state = app.ask(SaveScene { scene: scene() })?;
    assert!(state.saved_at > old && state.saved_at == written(&place)?);

    // Another program saves, and the app hears of it by itself.
    app.changes();
    place.write(door(5))?;
    let other = touch(&place, now - 10 * DAY)?;
    app.wait("the other save", |state| state.saved_at == other)?;
    assert_eq!(app.text(), door(5));
    let heard = app.changes();
    assert!(
        heard.iter().any(|(_, state)| state.saved_at == other),
        "{heard:?}"
    );

    // The clock of another computer can be ahead. The app decides what it says then.
    let ahead = touch(&place, now + DAY)?;
    app.wait("a time to come", |state| state.saved_at == ahead)?;
    assert_eq!(app.state()?.file, SceneFile::Known);

    fs::remove_file(place.file())?;
    app.wait("the news", |state| state.file == SceneFile::Gone)?;
    assert_eq!(app.state()?.saved_at, None);
    let state = app.ask(SaveScene { scene: scene() })?;
    assert!(state.saved_at.is_some() && state.saved_at == written(&place)?);
    Ok(())
}

/// A mistake of ours in the thread that writes must not keep a scene open for ever.
#[test]
fn closing_does_not_wait_for_a_thread_that_is_gone() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    app.look(lose_the_thread);
    app.throw_away()?;
    // The next save gets another thread.
    app.ask(LoadScene { scene: scene() })?;
    size(&app, "3")?;
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, door(3));
    Ok(())
}

fn lose_the_thread(room: &mut Room) {
    room.disk.lose_the_thread(scene(), &room.scenes);
}

/// The edits on their way go with the thread, and the next one writes them.
#[test]
fn edits_are_kept_after_the_thread_that_writes_is_gone() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    app.look(lose_the_thread);
    assert_eq!(place.kept(), 0);
    wait("the loss of the thread", || {
        Ok(app.look(|room| room.disk.may_try_again()))
    })?;
    app.wait_for_kept(&place, 1)?;
    app.crash();
    assert_eq!(place.start()?.text(), door(2));
    Ok(())
}

/// After a crash the kept edits are never older than the file.
#[test]
fn a_crash_right_after_a_save_brings_nothing_older_back() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    size(&app, "2")?;
    app.wait_for_kept(&place, 1)?;
    app.look(|room| room.disk.keep_only_before_saves());
    size(&app, "3")?;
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
    let (saved, edited) = app.ask_both(SaveScene { scene: scene() }, edit);
    edited?;
    assert!(saved?.is_unsaved);
    assert_eq!(place.read()?, door(3));
    app.crash();
    let app = place.start()?;
    assert_eq!(app.text(), door(3));
    thread::sleep(Duration::from_millis(1500));
    let state = app.state()?;
    assert!(
        state.file == SceneFile::Known && !state.is_unsaved && !state.came_back,
        "{state:?}"
    );
    app.ask(Undo { scene: scene() })?;
    assert_eq!(app.text(), door(2), "the list of undo came back too");
    Ok(())
}

/// Returns the scene and what it knows of its file, as the thread has it when it begins to look.
fn looked_at(app: &App) -> (PathInProject, u64, Known) {
    app.look(|room| {
        let opened = room.scenes.get(&scene()).expect("an open scene");
        (scene(), opened.number, opened.scene.known())
    })
}

/// Both projects have the same file at the same path, and the disk of the first one is slow.
#[test]
fn a_late_look_never_reaches_another_project() -> Outcome {
    let (place, next) = (Place::with(TEXT)?, Place::with(TEXT)?);
    let app = place.start()?;
    let first = looked_at(&app);
    let folder = next.project()?;
    let (project, news) = app.desk.open_project(folder, Unsaved::Keep).wait()?;
    let app = App {
        project,
        news,
        ..app
    };
    app.ask(LoadScene { scene: scene() })?;
    let before = app.state()?;
    let late = first.clone();
    app.look(move |room| room.hear_late(late, door(7)));
    assert_eq!(app.text(), TEXT);
    assert_eq!(app.state()?, before);

    // The look at this one counts.
    let second = looked_at(&app);
    assert_eq!(second.2, first.2, "nothing but the scene tells them apart");
    app.look(move |room| room.hear_late(second, door(7)));
    assert_eq!(app.text(), door(7));
    Ok(())
}

/// The thread that looks can be slow, and tell of the file as it was before a save.
#[test]
fn a_late_look_at_a_file_does_not_undo_a_save() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let known = looked_at(&app);
    size(&app, "2")?;
    app.ask(SaveScene { scene: scene() })?;
    let before = app.state()?;
    app.look(move |room| room.hear_late(known, door(7)));
    assert_eq!(app.text(), door(2));
    assert_eq!(app.state()?, before);
    Ok(())
}

/// Nobody asks anything after the scene opened, and the desk rests.
#[test]
fn a_scene_is_watched_as_soon_as_it_is_open() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    thread::sleep(Duration::from_millis(1500));
    while app.news.now().is_some() {}
    place.write(door(5))?;
    // A desk that rests hears it after a minute.
    let began = Instant::now();
    while app.news.now().is_none() {
        assert!(
            began.elapsed() < Duration::from_secs(15),
            "nobody looks at the file"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.text(), door(5));
    Ok(())
}

/// The thread looks at both changes before the desk takes the first one. The second look knows too little then, so
/// another one has to come.
#[test]
fn two_changes_while_the_desk_is_busy_are_both_seen() -> Outcome {
    // Longer than the thread needs to look at a file that rests.
    const LOOKS: Duration = Duration::from_millis(1500);
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    thread::sleep(LOOKS);
    let file = place.file();
    app.look(move |_| {
        for size in [5, 6] {
            fs::write(&file, door(size)).expect("the file");
            thread::sleep(LOOKS);
        }
    });
    wait("the newest text", || Ok(app.text() == door(6)))
}

/// Our edits always give a scene. If one does not, the file has to stay, and the person has to know.
#[test]
fn a_new_text_that_is_no_scene_is_refused_with_its_line() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let Err(mistake) = OpenScene::from_file("#Door\nvillage::Size(") else {
        return Err("no scene".into());
    };
    let refusal = app.look(move |room| {
        let result = Err(SaveSceneError::NotReadable(mistake));
        room.is_saved(&scene(), result)
    });
    let Err(Refusal::NotSaved { problem, reason }) = refusal else {
        return Err(format!("{refusal:?}").into());
    };
    assert!(problem.as_str().contains("line 2"), "{}", problem.as_str());
    let reason = reason.ok_or("a reason")?;
    assert_eq!(reason.code, ReasonCode::TextNotReadable);
    assert_eq!(reason.values[0].as_str(), "2");
    Ok(())
}

/// What a person can repair has a code of its own, and for everything else the words of the system stand there.
#[test]
fn a_save_that_failed_says_what_a_person_can_do() -> Outcome {
    use std::io::ErrorKind;

    use wrensmith_project::SaveError;

    let place = Place::with(TEXT)?;
    let app = place.start()?;
    for (kind, code, values) in [
        (ErrorKind::StorageFull, ReasonCode::DiskFull, 0),
        (ErrorKind::PermissionDenied, ReasonCode::MayNotWrite, 0),
        (ErrorKind::ReadOnlyFilesystem, ReasonCode::MayNotWrite, 0),
        (ErrorKind::TimedOut, ReasonCode::NotWritten, 1),
    ] {
        let path = place.file();
        let refusal = app.look(move |room| {
            let error = SaveError::Write {
                path,
                source: kind.into(),
            };
            room.is_saved(&scene(), Err(SaveSceneError::Save(error)))
        });
        let Err(Refusal::NotSaved { reason, .. }) = refusal else {
            return Err(format!("{refusal:?}").into());
        };
        let reason = reason.ok_or("a reason")?;
        assert_eq!((reason.code, reason.values.len()), (code, values));
    }
    Ok(())
}

/// The view of an empty scene shows nothing, and the app says why.
#[test]
fn a_scene_says_whether_anything_stands_in_it() -> Outcome {
    for (text, is_empty) in [("// nothing yet\n", true), (TEXT, false)] {
        let place = Place::with(text)?;
        let app = place.start_empty()?;
        // Both when it opens and when it comes to the front again.
        for _ in 0..2 {
            assert_eq!(app.ask(LoadScene { scene: scene() })?.is_empty, is_empty);
        }
    }
    Ok(())
}
