// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The messages about the view and the selection, for `recorded.rs`.

use super::super::{
    Aims, Amount, CameraInGame, CameraMove, CameraPlace, CameraStand, ChangeView, DrawsIn, EndPick,
    Event, HandleSpace, HandleTool, HelperKind, HideAndLock, LineUp, MoveCamera, NamedThing,
    PickThing, Picked, PixelSize, Position, ReadSelection, ReadView, Refusal, Select, SelectHow,
    SelectWhat, Selection, Shading, SnapSteps, Text, ThingAt, ThingMove, ThingNumber, ViewChange,
    ViewSide, ViewState, WhyUnseen,
};
use super::recorded::{Sample, path, point, question, sample};
use crate::wire::Kind;

const DOOR: ThingNumber = ThingNumber(7);
const WALL: ThingNumber = ThingNumber(300);

fn amount(number: f32) -> Amount {
    Amount::new(number).expect("a number")
}

fn position(x: f32, y: f32, z: f32) -> Position {
    Position::new(x, y, z).expect("a place")
}

pub(super) fn samples() -> Vec<Sample> {
    [camera(), options(), selection(), handles()]
        .into_iter()
        .flatten()
        .collect()
}

fn camera() -> Vec<Sample> {
    let stand = CameraStand {
        at: position(1.0, 2.5, -3.0),
        target: Position::default(),
    };
    let sides = [
        ViewSide::Free,
        ViewSide::Top,
        ViewSide::Bottom,
        ViewSide::Front,
        ViewSide::Back,
        ViewSide::Right,
        ViewSide::Left,
    ];
    // Only the first of these is a message by itself. The others hold every choice.
    let mut moves = vec![
        CameraMove::Selection,
        CameraMove::Things(vec![DOOR, WALL]),
        CameraMove::Everything,
        CameraMove::Stand(stand),
        CameraMove::Return(CameraPlace {
            camera: stand,
            side: ViewSide::Top,
            height: amount(12.5),
        }),
        CameraMove::Orbit {
            right: amount(90.0),
            up: amount(-10.0),
        },
        CameraMove::Pan {
            right: amount(120.0),
            up: amount(0.5),
        },
        CameraMove::Zoom {
            factor: amount(2.0),
        },
        CameraMove::Through(DOOR),
        CameraMove::Back {},
    ];
    let rests = Event::CameraMoved {
        scene: path("scenes/island.bsn"),
        camera: ThingAt {
            thing: DOOR,
            translation: Some([1.0, 2.0, 3.0]),
            rotation: Some([0.0, 0.0, 0.0, 1.0]),
            scale: None,
        },
        without_transform: vec![WALL],
    };
    moves.extend(sides.map(CameraMove::Side));
    vec![
        question(MoveCamera {
            to: CameraMove::Selection,
            number: 7,
        }),
        sample("camera_moves", Kind::Question, &moves),
        sample("camera_moved", Kind::Event, &rests),
    ]
}

fn options() -> Vec<Sample> {
    let changes = vec![
        ViewChange::Tool(HandleTool::Select),
        ViewChange::Tool(HandleTool::Move),
        ViewChange::Tool(HandleTool::Turn),
        ViewChange::Tool(HandleTool::Scale),
        ViewChange::Space(HandleSpace::World),
        ViewChange::Space(HandleSpace::Local),
        ViewChange::Snaps(true),
        ViewChange::Steps(SnapSteps::default()),
        ViewChange::Shading(Shading::Lit),
        ViewChange::Shading(Shading::Unlit),
        ViewChange::Shading(Shading::Wireframe),
        ViewChange::Helper {
            kind: HelperKind::Grid,
            shown: true,
        },
        ViewChange::Helper {
            kind: HelperKind::Lights,
            shown: false,
        },
        ViewChange::Helper {
            kind: HelperKind::Cameras,
            shown: false,
        },
        ViewChange::Helper {
            kind: HelperKind::Empty,
            shown: false,
        },
        ViewChange::Speed(amount(4.0)),
        ViewChange::UpIsDown(true),
    ];
    let state = ViewState::default();
    let news = Event::ViewChanged {
        scene: Some(path("assets/village.bsn")),
        state,
    };
    vec![
        question(ReadView {}),
        question(ChangeView { changes, number: 8 }),
        sample("view_state", Kind::Answer, &state),
        sample("view_changed", Kind::Event, &news),
        sample("not_in_view", Kind::Refusal, &Refusal::NotInView),
        sample("not_on_this_card", Kind::Refusal, &Refusal::NotOnThisCard),
    ]
}

fn selection() -> Vec<Sample> {
    let scene = path("assets/village.bsn");
    let what = [
        SelectWhat::Things(vec![DOOR, WALL]),
        SelectWhat::All,
        SelectWhat::At(point(10.5, 20.0)),
        SelectWhat::Between(point(0.0, 0.0), point(100.0, 50.0)),
    ];
    let how = [
        SelectHow::Only,
        SelectHow::Add,
        SelectHow::Remove,
        SelectHow::Switch,
        SelectHow::OnlyIfNew,
    ];
    let selection = Selection::new(vec![WALL, DOOR]);
    let by = NamedThing {
        thing: WALL,
        name: Some(Text::shortened("Wall")),
    };
    let reasons = [
        WhyUnseen::Hidden { by: by.clone() },
        WhyUnseen::NoSize { by: by.clone() },
        WhyUnseen::File { file: None },
        WhyUnseen::NoMesh {},
        WhyUnseen::NoMaterial {},
        WhyUnseen::OutOfView {},
        WhyUnseen::TooFar {},
        WhyUnseen::NoPlace { by: by.clone() },
    ];
    let other = NamedThing {
        thing: DOOR,
        name: None,
    };
    let over = CameraInGame {
        thing: WALL,
        name: by.name.clone(),
        is_on: false,
        over: Some(by.clone()),
        under: Some(by.clone()),
        draws: DrawsIn::PartOfWindow,
        part: PixelSize::new(960, 1080),
    };
    let of_scene = Aims {
        cameras: vec![over, CameraInGame::new(DOOR)],
        lights: vec![ThingNumber(9)],
        first: Some(WALL),
        same_order: Some([by.clone(), other]),
        all_off: true,
    };
    let aims = Event::AimsChanged {
        scene: scene.clone(),
        aims: of_scene,
    };
    let unseen = Event::Unseen {
        scene: scene.clone(),
        thing: DOOR,
        why: Some(WhyUnseen::NoMesh {}),
    };
    let changed = Event::SelectionChanged {
        scene: scene.clone(),
        selection: selection.clone(),
    };
    vec![
        question(Select {
            scene: scene.clone(),
            what: SelectWhat::All,
            how: SelectHow::Switch,
        }),
        question(HideAndLock {
            scene: scene.clone(),
            hidden: vec![DOOR],
            locked: vec![WALL],
        }),
        question(ReadSelection {
            scene: scene.clone(),
        }),
        question(PickThing { scene }),
        question(EndPick {}),
        sample(
            "picked",
            Kind::Answer,
            &[Picked::Thing(DOOR), Picked::Ended {}],
        ),
        sample("select_what", Kind::Question, &what.to_vec()),
        sample("select_how", Kind::Question, &how.to_vec()),
        sample("selection", Kind::Answer, &selection),
        sample("selection_changed", Kind::Event, &changed),
        sample("reasons_why_unseen", Kind::Event, &reasons.to_vec()),
        sample("unseen", Kind::Event, &unseen),
        sample("aims_changed", Kind::Event, &aims),
    ]
}

fn handles() -> Vec<Sample> {
    let ways = [
        ThingMove::Move(position(0.5, 0.0, -1.0)),
        ThingMove::Turn {
            axis: position(0.0, 1.0, 0.0),
            degrees: amount(45.0),
        },
        ThingMove::Scale(position(1.0, 2.0, 1.0)),
        ThingMove::ToTheGround {},
        ThingMove::ToTheView {},
        ThingMove::To {
            translation: Some([1.0, 2.0, 3.0]),
            rotation: None,
            without_transform: vec![WALL],
        },
        ThingMove::LineUp(LineUp::EvenGaps),
    ];
    vec![sample("ways_to_move", Kind::Question, &ways.to_vec())]
}
