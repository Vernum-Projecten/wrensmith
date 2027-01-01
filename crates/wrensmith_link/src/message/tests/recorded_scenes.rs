// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The messages about open scenes, for `recorded.rs`.

use super::super::{
    AnswerFileChange, ChangeShown, CompleteValues, CompletedValues, CopiedThings, CopyThings,
    Dragged, EditScene, EndDrag, Event, FileAnswer, FindPlaces, FollowDrag, ForgetScene,
    ForgetWork, FoundPlaces, GoToStep, HandleSpace, InputNumber, KeepWork, ListSteps, ListThings,
    LookAtScene, PartInfo, Position, Question as _, ReadThing, Reason, ReasonCode, Redo, Refusal,
    RelatedInfo, SaveScene, SceneAuthor, SceneChanges, SceneCommand, SceneEdit, SceneEdited,
    SceneFile, SceneState, ShowScene, StepInfo, StepNumber, Steps, ThingAt, ThingContent,
    ThingHolder, ThingInfo, ThingMove, ThingNumber, ThingParts, ThingPlace, Things, Undo,
    UnixMillis, ValueInside, WorkFolder,
};
use super::recorded::{Sample, path, question, sample, text};
use crate::wire::Kind;

const DOOR: ThingNumber = ThingNumber(7);
const WALL: ThingNumber = ThingNumber(300);
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

pub(super) fn samples() -> Vec<Sample> {
    [questions(), answers(), from_the_engine()]
        .into_iter()
        .flatten()
        .collect()
}

fn agent() -> SceneAuthor {
    SceneAuthor::Agent {
        tool: text("claude"),
        task: text("a house"),
    }
}

fn command(edits: Vec<SceneEdit>) -> SceneCommand {
    SceneCommand {
        name: None,
        author: SceneAuthor::Person,
        edits,
        gesture: None,
    }
}

fn children() -> ThingHolder {
    ThingHolder::Thing {
        thing: WALL,
        relationship: "bevy_ecs::hierarchy::Children".into(),
    }
}

/// One of each edit.
fn edits() -> Vec<SceneEdit> {
    let things = || vec![DOOR, WALL];
    let part = || TRANSFORM.into();
    vec![
        SceneEdit::Add {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things: "#Door".into(),
        },
        SceneEdit::Paste {
            place: ThingPlace::FirstIn(children()),
            things: "#Door -- #Wall".into(),
        },
        SceneEdit::Remove { things: things() },
        SceneEdit::Duplicate { things: things() },
        SceneEdit::Rename {
            thing: DOOR,
            name: Some("Front door".into()),
        },
        SceneEdit::Rename {
            thing: DOOR,
            name: None,
        },
        SceneEdit::Move {
            things: things(),
            place: ThingPlace::Before(DOOR),
        },
        SceneEdit::Move {
            things: things(),
            place: ThingPlace::After(DOOR),
        },
        SceneEdit::SetValue {
            things: things(),
            part: part(),
            field: "translation.x".into(),
            value: "1.5".into(),
        },
        SceneEdit::ResetValue {
            things: things(),
            part: part(),
            field: "scale".into(),
        },
        SceneEdit::AddPart {
            things: things(),
            part: part(),
        },
        SceneEdit::RemovePart {
            things: things(),
            part: part(),
        },
        SceneEdit::ReplacePart {
            things: things(),
            part: part(),
            new: "village::House(2)".into(),
        },
    ]
}

fn questions() -> Vec<Sample> {
    let scene = || path("assets/village.bsn");
    // The folder is recorded for Unix, because Windows has other paths.
    let folder = if cfg!(windows) {
        r"C:\data\recovery"
    } else {
        "/home/ann/data/recovery"
    };
    let folder = WorkFolder::new(folder.into()).expect("a complete path");
    let edit = |command| {
        let scene = scene();
        EditScene { scene, command }.into_any()
    };
    let dragged = SceneCommand {
        name: Some(text("cut")),
        author: agent(),
        gesture: Some(4),
        ..command(Vec::new())
    };
    vec![
        sample("edit_scene", Kind::Question, &edit(command(edits()))),
        sample("edit_scene_by_agent", Kind::Question, &edit(dragged)),
        question(Undo { scene: scene() }),
        question(Redo { scene: scene() }),
        question(GoToStep {
            scene: scene(),
            step: Some(StepNumber(12)),
        }),
        question(LookAtScene { scene: scene() }),
        question(SaveScene { scene: scene() }),
        question(AnswerFileChange {
            scene: scene(),
            answer: FileAnswer::TakeFile,
        }),
        question(ListThings {
            scene: scene(),
            of: ThingHolder::Top,
            from: 1000,
            most: 500,
        }),
        question(ReadThing {
            scene: scene(),
            thing: DOOR,
        }),
        question(CopyThings {
            scene: scene(),
            things: vec![DOOR, WALL],
        }),
        question(ListSteps {
            scene: scene(),
            from: 0,
            most: 50,
        }),
        question(KeepWork { folder }),
        question(ForgetWork { scene: scene() }),
        question(ShowScene {
            scene: scene(),
            version: 7,
            at: 1,
            more: 2,
            piece: vec![0, 200].into(),
        }),
        question(ChangeShown {
            scene: scene(),
            from: 7,
            to: 8,
            change: vec![1].into(),
        }),
        question(ForgetScene { scene: scene() }),
        question(FindPlaces {
            scene: scene(),
            version: 8,
            things: vec![DOOR],
            by: ThingMove::Move(Position::new(1.0, 0.0, 0.0).expect("a place")),
            space: HandleSpace::World,
        }),
        question(FollowDrag {
            scene: scene(),
            press: InputNumber(12),
            with_copies: true,
            copies: Some(vec![DOOR]),
        }),
        question(EndDrag {
            press: InputNumber(12),
        }),
        question(CompleteValues {
            values: vec![ValueInside {
                parts: vec![TRANSFORM.into()],
                field: "translation.x".into(),
                outer: 1,
                value: "2.0".into(),
                thing: Some(DOOR),
                part: TRANSFORM.into(),
            }],
            scene: Some(scene()),
        }),
    ]
}

fn door() -> ThingInfo {
    ThingInfo {
        thing: DOOR,
        name: Some("Door".into()),
        parts: vec!["#".into(), TRANSFORM.into()],
        lists: vec![RelatedInfo {
            relationship: "Children".into(),
            things: 2,
        }],
    }
}

fn answers() -> Vec<Sample> {
    let edited = SceneEdited {
        step: Some(StepNumber(3)),
        things: vec![DOOR],
    };
    let things = Things {
        things: vec![door()],
        all: 1,
    };
    let content = ThingContent {
        thing: door(),
        holder: children(),
        parts: vec![PartInfo {
            key: "#".into(),
            text: "#Door".into(),
        }],
    };
    let step = StepInfo {
        step: StepNumber(3),
        name: text("set-value"),
        author: agent(),
        things: 1,
        subject: Some(text("Door")),
        detail: Some(text("Transform.translation.x")),
        is_done: false,
    };
    let changed_outside = StepInfo {
        author: SceneAuthor::AnotherProgram,
        is_done: true,
        ..step.clone()
    };
    let steps = Steps {
        steps: vec![step, changed_outside],
        all: 2,
    };
    let completed = CompletedValues {
        values: vec![Some("glam::Vec3 { x: 2.0 }".into()), None],
    };
    let copied = CopiedThings {
        text: "#Door".into(),
    };
    let places = vec![ThingAt {
        thing: DOOR,
        translation: Some([1.0, 0.0, -2.5]),
        rotation: Some([0.0, 0.0, 0.0, 1.0]),
        scale: None,
    }];
    let dragged = [
        Dragged::Copy { things: vec![DOOR] },
        Dragged::To {
            places: places.clone(),
        },
        Dragged::LetGo {
            places: places.clone(),
        },
        Dragged::Nothing {},
    ];
    let found = FoundPlaces { places };
    vec![
        sample("dragged", Kind::Answer, &dragged.to_vec()),
        sample("found_places", Kind::Answer, &found),
        sample("scene_edited", Kind::Answer, &edited),
        sample("things", Kind::Answer, &things),
        sample("thing_content", Kind::Answer, &content),
        sample("steps", Kind::Answer, &steps),
        sample("copied_things", Kind::Answer, &copied),
        sample("completed_values", Kind::Answer, &completed),
        sample("scene_state", Kind::Answer, &SceneState::new(5)),
        sample(
            "answers_about_files",
            Kind::Answer,
            &[FileAnswer::TakeFile, FileAnswer::KeepScene].to_vec(),
        ),
    ]
}

fn from_the_engine() -> Vec<Sample> {
    let event = |changes, state| Event::SceneChanged {
        scene: path("assets/village.bsn"),
        changes,
        state,
    };
    let changes = SceneChanges {
        everything: false,
        added: vec![DOOR],
        moved: vec![WALL],
        parts: vec![ThingParts {
            thing: WALL,
            keys: vec![TRANSFORM.into()],
        }],
        removed: vec![ThingNumber(1)],
    };
    let state = SceneState {
        is_unsaved: true,
        undo: Some(StepNumber(3)),
        redo: Some(StepNumber(4)),
        file: SceneFile::Changed,
        came_back: true,
        things: 214,
        ..SceneState::new(9)
    };
    let saved = SceneState {
        saved_at: Some(UnixMillis(1_767_225_600_123)),
        ..SceneState::new(9)
    };
    let files = [
        SceneFile::Known,
        SceneFile::Changed,
        SceneFile::NoScene { line: Some(3) },
        SceneFile::Gone,
        SceneFile::Unknown,
    ];
    let refused = Refusal::EditRefused {
        edit: 1,
        problem: text("the thing is not in the scene"),
        line: Some(2),
        reason: Some(Reason::new(ReasonCode::ThingGone).with("7")),
    };
    let not_saved = Refusal::NotSaved {
        problem: text("the disk is full"),
        reason: None,
    };
    let everything = event(SceneChanges::everything(), SceneState::new(0));
    vec![
        sample("scene_changed", Kind::Event, &event(changes, state)),
        sample("scene_came", Kind::Event, &everything),
        sample("scene_saved", Kind::Answer, &saved),
        sample("files_of_scenes", Kind::Event, &files.to_vec()),
        sample("no_such_thing", Kind::Refusal, &Refusal::NoSuchThing),
        sample("edit_refused", Kind::Refusal, &refused),
        sample("file_changed", Kind::Refusal, &Refusal::FileChanged),
        sample("not_saved", Kind::Refusal, &not_saved),
        sample("nothing_asked", Kind::Refusal, &Refusal::NothingAsked),
        sample("other_version", Kind::Refusal, &Refusal::OtherVersion),
    ]
}
