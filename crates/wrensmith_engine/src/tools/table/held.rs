// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The side of the app at the table: it holds the scene, and makes one edit of each drag as `wrensmith_desk` does.
//!
//! It is much simpler, because it only has to let the engine show something. What the app really does with a drag is
//! tested in `src/tests/drags.rs` and `src/tests/turns.rs` of `wrensmith_desk`, and with both in `tests/it/desk.rs`.

use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::message::{
    Button, ChangeShown, Dragged, FindPlaces, FollowDrag, HandleSpace, Input, InputNumber,
    PathInProject, ShowScene, ThingAt, ThingMove, ThingNumber,
};
use wrensmith_scene::{Author, Command, Document, Done, Edit, Gesture, OpenScene, ThingId};

use super::Table;
use crate::pace::tests::round;
use crate::questions::find_places;
use crate::scene;
use crate::tools::{end_drag, news};

/// The key of the part that holds the place of a thing.
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// The scene as the app holds it.
#[derive(Resource)]
pub(crate) struct Held {
    pub(crate) scene: OpenScene,
    /// The version that the engine has.
    pub(crate) version: u64,
    drag: Option<Drag>,
    has_shift: bool,
    /// How many drags there were.
    count: u64,
}

struct Drag {
    press: InputNumber,
    gesture: Gesture,
    with_copies: bool,
    copies: Option<Vec<ThingId>>,
    newest: Vec<ThingAt>,
}

impl Held {
    pub(crate) fn new(text: &str) -> Self {
        Self {
            scene: OpenScene::from_file(text).expect("a scene"),
            version: 1,
            drag: None,
            has_shift: false,
            count: 0,
        }
    }

    /// Notes what the app sees of an input before the engine has it.
    pub(super) fn note(&mut self, press: InputNumber, input: &Input) {
        match input {
            Input::Modifiers { down } => self.has_shift = down.shift,
            Input::Button {
                button: Button::Left,
                down: true,
            } => {
                self.count += 1;
                self.drag = Some(Drag {
                    press,
                    gesture: Gesture(self.count),
                    with_copies: self.has_shift,
                    copies: None,
                    newest: Vec::new(),
                });
            }
            _ => {}
        }
    }

    pub(crate) fn show(&self, world: &mut World, path: &PathInProject) {
        let pieces = self.scene.document().hand_over();
        let mut more = u32::try_from(pieces.len()).expect("few pieces");
        for (at, piece) in (0..).zip(pieces) {
            more -= 1;
            let question = ShowScene {
                scene: path.clone(),
                version: self.version,
                at,
                more,
                piece: piece.into_bytes().into(),
            };
            scene::show(world, question).expect("it is in the view");
        }
    }
}

impl Held {
    /// Changes the scene, and lets the engine follow. Returns nothing when `go` changed nothing.
    pub(crate) fn change(
        &mut self,
        world: &mut World,
        path: &PathInProject,
        go: impl FnOnce(&mut OpenScene) -> Option<Done>,
    ) -> Option<Done> {
        let done = go(&mut self.scene)?;
        let change = self.scene.document().hand_over_change(&done);
        let from = self.version;
        self.version += 1;
        let question = ChangeShown {
            scene: path.clone(),
            from,
            to: self.version,
            change: change.into_bytes().into(),
        };
        scene::change(world, question).expect("it follows");
        Some(done)
    }
}

impl Table {
    /// Puts another scene of the app into the view. A drag that goes on becomes an edit before that.
    pub(crate) fn show(&mut self, path: &PathInProject, text: &str) {
        let version = self.held.version;
        let drag = self.held.drag.take();
        if let Some(drag) =
            drag.filter(|_| scene::has_version(self.app.world(), &self.path, version))
        {
            self.keep(&drag);
        }
        let version = self.held.version + 1;
        self.held = Held::new(text);
        self.held.version = version;
        self.path = path.clone();
        self.show_again();
    }

    /// Gives the engine the whole scene once more.
    pub(crate) fn show_again(&mut self) {
        self.held.show(self.app.world_mut(), &self.path);
        self.rounds(4);
    }

    /// Changes the scene in the app, and lets the engine follow.
    pub(crate) fn change(&mut self, go: impl FnOnce(&mut OpenScene) -> Option<Done>) -> Done {
        let world = self.app.world_mut();
        self.held.change(world, &self.path, go).expect("an edit")
    }

    pub(crate) fn edits(&mut self, edits: Vec<Edit>) -> Done {
        self.change(|scene| scene.run(&Command::new(Author::Person, edits)).ok())
    }

    pub(crate) fn undo(&mut self) {
        self.change(|scene| scene.undo().expect("a list"));
        self.rounds(2);
    }

    /// Returns how many steps can be taken back.
    pub(crate) fn steps(&mut self) -> usize {
        let steps = self.held.scene.steps();
        steps.filter(|step| step.is_done).count()
    }

    /// Moves things as an agent asks for it: the engine finds the places, and the app makes the edit.
    pub(crate) fn moves(&mut self, things: &[ThingId], by: ThingMove, space: HandleSpace) {
        let question = FindPlaces {
            scene: self.path.clone(),
            version: self.held.version,
            things: things.iter().copied().map(number).collect(),
            by,
            space,
        };
        let found = find_places(self.app.world_mut(), &question).expect("places");
        let edits = edits_of(self.document(), &found.places);
        // Like the desk, which makes no step when everything stands there already.
        if !edits.is_empty() {
            self.edits(edits);
        }
        self.rounds(2);
    }

    /// Asks about the drag that goes on until nothing is new, and makes an edit of its end.
    pub(super) fn follow_drag(&mut self) {
        while let Some(mut drag) = self.held.drag.take() {
            let copies = drag.copies.as_ref();
            let question = FollowDrag {
                scene: self.path.clone(),
                press: drag.press,
                with_copies: drag.with_copies,
                copies: copies.map(|copies| copies.iter().copied().map(number).collect()),
            };
            let news = news(self.app.world_mut(), &question);
            round(&mut self.app);
            match news {
                Some(Dragged::LetGo { places }) => {
                    drag.newest = places;
                    return self.keep(&drag);
                }
                Some(Dragged::Nothing {}) => return self.drop_drag(&drag),
                Some(Dragged::To { places }) => drag.newest = places,
                Some(Dragged::Copy { things }) => {
                    assert!(drag.copies.is_none(), "it has the copies already");
                    drag.copies = Some(self.copy(&things, drag.gesture));
                }
                Some(other) => panic!("{other:?}"),
                None => {
                    self.held.drag = Some(drag);
                    return;
                }
            }
            self.held.drag = Some(drag);
        }
    }

    fn copy(&mut self, things: &[ThingNumber], gesture: Gesture) -> Vec<ThingId> {
        let things = things.iter().map(|thing| ThingId::from_number(thing.0));
        let things = things.collect();
        let command = Command::new(Author::Person, vec![Edit::Duplicate { things }]);
        let command = command.during(gesture);
        self.change(|scene| scene.run(&command).ok()).changes.added
    }

    fn keep(&mut self, drag: &Drag) {
        let edits = edits_of(self.document(), &drag.newest);
        if !edits.is_empty() {
            let command = Command::new(Author::Person, edits).during(drag.gesture);
            self.change(|scene| scene.run(&command).ok());
        }
        self.end(drag.press);
    }

    fn drop_drag(&mut self, drag: &Drag) {
        if let Some(copies) = &drag.copies {
            let gesture = drag.gesture;
            let taken = self.held.scene.cancel(gesture).expect("a list");
            if let Some(done) = taken {
                self.change(|_| Some(done));
            } else {
                // Somebody else edited since, and that stays.
                let things = copies.clone();
                self.edits(vec![Edit::Remove { things }]);
            }
        }
        self.end(drag.press);
    }

    pub(crate) fn end(&mut self, press: InputNumber) {
        end_drag(self.app.world_mut(), press);
        round(&mut self.app);
    }
}

fn number(thing: ThingId) -> ThingNumber {
    ThingNumber(thing.number())
}

/// Makes the edits of places.
pub(crate) fn edits_of(document: &Document, places: &[ThingAt]) -> Vec<Edit> {
    let vector = |[x, y, z]: [f32; 3]| format!("glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }}");
    let turn =
        |[x, y, z, w]: [f32; 4]| format!("glam::Quat {{ x: {x:?}, y: {y:?}, z: {z:?}, w: {w:?} }}");
    let mut edits = Vec::new();
    for place in places {
        let thing = ThingId::from_number(place.thing.0);
        if document.thing(thing).is_none() {
            continue;
        }
        let values = [
            ("translation", place.translation.map(vector)),
            ("rotation", place.rotation.map(turn)),
            ("scale", place.scale.map(vector)),
        ];
        for (field, value) in values {
            let Some(value) = value else { continue };
            edits.push(Edit::SetValue {
                things: vec![thing],
                part: TRANSFORM.to_owned(),
                field: field.parse().expect("a field"),
                value,
            });
        }
    }
    edits
}
