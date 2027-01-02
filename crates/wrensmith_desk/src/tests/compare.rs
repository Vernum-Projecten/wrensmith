// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Comparing a scene with a file that another program changed, and keeping both (SAV-4).

use wrensmith_link::message::{
    AnswerFileChange, ChangedBy, ChosenSide, CompareWithFile, ComparedScene, FileAnswer, KeepBoth,
    Refusal, SaveScene, SceneEdit, SceneFile, ThingNumber, Undo, WhatChanged,
};

use super::{App, Outcome, Place, scene};
use crate::DeskError;

/// The door and the roof, with their sizes.
fn hut(door: u8, roof: u8) -> String {
    format!("#Door\nvillage::Size({door})\n--\n#Roof\nvillage::Size({roof})\n")
}

/// Another program makes this of the file after the person changed the door to 2.
fn both_changed(place: &Place, file: &str) -> Outcome<App> {
    let app = place.start()?;
    size_door(&app, "2")?;
    place.write(file)?;
    app.wait("the question", |state| state.file == SceneFile::Changed)?;
    Ok(app)
}

fn size_door(app: &App, value: &str) -> Outcome {
    app.edit(SceneEdit::SetValue {
        things: vec![ThingNumber(1)],
        part: "village::Size".into(),
        field: "0".into(),
        value: value.into(),
    })?;
    Ok(())
}

fn compare(app: &App, chosen: Vec<ChosenSide>) -> Result<ComparedScene, DeskError> {
    app.ask(CompareWithFile {
        scene: scene(),
        chosen,
    })
}

fn keep(app: &App, found: &ComparedScene, chosen: Vec<ChosenSide>) -> Result<(), DeskError> {
    let moment = found.moment.clone();
    let keep = KeepBoth {
        scene: scene(),
        moment,
        chosen,
    };
    app.ask(keep).map(drop)
}

const AGAIN: Result<(), DeskError> = Err(DeskError::Refused(Refusal::CompareAgain));

#[test]
fn both_stay_in_one_step_and_nothing_is_written_before_a_save() -> Outcome {
    let place = Place::with(&hut(1, 1))?;
    let app = both_changed(&place, &hut(1, 5))?;
    let found = compare(&app, Vec::new())?;
    assert_eq!(found.clashes, []);
    let name = |found: &[wrensmith_link::message::FoundDifference]| {
        let names = found.iter().map(|it| {
            assert!(matches!(it.what, WhatChanged::Changed { .. }));
            it.name.as_ref().map(|name| name.as_str().to_owned())
        });
        names.collect::<Option<Vec<_>>>()
    };
    assert_eq!(name(&found.yours), Some(vec!["Door".to_owned()]));
    assert_eq!(name(&found.file), Some(vec!["Roof".to_owned()]));

    keep(&app, &found, Vec::new())?;
    assert_eq!(app.text(), hut(2, 5));
    assert_eq!(place.read()?, hut(1, 5), "nobody saved yet");
    let state = app.state()?;
    assert!(state.is_unsaved && state.file == SceneFile::Known);
    app.ask(Undo { scene: scene() })?;
    assert_eq!(app.text(), hut(2, 1));
    assert_eq!(
        app.state()?.file,
        SceneFile::Changed,
        "the question is back"
    );
    let found = compare(&app, Vec::new())?;
    keep(&app, &found, Vec::new())?;
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, hut(2, 5));
    Ok(())
}

#[test]
fn a_person_chooses_first_when_both_changed_the_same() -> Outcome {
    let place = Place::with(&hut(1, 1))?;
    let app = both_changed(&place, &hut(5, 1))?;
    let found = compare(&app, Vec::new())?;
    assert_eq!(keep(&app, &found, Vec::new()), AGAIN);
    assert_eq!(app.text(), hut(2, 1));
    let [clash] = &found.clashes[..] else {
        return Err(format!("{found:?}").into());
    };
    let chosen = ChosenSide {
        thing: clash.thing,
        topic: clash.topic.clone(),
        side: ChangedBy::File,
        seen: clash.seen,
    };
    let found = compare(&app, vec![chosen.clone()])?;
    assert_eq!(
        found.clashes.first().and_then(|clash| clash.chosen),
        Some(ChangedBy::File)
    );

    // The choice was about another value.
    place.write(hut(7, 1))?;
    assert_eq!(keep(&app, &found, vec![chosen.clone()]), AGAIN);
    let found = compare(&app, vec![chosen])?;
    assert_eq!(found.clashes.first().and_then(|clash| clash.chosen), None);
    assert_eq!(app.text(), hut(2, 1));
    Ok(())
}

#[test]
fn both_are_kept_only_as_the_person_saw_them() -> Outcome {
    let place = Place::with(&hut(1, 1))?;
    let app = both_changed(&place, &hut(1, 5))?;
    let found = compare(&app, Vec::new())?;
    place.write(hut(1, 6))?;
    for answer in [FileAnswer::TakeFile, FileAnswer::KeepScene] {
        let answer = AnswerFileChange {
            scene: scene(),
            answer,
            seen: Some(found.moment.clone()),
        };
        assert_eq!(app.ask(answer).map(drop), AGAIN, "nobody saw this one");
    }
    assert_eq!(app.text(), hut(2, 1));
    let found = compare(&app, Vec::new())?;
    size_door(&app, "3")?;
    assert_eq!(keep(&app, &found, Vec::new()), AGAIN);
    assert_eq!(app.text(), hut(3, 1));

    place.write("#Door\nvillage::Size(")?;
    app.wait("the mistake", |state| {
        matches!(state.file, SceneFile::NoScene { .. })
    })?;
    let refused = compare(&app, Vec::new());
    assert!(matches!(refused, Err(DeskError::Refused(_))), "{refused:?}");
    assert_eq!(app.text(), hut(3, 1), "the work is still there");
    Ok(())
}
