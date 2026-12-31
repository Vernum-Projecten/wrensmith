// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag in a scene that the app holds, with the app's side in this test.

use bevy::math::{Vec2, Vec3};
use wrensmith_link::message::{
    Button, ChangeShown, Dragged, FollowDrag, ForgetScene, HandleTool, Input, InputNumber, Key,
    NamedKey, PathInProject, ShowScene, ThingAt, ThingNumber, ViewChange,
};
use wrensmith_scene::{Author, Command, Done, Edit, OpenScene, ThingId};

use super::change;
use crate::pace::tests::{engine, hear, round};
use crate::scene;
use crate::select::{self, Selected};
use crate::tools::table::{Table, button, camera, key, thing, to};
use crate::tools::{TRANSFORM, end_drag, news};
use crate::{gaze, input};

/// The scene as the app holds it, and an engine that draws it.
struct Both {
    scene: OpenScene,
    version: u64,
    table: Table,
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
fn both() -> Both {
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
    fn edit(&mut self, edit: Edit) -> Done {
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

    fn inputs(&mut self, inputs: &[Input]) {
        for given in inputs {
            self.last += 1;
            let world = self.table.app.world_mut();
            input::add(world, self.last.into(), Some(given.clone()));
        }
        hear(&mut self.table.app, &[]);
    }

    /// Presses the button on the handle to the right of a place. Returns where that is, and the number of
    /// the press.
    fn grab(&mut self, middle: Vec3) -> (Vec2, InputNumber) {
        let start = self.table.in_view(middle) + Vec2::new(50.0, 0.0);
        self.inputs(&[to(start), button(Button::Left, true)]);
        (start, self.last.into())
    }

    fn drag_on(&mut self, start: Vec2, by: f32) {
        self.inputs(&[to(start + Vec2::new(by, 0.0))]);
    }

    fn let_go(&mut self) {
        self.inputs(&[button(Button::Left, false)]);
    }

    fn escape(&mut self) {
        let escape = |down| key(Key::Named(NamedKey::Escape), down);
        self.inputs(&[escape(true), escape(false)]);
    }

    fn ask(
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

    fn end(&mut self, press: InputNumber) {
        end_drag(self.table.app.world_mut(), press);
        round(&mut self.table.app);
    }

    fn x(&self, name: &str) -> f32 {
        self.table.inner_place(name).translation.x
    }

    fn select(&mut self, names: &[&str]) {
        self.table.select(names);
    }
}

fn show(table: &mut Table, path: &PathInProject, scene: &OpenScene, version: u64) {
    let pieces = scene.document().hand_over();
    let mut more = u32::try_from(pieces.len()).expect("few pieces");
    for piece in pieces {
        more -= 1;
        let question = ShowScene {
            scene: path.clone(),
            version,
            more,
            piece: piece.into_bytes().into(),
        };
        scene::show(table.app.world_mut(), question).expect("it is in the view");
    }
    table.rounds(4);
}

/// Returns the places of news, and whether the person let go.
fn places(news: Option<Dragged>) -> (Vec<ThingAt>, bool) {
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
