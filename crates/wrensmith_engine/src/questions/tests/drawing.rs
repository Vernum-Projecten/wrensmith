// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How many pictures the questions about a scene of the app cost.

use bevy::app::App;
use bevy::asset::Assets;
use bevy::mesh::{Mesh, Mesh3d};
use bevy::prelude::Cuboid;
use wrensmith_link::app::{AskError, Pending};
use wrensmith_link::message::{
    Button, ChangeShown, ChangeView, CompleteValues, DescribeTypes, Dragged, EndDrag, EndPick,
    FindPlaces, FollowDrag, ForgetScene, HandleSpace, HandleTool, HideAndLock, Input, InputNumber,
    Key, NamedKey, PickThing, Picked, PixelSize, Position, ReadSelection, ReadValues, Refusal,
    Select, SelectHow, SelectWhat, ThingMove, ThingNumber, ViewChange, ViewSize,
};
use wrensmith_scene::{Author, Command, Edit, ThingId};

use super::Asker;
use super::copy::Held;
use crate::desk::{LONG, Outcome, scene};
use crate::input;
use crate::pace::tests::{hear, round, settle};
use crate::scene::ShownScene;
use crate::tools::table::{button, camera, key, thing, to};

/// The number of the only press.
const PRESS: u64 = 2;

fn held(asker: &mut Asker) -> Outcome<Held> {
    let pixels = PixelSize::new(1600, 1200).ok_or("a size")?;
    let size = ViewSize::new(pixels, 2.0).ok_or("a scale")?;
    input::give(asker.app.world_mut(), &Input::View { size });
    let things = [camera(), thing("One", [0.0; 3], "")];
    Held::new(&things.join(" -- "))
}

fn one(held: &Held) -> Outcome<ThingId> {
    let document = held.scene.document();
    let mut all = document.all_things().into_iter();
    let one = all.find(|thing| {
        let name = document.thing(*thing).and_then(|thing| thing.name());
        name.is_some_and(|name| name.raw() == "One")
    });
    Ok(one.ok_or("the thing")?)
}

fn number(thing: ThingId) -> ThingNumber {
    ThingNumber(thing.number())
}

fn duplicate_one(held: &mut Held) -> Outcome<(Vec<ThingNumber>, ChangeShown)> {
    let things = vec![one(held)?];
    let command = Command::new(Author::Person, vec![Edit::Duplicate { things }]);
    let mut copies = Vec::new();
    let change = held.change(|scene| {
        let done = scene.run(&command).expect("an edit");
        copies = done.changes.added.iter().copied().map(number).collect();
        done
    });
    Ok((copies, change))
}

#[test]
fn a_question_about_the_copy_draws_when_it_changes_something_to_see() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = Asker::in_project(around.path())?;
    let mut held = held(&mut asker)?;
    let forget = ForgetScene { scene: scene() };
    // An engine draws an empty view when it starts.
    asker.pictures(forget.clone())?;
    assert_eq!(asker.pictures(forget.clone())?, 0, "nothing is there");
    let mut shown = 0;
    for piece in held.pieces() {
        shown += asker.pictures(piece)?;
    }
    assert!(shown > 0, "ShowScene");
    settle(&mut asker.app);
    let complete = CompleteValues {
        values: Vec::new(),
        scene: None,
    };
    let find = FindPlaces {
        scene: scene(),
        version: 0,
        things: vec![number(one(&held)?)],
        by: ThingMove::Move(Position::new(1.0, 0.0, 0.0).ok_or("a place")?),
        space: HandleSpace::World,
    };
    let press = InputNumber::from(PRESS);
    let quiet = [
        asker.pictures(complete)?,
        asker.pictures(find)?,
        asker.pictures(EndDrag { press })?,
        asker.pictures(DescribeTypes {
            types: vec!["bevy_light::point_light::PointLight".into()],
        })?,
        asker.pictures(ReadValues {
            scene: scene(),
            version: 0,
            thing: number(one(&held)?),
        })?,
    ];
    assert_eq!(quiet, [0; 5], "nothing changed");
    let (_, change) = duplicate_one(&mut held)?;
    assert!(asker.pictures(change.clone())? > 0, "ChangeShown");
    let (pictures, answer) = asker.asks(change)?;
    assert_eq!(answer, Err(AskError::Refused(Refusal::OtherVersion)));
    assert_eq!(pictures, 0, "a change that does not fit");
    assert!(asker.pictures(forget.clone())? > 0, "ForgetScene");
    assert_eq!(asker.pictures(forget)?, 0, "it is gone already");
    Ok(())
}

/// The app asks right behind the click. Each button has a round of its own.
#[test]
fn what_is_selected_is_told_after_the_click_before_the_question() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = Asker::in_project(around.path())?;
    let held = held(&mut asker)?;
    for piece in held.pieces() {
        asker.pictures(piece)?;
    }
    settle(&mut asker.app);
    let click = [
        to((400.0, 300.0).into()),
        button(Button::Left, true),
        button(Button::Left, false),
    ];
    for (number, given) in (1_u64..).zip(click) {
        input::add(asker.app.world_mut(), number.into(), Some(given));
    }
    let answer = asker.editor.ask(ReadSelection { scene: scene() }, LONG);
    super::hear(&asker.link, &mut asker.app)?;
    for _ in 0..5 {
        input::give_round(asker.app.world_mut());
        super::work(asker.app.world_mut());
        round(&mut asker.app);
    }
    assert_eq!(answer.wait()?.things, [number(one(&held)?)]);
    Ok(())
}

/// A field of the app asks for a thing, and the selection stays.
#[test]
fn a_click_answers_the_question_for_a_thing_and_selects_nothing() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut hand = Hand::on_one(Asker::in_project(around.path())?)?;
    hand.does(button(Button::Left, false));
    let one = one(&hand.held)?;
    give_cube(&mut hand.asker.app, one)?;
    let thing = number(one);
    let (beside, middle) = ((20.0, 580.0), (400.0, 300.0));
    let question = PickThing { scene: scene() };
    let waits = hand.waits(question.clone())?;
    for (from, to) in [(beside, beside), (middle, (600.0, 500.0))] {
        hand.goes(from, to);
        assert!(
            crate::questions::is_picking(hand.asker.app.world()),
            "{from:?} to {to:?}"
        );
    }
    hand.goes(middle, middle);
    assert_eq!(waits.wait()?, Picked::Thing(thing));
    let selection = ReadSelection { scene: scene() };
    let (_, selected) = hand.asker.asks(selection)?;
    assert_eq!(selected?.things, [thing], "the drag and the clicks left it");

    let first = hand.waits(question.clone())?;
    let second = hand.waits(question.clone())?;
    assert_eq!(first.wait()?, Picked::Ended {}, "another question came");
    hand.does(key(Key::Named(NamedKey::Escape), true));
    assert_eq!(second.wait()?, Picked::Ended {}, "Escape");
    let third = hand.waits(question)?;
    hand.asker.pictures(EndPick {})?;
    assert_eq!(third.wait()?, Picked::Ended {}, "the field closed");
    Ok(())
}

/// As for a selection, a click goes past what a person hid or locked.
#[test]
fn a_hidden_or_locked_thing_answers_no_click() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut hand = Hand::on_one(Asker::in_project(around.path())?)?;
    hand.does(button(Button::Left, false));
    let one = one(&hand.held)?;
    give_cube(&mut hand.asker.app, one)?;
    let middle = (400.0, 300.0);
    let waits = hand.waits(PickThing { scene: scene() })?;
    let all = || vec![number(one)];
    for (hidden, locked) in [(all(), vec![]), (vec![], all())] {
        let scene = scene();
        hand.asker.pictures(HideAndLock {
            scene,
            hidden,
            locked,
        })?;
        hand.goes(middle, middle);
        assert!(crate::questions::is_picking(hand.asker.app.world()));
    }
    let (hidden, locked) = (vec![], vec![]);
    let scene = scene();
    hand.asker.pictures(HideAndLock {
        scene,
        hidden,
        locked,
    })?;
    hand.goes(middle, middle);
    assert_eq!(waits.wait()?, Picked::Thing(number(one)));
    Ok(())
}

/// Gives a thing a body, because a click finds nothing else.
fn give_cube(app: &mut App, thing: ThingId) -> Outcome<()> {
    let world = app.world_mut();
    let cube = Cuboid::from_length(1.0);
    let mesh = world.resource_mut::<Assets<Mesh>>().into_inner().add(cube);
    let entity = world.resource::<ShownScene>().entity_of(thing);
    world
        .entity_mut(entity.ok_or("the thing")?)
        .insert(Mesh3d(mesh));
    Ok(())
}

/// The side of the app in a drag.
struct Hand {
    asker: Asker,
    held: Held,
    last: u64,
}

impl Hand {
    /// Presses the button on the arrow of X.
    fn on_one(asker: Asker) -> Outcome<Self> {
        let mut asker = asker;
        let held = held(&mut asker)?;
        for piece in held.pieces() {
            asker.pictures(piece)?;
        }
        let changes = vec![ViewChange::Tool(HandleTool::Move)];
        asker.pictures(ChangeView { changes, number: 0 })?;
        asker.pictures(Select {
            scene: scene(),
            what: SelectWhat::Things(vec![number(one(&held)?)]),
            how: SelectHow::Only,
        })?;
        settle(&mut asker.app);
        let last = 0;
        let mut hand = Self { asker, held, last };
        hand.does(to((450.0, 300.0).into()));
        hand.does(button(Button::Left, true));
        assert_eq!(hand.last, PRESS);
        Ok(hand)
    }

    /// Returns how many pictures an input costs.
    fn does(&mut self, given: Input) -> usize {
        self.last += 1;
        let app = &mut self.asker.app;
        input::add(app.world_mut(), self.last.into(), Some(given));
        hear(app, &[]);
        let (mut pictures, mut still) = (0, 0);
        while still < 5 {
            let draws = round(app);
            pictures += usize::from(draws);
            still = if draws { 0 } else { still + 1 };
        }
        pictures
    }

    /// Asks for a thing, and lets the engine hear it.
    fn waits(&mut self, question: PickThing) -> Outcome<Pending<Picked>> {
        let asker = &mut self.asker;
        let answer = asker.editor.ask(question, LONG);
        super::hear(&asker.link, &mut asker.app)?;
        super::work(asker.app.world_mut());
        settle(&mut asker.app);
        Ok(answer)
    }

    /// Presses at one place and lets go at another one.
    fn goes(&mut self, (from_x, from_y): (f32, f32), (to_x, to_y): (f32, f32)) {
        self.does(to((from_x, from_y).into()));
        self.does(button(Button::Left, true));
        self.does(to((to_x, to_y).into()));
        self.does(button(Button::Left, false));
    }

    fn drags_to(&mut self, x: f32) {
        self.does(to((450.0 + x, 300.0).into()));
    }

    fn follows(
        &mut self,
        copies: Option<&[ThingNumber]>,
        with_copies: bool,
    ) -> Outcome<(usize, Dragged)> {
        let (pictures, answer) = self.asker.asks(FollowDrag {
            scene: scene(),
            press: PRESS.into(),
            with_copies,
            copies: copies.map(<[ThingNumber]>::to_vec),
        })?;
        Ok((pictures, answer.map_err(|why| format!("{why:?}"))?))
    }
}

#[test]
fn the_places_of_a_drag_come_without_a_picture() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut hand = Hand::on_one(Asker::in_project(around.path())?)?;
    hand.drags_to(20.0);
    let (_, first) = hand.follows(None, false)?;
    assert!(matches!(first, Dragged::To { .. }), "{first:?}");
    for x in [40.0, 60.0] {
        hand.drags_to(x);
        let (pictures, news) = hand.follows(None, false)?;
        assert!(matches!(news, Dragged::To { .. }), "{news:?}");
        assert_eq!(pictures, 0, "the picture came with the pointer");
    }
    hand.does(button(Button::Left, false));
    let (pictures, news) = hand.follows(None, false)?;
    assert!(matches!(news, Dragged::LetGo { .. }), "{news:?}");
    assert_eq!(pictures, 0);
    let press = PRESS.into();
    assert!(
        hand.asker.pictures(EndDrag { press })? > 0,
        "the thing goes back"
    );
    Ok(())
}

#[test]
fn copies_that_come_into_a_drag_are_drawn_once_they_are_there() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut hand = Hand::on_one(Asker::in_project(around.path())?)?;
    hand.drags_to(20.0);
    let (pictures, wish) = hand.follows(None, true)?;
    assert!(matches!(wish, Dragged::Copy { .. }), "{wish:?}");
    assert_eq!(pictures, 0, "nothing moved yet");
    let (copies, change) = duplicate_one(&mut hand.held)?;
    hand.asker.pictures(change)?;
    let (pictures, news) = hand.follows(Some(&copies), true)?;
    assert!(matches!(news, Dragged::To { .. }), "{news:?}");
    assert!(pictures > 0, "the copies are where the pointer is");
    hand.drags_to(40.0);
    let (pictures, news) = hand.follows(Some(&copies), true)?;
    assert!(matches!(news, Dragged::To { .. }), "{news:?}");
    assert_eq!(pictures, 0, "the picture came with the pointer");
    Ok(())
}
