// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The messages about open scenes, for `recorded.rs`.

use super::super::{
    Amount, ChangeShown, CompleteValues, CompletedValues, Dragged, EndDrag, Event, FindGround,
    FindPlaceAt, FindPlaces, FindPlacesIn, FollowDrag, ForgetScene, FoundGround, FoundPlaceAt,
    FoundPlaces, HandleSpace, InputNumber, Point, Position, Reason, ReasonCode, Refusal,
    SceneChanges, SceneFile, SceneState, ShowScene, StepNumber, ThingAt, ThingMove, ThingNumber,
    ThingParts, ValueInside,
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

fn questions() -> Vec<Sample> {
    let scene = || path("assets/village.bsn");
    vec![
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
        question(FindPlacesIn {
            scene: scene(),
            version: 8,
            things: vec![DOOR],
            inside: Some(WALL),
            in_a_new_one: false,
        }),
        sample(
            "find_places_in_a_new_one",
            Kind::Question,
            &FindPlacesIn {
                scene: scene(),
                version: 8,
                things: vec![DOOR],
                inside: None,
                in_a_new_one: true,
            },
        ),
        question(FindGround {
            scene: scene(),
            at: Position::new(1.0, 0.0, 2.0).expect("a place"),
        }),
        question(FindPlaceAt {
            scene: scene(),
            at: Point::new(640.0, 360.0).expect("a place"),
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
                value: Some("2.0".into()),
                thing: Some(DOOR),
                part: TRANSFORM.into(),
            }],
            scene: Some(scene()),
        }),
    ]
}

fn answers() -> Vec<Sample> {
    let completed = CompletedValues {
        values: vec![Some("glam::Vec3 { x: 2.0 }".into()), None],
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
    let found = FoundPlaces {
        places,
        slanted: vec![ThingNumber(3)],
        lost: vec![ThingNumber(4)],
        without_transform: vec![ThingNumber(2)],
        without_place: vec![ThingNumber(6)],
        middle: None,
    };
    vec![
        sample("dragged", Kind::Answer, &dragged.to_vec()),
        sample("found_places", Kind::Answer, &found),
        sample(
            "found_ground",
            Kind::Answer,
            &FoundGround {
                height: Amount::new(1.5),
            },
        ),
        sample(
            "found_place_at",
            Kind::Answer,
            &FoundPlaceAt {
                place: Position::new(1.0, 0.5, 2.0),
            },
        ),
        sample("completed_values", Kind::Answer, &completed),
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
        sample("files_of_scenes", Kind::Event, &files.to_vec()),
        sample("no_such_thing", Kind::Refusal, &Refusal::NoSuchThing),
        sample("edit_refused", Kind::Refusal, &refused),
        sample("file_changed", Kind::Refusal, &Refusal::FileChanged),
        sample("compare_again", Kind::Refusal, &Refusal::CompareAgain),
        sample("not_saved", Kind::Refusal, &not_saved),
        sample("nothing_asked", Kind::Refusal, &Refusal::NothingAsked),
        sample("other_version", Kind::Refusal, &Refusal::OtherVersion),
    ]
}
