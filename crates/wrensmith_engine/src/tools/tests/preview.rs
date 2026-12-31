// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag in a scene that the app holds, with the app's side in this test.

use bevy::asset::Assets;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::name::Name;
use bevy::ecs::query::With;
use bevy::gizmos::transform_gizmo::TransformGizmoMode;
use bevy::math::{Vec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d};
use bevy::prelude::Cuboid;
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::message::{
    Button, ChangeShown, Dragged, FindPlaces, FollowDrag, ForgetScene, HandleSpace, HandleTool,
    Input, InputNumber, Key, NamedKey, PathInProject, Position, Refusal, ShowScene, ThingAt,
    ThingMove, ThingNumber, ViewChange,
};
use wrensmith_scene::{Author, Command, Done, Edit, Holder, OpenScene, Place, ThingId};

use super::{VIEW_RING_MAJOR, change, grey_ring, near};
use crate::pace::tests::{engine, hear, round};
use crate::questions::find_places;
use crate::scene;
use crate::select::{self, Selected, Twin};
use crate::tools::handles::Pivot;
use crate::tools::preview::goes_on;
use crate::tools::shift::TRANSFORM;
use crate::tools::table::{Table, button, camera, key, thing, to};
use crate::tools::{end_drag, news};
use crate::{gaze, input};

/// The scene as the app holds it, and an engine that draws it.
pub(super) struct Both {
    scene: OpenScene,
    pub(super) version: u64,
    pub(super) table: Table,
    /// The number of the last input.
    last: u64,
}

fn path(name: &str) -> PathInProject {
    PathInProject::try_from(format!("assets/{name}.bsn")).expect("a path")
}

fn at(text: &str) -> OpenScene {
    OpenScene::from_file(text).expect("a scene")
}

/// Two things beside each other, with the tool that moves them.
pub(super) fn both() -> Both {
    let things = [
        camera(),
        thing("One", [0.0; 3], ""),
        thing("Two", [2.0, 0.0, 0.0], ""),
    ];
    let mut app = engine();
    let pixels = wrensmith_link::message::PixelSize::new(1600, 1200).expect("a size");
    let size = wrensmith_link::message::ViewSize::new(pixels, 2.0).expect("a scale");
    input::give(app.world_mut(), &Input::View { size });
    let mut both = Both {
        scene: at(&things.join(" -- ")),
        version: 1,
        table: Table {
            app,
            path: path("a"),
        },
        last: 0,
    };
    both.show();
    change(&mut both.table, &[ViewChange::Tool(HandleTool::Move)]);
    both
}

impl Both {
    /// Gives the engine the whole scene.
    fn show(&mut self) {
        let path = self.table.path.clone();
        show(&mut self.table, &path, &self.scene, self.version);
    }

    /// Changes the scene in the app, and lets the engine follow.
    pub(super) fn edit(&mut self, edit: Edit) -> Done {
        let command = Command::new(Author::Person, vec![edit]);
        let done = self.scene.run(&command).expect("an edit");
        let change = self.scene.document().hand_over_change(&done);
        let question = ChangeShown {
            scene: self.table.path.clone(),
            from: self.version,
            to: self.version + 1,
            change: change.into_bytes().into(),
        };
        self.version += 1;
        scene::change(self.table.app.world_mut(), question).expect("it follows");
        done
    }

    pub(super) fn inputs(&mut self, inputs: &[Input]) {
        for given in inputs {
            self.last += 1;
            let world = self.table.app.world_mut();
            input::add(world, self.last.into(), Some(given.clone()));
        }
        hear(&mut self.table.app, &[]);
    }

    /// Presses the button on the handle to the right of a place. Returns where that is, and the number of
    /// the press.
    pub(super) fn grab(&mut self, middle: Vec3) -> (Vec2, InputNumber) {
        let start = self.table.in_view(middle) + Vec2::new(50.0, 0.0);
        (start, self.grab_at(start))
    }

    pub(super) fn grab_at(&mut self, start: Vec2) -> InputNumber {
        self.inputs(&[to(start), button(Button::Left, true)]);
        self.last.into()
    }

    pub(super) fn drag_on(&mut self, start: Vec2, by: f32) {
        self.inputs(&[to(start + Vec2::new(by, 0.0))]);
    }

    pub(super) fn let_go(&mut self) {
        self.inputs(&[button(Button::Left, false)]);
    }

    fn escape(&mut self) {
        let escape = |down| key(Key::Named(NamedKey::Escape), down);
        self.inputs(&[escape(true), escape(false)]);
    }

    pub(super) fn ask(
        &mut self,
        press: InputNumber,
        with_copies: bool,
        copies: Option<Vec<ThingNumber>>,
    ) -> Option<Dragged> {
        let question = FollowDrag {
            scene: self.table.path.clone(),
            press,
            with_copies,
            copies,
        };
        let news = news(self.table.app.world_mut(), &question);
        round(&mut self.table.app);
        news
    }

    pub(super) fn end(&mut self, press: InputNumber) {
        end_drag(self.table.app.world_mut(), press);
        round(&mut self.table.app);
    }

    fn x(&self, name: &str) -> f32 {
        self.table.inner_place(name).translation.x
    }

    pub(super) fn select(&mut self, names: &[&str]) {
        self.table.select(names);
    }
}

fn show(table: &mut Table, path: &PathInProject, scene: &OpenScene, version: u64) {
    let pieces = scene.document().hand_over();
    let mut more = u32::try_from(pieces.len()).expect("few pieces");
    for (at, piece) in (0..).zip(pieces) {
        more -= 1;
        let question = ShowScene {
            scene: path.clone(),
            version,
            at,
            more,
            piece: piece.into_bytes().into(),
        };
        scene::show(table.app.world_mut(), question).expect("it is in the view");
    }
    table.rounds(4);
}

/// Returns the places of news, and whether the person let go.
pub(super) fn places(news: Option<Dragged>) -> (Vec<ThingAt>, bool) {
    match news {
        Some(Dragged::To { places }) => (places, false),
        Some(Dragged::LetGo { places }) => (places, true),
        other => panic!("{other:?}"),
    }
}

/// Makes the edit of a drag, as the app does.
fn edit_of(place: &ThingAt) -> Edit {
    let [x, y, z] = place.translation.expect("a place");
    Edit::SetValue {
        things: vec![ThingId::from_number(place.thing.0)],
        part: TRANSFORM.to_owned(),
        field: "translation".parse().expect("a field"),
        value: format!("glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }}"),
    }
}

#[test]
fn a_drag_moves_things_in_the_picture_until_the_edit_is_there() {
    let mut both = both();
    let before = both.table.text();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    assert_eq!(both.x("One"), 0.0, "the app did not ask yet");
    let (first, over) = places(both.ask(press, false, None));
    assert_eq!((first.len(), over), (1, false));
    assert_eq!(first[0].translation, Some([both.x("One"), 0.0, 0.0]));
    assert_eq!((first[0].rotation, first[0].scale), (None, None));
    assert_eq!(both.ask(press, false, None), None, "nothing is new");
    both.drag_on(start, 120.0);
    let (second, _) = places(both.ask(press, false, None));
    assert_ne!(first, second);
    both.let_go();
    let (last, over) = places(both.ask(press, false, None));
    assert!(over);
    assert_eq!(last, second);
    let there = both.x("One");
    assert!(there > 0.5, "{there}");
    assert_eq!(both.table.text(), before, "it is no edit");
    // Nothing jumps from here on.
    both.edit(edit_of(&last[0]));
    round(&mut both.table.app);
    assert_eq!(both.x("One").to_bits(), there.to_bits());
    both.end(press);
    assert_eq!(both.x("One").to_bits(), there.to_bits());
    assert_eq!(both.x("Two"), 2.0);
    both.table.rest();
}

#[test]
fn a_drag_without_an_edit_goes_back() {
    let mut both = both();
    both.select(&["One", "Two"]);
    let (start, press) = both.grab(Vec3::X);
    both.drag_on(start, 40.0);
    places(both.ask(press, false, None));
    assert!(both.x("One") > 0.1);
    // The app can end it while the button is still down.
    both.end(press);
    assert_eq!((both.x("One"), both.x("Two")), (0.0, 2.0));
    both.drag_on(start, 120.0);
    assert_eq!((both.x("One"), both.x("Two")), (0.0, 2.0));
    assert_eq!(both.ask(press, false, None), Some(Dragged::Nothing {}));
    both.table.rest();
}

#[test]
fn escape_takes_a_drag_back_at_once() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 80.0);
    places(both.ask(press, false, None));
    both.escape();
    assert_eq!(both.x("One"), 0.0);
    assert_eq!(both.ask(press, false, None), Some(Dragged::Nothing {}));
    both.end(press);
    both.let_go();
    assert_eq!(both.x("One"), 0.0);
    both.table.rest();
}

#[test]
fn a_press_that_moves_nothing_is_no_drag() {
    let mut both = both();
    both.select(&["One"]);
    let next = InputNumber::from(both.last + 3);
    assert_eq!(both.ask(next, false, None), None, "it did not come yet");
    let (_, press) = both.grab(Vec3::ZERO);
    assert_eq!(press.get(), next.get() - 1);
    assert_eq!(both.ask(press, false, None), None, "it can still be one");
    both.let_go();
    assert_eq!(both.ask(press, false, None), Some(Dragged::Nothing {}));
    // Beside the handles it draws a box.
    both.inputs(&[to(Vec2::splat(5.0)), button(Button::Left, true)]);
    let press = both.last.into();
    assert_eq!(both.ask(press, false, None), Some(Dragged::Nothing {}));
}

/// The question goes another way than the inputs, and a slow engine hears many of them at once.
#[test]
fn a_question_after_the_drag_still_gets_its_places() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 80.0);
    both.let_go();
    assert_eq!(both.x("One"), 0.0);
    let (last, over) = places(both.ask(press, false, None));
    assert!(over);
    let x = last[0].translation.expect("a place")[0];
    assert!(x > 0.5, "{x}");
    both.edit(edit_of(&last[0]));
    both.end(press);
    assert_eq!(both.x("One").to_bits(), x.to_bits());
}

#[test]
fn copies_move_and_the_first_ones_stay() {
    for keeps in [true, false] {
        let mut both = both();
        both.select(&["One"]);
        let (start, press) = both.grab(Vec3::ZERO);
        assert_eq!(both.ask(press, true, None), None, "nothing moves yet");
        both.drag_on(start, 80.0);
        let one = both.table.thing("One");
        let wanted = Dragged::Copy {
            things: vec![ThingNumber(one.number())],
        };
        assert_eq!(both.ask(press, true, None), Some(wanted));
        assert_eq!(both.x("One"), 0.0);
        let things = vec![one];
        let copies = both.edit(Edit::Duplicate { things }).changes.added;
        let numbers = copies.iter().map(|copy| ThingNumber(copy.number()));
        let numbers: Vec<_> = numbers.collect();
        let (moved, _) = places(both.ask(press, true, Some(numbers.clone())));
        assert_eq!(moved[0].thing, numbers[0]);
        assert_eq!(both.x("One"), 0.0);
        assert!(both.x("One2") > 0.5);
        assert_eq!(both.table.selected(), ["One2"]);
        if keeps {
            both.let_go();
            let (last, over) = places(both.ask(press, true, Some(numbers)));
            assert!(over);
            both.edit(edit_of(&last[0]));
            both.end(press);
            assert!(both.x("One2") > 0.5);
            assert_eq!(both.table.selected(), ["One2"]);
        } else {
            both.escape();
            assert_eq!(both.table.selected(), ["One"]);
            both.edit(Edit::Remove { things: copies });
            both.end(press);
            assert_eq!(both.table.selected(), ["One"]);
        }
        assert_eq!(both.x("One"), 0.0);
    }
}

#[test]
fn copies_that_the_app_could_not_make_leave_everything_in_its_place() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 80.0);
    assert!(matches!(
        both.ask(press, true, None),
        Some(Dragged::Copy { .. })
    ));
    let answer = both.ask(press, true, Some(Vec::new()));
    assert_eq!(answer, Some(Dragged::Nothing {}));
    both.drag_on(start, 120.0);
    assert_eq!((both.x("One"), both.x("Two")), (0.0, 2.0));
}

#[test]
fn a_drag_goes_on_with_what_somebody_else_leaves() {
    let mut both = both();
    both.select(&["One", "Two"]);
    let (start, press) = both.grab(Vec3::X);
    both.drag_on(start, 40.0);
    places(both.ask(press, false, None));
    // An agent moves one of them, and that would jump back with the next picture.
    let two = both.table.thing("Two");
    both.edit(edit_of(&ThingAt {
        thing: ThingNumber(two.number()),
        translation: Some([9.0, 0.0, 0.0]),
        rotation: None,
        scale: None,
    }));
    let before = both.x("Two");
    round(&mut both.table.app);
    assert!(both.x("Two") < 4.0, "{before}");
    let one = both.table.thing("One");
    both.edit(Edit::Remove { things: vec![one] });
    both.drag_on(start, 80.0);
    places(both.ask(press, false, None));
    assert!(both.x("Two") > 2.5);
    assert_eq!(both.table.selected(), ["Two"]);
    both.end(press);
    assert_eq!(both.x("Two"), 9.0, "the scene has it there");
}

/// The app sends the whole scene again when a change did not fit.
#[test]
fn a_scene_that_comes_again_keeps_the_camera_and_the_selection() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 80.0);
    let (last, _) = places(both.ask(press, false, None));
    let world = both.table.app.world_mut();
    crate::tools::hand::slide(world, Vec2::new(30.0, 10.0));
    let look = gaze::now(world).expect("a look").0;
    both.show();
    let world = both.table.app.world_mut();
    let now = gaze::now(world).expect("a look").0;
    assert!(now.target.distance(look.target) < 1e-4, "{now:?} {look:?}");
    assert_eq!(both.table.selected(), ["One"]);
    let (again, over) = places(both.ask(press, false, None));
    assert!(over, "the handles are new");
    assert_eq!(again, last);
    both.end(press);
    assert_eq!(both.x("One"), 0.0);

    // Something goes while another scene is in the view.
    let other = at(&camera());
    show(&mut both.table, &path("b"), &other, 50);
    let one = Edit::Remove {
        things: vec![ThingId::from_number(last[0].thing.0)],
    };
    let done = both.scene.run(&Command::new(Author::Person, vec![one]));
    assert!(done.is_ok());
    both.show();
    assert_eq!(both.table.selected(), [""; 0]);
    let now = gaze::now(both.table.app.world_mut()).expect("a look").0;
    assert!(now.target.distance(look.target) < 1e-4, "{now:?} {look:?}");
}

#[test]
fn a_scene_that_closed_is_forgotten() {
    let mut both = both();
    both.select(&["One"]);
    let first = both.table.path.clone();
    let two = both.table.thing("Two");
    show(&mut both.table, &path("b"), &at(&camera()), 50);
    let ForgetScene { scene } = ForgetScene { scene: first };
    let world = both.table.app.world_mut();
    scene::forget(world, &scene);
    assert_eq!(world.resource::<Selected>().of(&scene).len(), 0);
    assert_eq!(scene::in_view(world), Some(&path("b")), "another one stays");
    let how = wrensmith_link::message::SelectHow::Only;
    select::select(world, &path("b"), vec![two], how);
    scene::forget(world, &path("b"));
    assert_eq!(scene::in_view(world), None);
    assert_eq!(world.resource::<Selected>().of(&path("b")).len(), 0);
}

/// The person can grab the next thing before the app is done with the drag before.
#[test]
fn every_drag_goes_back_that_the_app_ends_without_an_edit() {
    let mut both = both();
    let mut presses = Vec::new();
    for (name, x) in [("One", 0.0), ("Two", 2.0)] {
        both.select(&[name]);
        let (start, press) = both.grab(Vec3::new(x, 0.0, 0.0));
        both.drag_on(start, 80.0);
        places(both.ask(press, false, None));
        both.let_go();
        assert!(both.x(name) > x + 0.5);
        presses.push(press);
    }
    both.end(presses[0]);
    assert_eq!(both.x("One"), 0.0);
    assert!(both.x("Two") > 2.5, "that one is not over");
    both.end(presses[1]);
    assert_eq!((both.x("One"), both.x("Two")), (0.0, 2.0));
}

#[test]
fn the_end_of_a_drag_leaves_the_next_one_of_the_same_thing() {
    let mut both = both();
    both.select(&["One"]);
    let (start, first) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    places(both.ask(first, false, None));
    both.let_go();
    let there = both.x("One");
    let (start, second) = both.grab(Vec3::new(there, 0.0, 0.0));
    both.drag_on(start, 40.0);
    places(both.ask(second, false, None));
    let now = both.x("One");
    assert!(now > there + 0.1, "{there} {now}");
    end_drag(both.table.app.world_mut(), first);
    assert_eq!(both.x("One"), now);
    both.end(second);
    assert_eq!(both.x("One"), 0.0);
}

/// The app ends each drag that it knows. When it does not, the engine does not wait for all of them.
#[test]
fn several_drags_wait_for_their_edits_but_not_without_an_end() {
    let mut both = both();
    let drag = |both: &mut Both, name: &str| {
        both.select(&[name]);
        let (start, press) = both.grab(Vec3::new(both.x(name), 0.0, 0.0));
        both.drag_on(start, 20.0);
        places(both.ask(press, false, None));
        both.let_go();
        press
    };
    drag(&mut both, "One");
    let there = both.x("One");
    assert!(there > 0.05, "{there}");
    let mut last = drag(&mut both, "Two");
    for _ in 0..6 {
        last = drag(&mut both, "Two");
    }
    assert_eq!(both.x("One"), there);
    both.end(last);
    drag(&mut both, "Two");
    assert_eq!(both.x("One"), there, "there is room again");
    drag(&mut both, "Two");
    assert_eq!(both.x("One"), 0.0);
}

/// A game can only change the picture, and after a drag that shows what the scene has.
#[test]
fn the_end_of_a_drag_shows_the_scene_again() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    let (last, _) = places(both.ask(press, false, None));
    both.let_go();
    assert!(both.x("One") > 0.1);
    both.edit(edit_of(&last[0]));
    // A system of the game moves the thing on before the app says that the drag is done.
    let world = both.table.app.world_mut();
    let mut things = world.query::<(&Name, &mut Transform)>();
    let mut things = things.iter_mut(world);
    let (_, mut one) = things
        .find(|(name, _)| name.as_str() == "One")
        .expect("one");
    one.translation.x = 42.0;
    both.end(press);
    assert_eq!(last[0].translation, Some([both.x("One"), 0.0, 0.0]));
}

/// The handles stand where the selection is, and without one they are away. An agent can change it at any time.
#[test]
fn a_drag_goes_on_when_the_selection_changes() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    let (before, _) = places(both.ask(press, false, None));
    both.select(&[]);
    round(&mut both.table.app);
    both.drag_on(start, 80.0);
    let (after, _) = places(both.ask(press, false, None));
    assert_eq!(after[0].thing, before[0].thing);
    let x = |places: &[ThingAt]| places[0].translation.expect("a place")[0];
    assert!(x(&after) > x(&before) * 1.5, "{after:?}");
}

#[test]
fn a_scene_that_closes_ends_its_drag() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    let (there, _) = places(both.ask(press, false, None));
    let scene = both.table.path.clone();
    scene::forget(both.table.app.world_mut(), &scene);
    assert!(!goes_on(both.table.app.world()));
    both.drag_on(start, 80.0);
    assert_eq!(
        places(both.ask(press, false, None)),
        (there, true),
        "its end"
    );
}

/// The selection is the same as before, and what an agent puts into it belongs to it.
#[test]
fn the_line_goes_around_what_is_in_a_selected_thing_now() {
    let mut both = both();
    let cube = Mesh::from(Cuboid::from_length(1.0));
    let mesh = both.table.app.world_mut().resource_mut::<Assets<Mesh>>();
    let mesh = mesh.into_inner().add(cube);
    let [one, two] = ["One", "Two"].map(|name| both.table.entity(both.table.thing(name)));
    for thing in [one, two] {
        let mut thing = both.table.app.world_mut().entity_mut(thing);
        thing.insert(Mesh3d(mesh.clone()));
    }
    both.select(&["One"]);
    both.table.rest();
    let has_line = |both: &mut Both, thing: Entity| {
        let world = both.table.app.world_mut();
        let mut twins = world.query_filtered::<&ChildOf, With<Twin>>();
        twins.iter(world).any(|of| of.parent() == thing)
    };
    assert!(has_line(&mut both, one) && !has_line(&mut both, two));
    into_one(&mut both);
    both.table.rest();
    assert!(has_line(&mut both, one) && has_line(&mut both, two));
    let out = Edit::Move {
        things: vec![both.table.thing("Two")],
        place: Place::LastIn(Holder::Top),
    };
    both.edit(out);
    both.table.rest();
    assert!(has_line(&mut both, one) && !has_line(&mut both, two));
}

pub(super) fn find(both: &mut Both, name: &str, version: u64) -> Result<Vec<ThingAt>, Refusal> {
    let thing = both.table.thing(name);
    let question = FindPlaces {
        scene: both.table.path.clone(),
        version,
        things: vec![ThingNumber(thing.number())],
        by: ThingMove::Move(Position::new(0.0, 3.0, 0.0).expect("a way")),
        space: HandleSpace::World,
    };
    find_places(both.table.app.world_mut(), &question).map(|found| found.places)
}

/// Puts the second thing into the first one.
pub(super) fn into_one(both: &mut Both) {
    let (one, two) = (both.table.thing("One"), both.table.thing("Two"));
    both.edit(Edit::Move {
        things: vec![two],
        place: Place::LastIn(Holder::Thing {
            thing: one,
            relationship: "bevy_ecs::hierarchy::Children".to_owned(),
        }),
    });
}

/// Escape takes the drag back and leaves what the agent did, so no drag may be in that.
#[test]
fn an_agent_moves_a_thing_from_where_the_scene_has_it_during_a_drag() {
    let mut both = both();
    // What is inside a thing that is dragged moves along in the picture.
    into_one(&mut both);
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 80.0);
    places(both.ask(press, false, None));
    let there = both.x("One");
    assert!(there > 0.5);
    let version = both.version;
    for (name, x) in [("One", 0.0), ("Two", 2.0)] {
        let found = find(&mut both, name, version).expect("places");
        assert_eq!(found[0].translation, Some([x, 3.0, 0.0]), "{name}");
    }
    assert_eq!(
        both.x("One").to_bits(),
        there.to_bits(),
        "the picture stays"
    );
    let found = find(&mut both, "One", version).expect("places");
    both.edit(edit_of(&found[0]));
    both.escape();
    let place = both.table.inner_place("One").translation;
    assert_eq!(place, Vec3::new(0.0, 3.0, 0.0));
}

#[test]
fn places_come_only_for_the_version_in_the_view() {
    let mut both = both();
    let version = both.version;
    for other in [version - 1, version + 1] {
        assert_eq!(find(&mut both, "One", other), Err(Refusal::OtherVersion));
    }
    assert!(find(&mut both, "One", version).is_ok());
}

/// Where the handles are, in the world.
fn handles(both: &mut Both) -> Vec3 {
    let world = both.table.app.world_mut();
    let mut pivots = world.query_filtered::<&GlobalTransform, With<Pivot>>();
    pivots.single(world).expect("the handles").translation()
}

/// The things and the handles are drawn in one picture, and what is inside a thing is too.
#[test]
fn the_handles_and_the_things_are_at_one_place_in_each_picture() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    places(both.ask(press, false, None));
    for by in [60.0, 80.0, 100.0] {
        both.drag_on(start, by);
        let thing = both.table.place("One").translation();
        assert!(thing.x > 0.1);
        assert!(near(handles(&mut both), thing, 1e-4), "{thing}");
    }
}

#[test]
fn a_drag_turns_and_scales_in_the_picture_too() {
    for tool in [HandleTool::Turn, HandleTool::Scale] {
        let mut both = both();
        change(&mut both.table, &[ViewChange::Tool(tool)]);
        both.select(&["One"]);
        let before = both.table.inner_place("One");
        round(&mut both.table.app);
        let press = if tool == HandleTool::Turn {
            // The grey ring goes around the thing, and a pull along it turns that.
            let ring = grey_ring(&mut both.table.app, TransformGizmoMode::Rotate);
            let start = ring.transform_point(Vec3::X * VIEW_RING_MAJOR);
            let start = both.table.in_view(start);
            let press = both.grab_at(start);
            both.inputs(&[to(start + Vec2::new(0.0, 60.0))]);
            press
        } else {
            let (start, press) = both.grab(Vec3::ZERO);
            both.drag_on(start, 60.0);
            press
        };
        let (moved, _) = places(both.ask(press, false, None));
        let now = both.table.inner_place("One");
        assert_eq!(now.translation, before.translation);
        let (turn, scale) = (now.rotation.to_array(), now.scale.to_array());
        // It turns around its own middle, so it stays where it is.
        let place = before.translation.to_array();
        let place = (tool == HandleTool::Turn).then_some(place);
        assert_eq!(moved[0].translation, place);
        if tool == HandleTool::Turn {
            assert_ne!(now.rotation, before.rotation);
            assert_eq!((moved[0].rotation, moved[0].scale), (Some(turn), None));
        } else {
            assert_ne!(now.scale, before.scale);
            assert_eq!((moved[0].rotation, moved[0].scale), (None, Some(scale)));
        }
        both.end(press);
        assert_eq!(both.table.inner_place("One"), before);
    }
}

#[test]
fn a_drag_of_another_scene_has_no_news() {
    let mut both = both();
    both.select(&["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 80.0);
    let question = FollowDrag {
        scene: path("b"),
        press,
        with_copies: false,
        copies: None,
    };
    let world = both.table.app.world_mut();
    assert_eq!(news(world, &question), Some(Dragged::Nothing {}));
    round(&mut both.table.app);
    assert_eq!(both.x("One"), 0.0, "and nothing moves");
}
