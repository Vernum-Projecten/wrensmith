// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A whole engine without a graphics card, with a scene in its view, for tests.

mod held;

use bevy::app::App;
use bevy::asset::Assets;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::math::{Vec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d};
use bevy::prelude::Cuboid;
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::message::{
    Button, Input, InputNumber, Key, Modifiers, PathInProject, PixelSize, Point, SelectHow,
    ViewSize,
};
use wrensmith_project::Foreign;
use wrensmith_scene::{Document, ThingId};

use crate::gaze::{Eye, Look};
use crate::input;
use crate::pace::tests::{engine, hear, rests, round};
use crate::scene::{self, ShownScene, opened};
use crate::select::{self, Selected};
use crate::view::ViewCamera;
pub(crate) use held::{Held, edits_of};

/// The size of the view in units of the interface.
pub(crate) const SIZE: Vec2 = Vec2::new(800.0, 600.0);

pub(crate) struct Table {
    pub(crate) app: App,
    pub(crate) path: PathInProject,
    /// The scene, when the app holds it. Otherwise the engine read it.
    held: Option<Held>,
    /// The number of the last input.
    last: u64,
}

/// A thing for a scene, with a cube of one metre when it has a body.
pub(crate) fn thing(name: &str, at: [f32; 3], inside: &str) -> String {
    let [x, y, z] = at;
    let inside = if inside.is_empty() {
        String::new()
    } else {
        format!("bevy_ecs::hierarchy::Children [ {inside} ]")
    };
    format!(
        "#{name} bevy_transform::components::transform::Transform {{ translation: glam::Vec3 {{          x: {x:?}, y: {y:?}, z: {z:?} }} }} {inside}"
    )
}

/// A camera that looks along -Z at the middle of the scene, from 10 metres away.
pub(crate) fn camera() -> String {
    format!(
        "bevy_camera::components::Camera3d {}",
        thing("Camera", [0.0, 0.0, 10.0], "")
    )
}

impl Table {
    /// Opens a scene in the engine. Each thing with one of these names gets a cube for a body.
    pub(crate) fn with(things: &[String], cubes: &[&str]) -> Self {
        Self::made(things, cubes, false)
    }

    /// The same with a scene that the app holds, so that something can change it.
    pub(crate) fn held(things: &[String], cubes: &[&str]) -> Self {
        Self::made(things, cubes, true)
    }

    fn made(things: &[String], cubes: &[&str], is_held: bool) -> Self {
        let mut app = engine();
        let path = PathInProject::try_from("assets/a.bsn".to_owned()).expect("a path");
        let text = things.join(" -- ");
        let pixels = PixelSize::new(1600, 1200).expect("a size");
        let size = ViewSize::new(pixels, 2.0).expect("a scale");
        input::give(app.world_mut(), &Input::View { size });
        let held = is_held.then(|| Held::new(&text));
        match &held {
            Some(held) => held.show(app.world_mut(), &path),
            None => scene::add(app.world_mut(), opened(&path, &text)),
        }
        let last = 0;
        let mut table = Self {
            app,
            path,
            held,
            last,
        };
        for name in cubes {
            let cube = Cuboid::from_length(1.0);
            let mesh = table.app.world_mut().resource_mut::<Assets<Mesh>>();
            let mesh = mesh.into_inner().add(cube);
            let entity = table.entity(table.thing(name));
            table
                .app
                .world_mut()
                .entity_mut(entity)
                .insert(Mesh3d(mesh));
        }
        table.rounds(4);
        table
    }

    pub(crate) fn rounds(&mut self, count: usize) {
        for _ in 0..count {
            round(&mut self.app);
        }
    }

    /// Works until the view is still.
    pub(crate) fn rest(&mut self) {
        // A camera on its way needs real time.
        for _ in 0..2_000 {
            if !round(&mut self.app) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(rests(&mut self.app), "the view never rests");
    }

    /// Lets the engine hear inputs that came together, and the app work on what they did.
    pub(crate) fn hear(&mut self, inputs: &[Input]) {
        for input in inputs {
            let number = self.next(input);
            if let Some(held) = &mut self.held {
                held.note(number, input);
            }
        }
        hear(&mut self.app, &[]);
        self.follow_drag();
    }

    /// Lets the engine hear inputs, and the test is the app. Returns the number of the last one.
    pub(crate) fn only_hear(&mut self, inputs: &[Input]) -> InputNumber {
        for input in inputs {
            self.next(input);
        }
        hear(&mut self.app, &[]);
        self.last.into()
    }

    fn next(&mut self, given: &Input) -> InputNumber {
        self.last += 1;
        let number = self.last.into();
        input::add(self.app.world_mut(), number, Some(given.clone()));
        number
    }

    pub(crate) fn thing(&self, name: &str) -> ThingId {
        let document = self.document();
        let mut all = document.all_things().into_iter();
        let is_it = |thing: &ThingId| {
            let name_of = document.thing(*thing).and_then(|thing| thing.name());
            name_of.is_some_and(|found| found.raw() == name)
        };
        all.find(is_it).unwrap_or_else(|| panic!("no {name}"))
    }

    pub(crate) fn entity(&self, thing: ThingId) -> Entity {
        let shown = self.app.world().resource::<ShownScene>();
        shown.entity_of(thing).expect("it is in the world")
    }

    /// Returns where a thing stands in the world.
    pub(crate) fn place(&self, name: &str) -> GlobalTransform {
        let entity = self.entity(self.thing(name));
        *self.app.world().get(entity).expect("a place")
    }

    /// Returns where a thing stands in what it is in.
    pub(crate) fn inner_place(&self, name: &str) -> Transform {
        let entity = self.entity(self.thing(name));
        *self.app.world().get(entity).expect("a place")
    }

    pub(crate) fn text(&self) -> String {
        self.document().write()
    }

    pub(crate) fn document(&self) -> &Document {
        scene::document_of(self.app.world(), &self.path).expect("a scene")
    }

    pub(crate) fn select(&mut self, names: &[&str]) {
        let things = names.iter().map(|name| self.thing(name)).collect();
        let path = self.path.clone();
        select::select(self.app.world_mut(), &path, things, SelectHow::Only);
        self.rounds(2);
    }

    /// Returns the names of what is selected.
    pub(crate) fn selected(&self) -> Vec<String> {
        let document = self.document();
        let selected = self.app.world().resource::<Selected>().of(&self.path);
        let names = selected.iter().map(|thing| {
            let name = document.thing(*thing).and_then(|thing| thing.name());
            name.map_or_else(String::new, Foreign::into_raw)
        });
        names.collect()
    }

    pub(crate) fn look(&mut self) -> Look {
        let world = self.app.world_mut();
        let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
        cameras.single_mut(world).expect("a camera").look()
    }

    pub(crate) fn eye(&mut self) -> Transform {
        let world = self.app.world_mut();
        let mut cameras = world.query_filtered::<&Transform, With<ViewCamera>>();
        *cameras.single(world).expect("a camera")
    }

    /// Returns where a place in the world is in the view, in units of the interface.
    pub(crate) fn in_view(&mut self, place: Vec3) -> Vec2 {
        let world = self.app.world_mut();
        let mut cameras =
            world.query_filtered::<(&bevy::camera::Camera, &GlobalTransform), With<ViewCamera>>();
        let (camera, eye) = cameras.single(world).expect("a camera");
        camera.world_to_viewport(eye, place).expect("in the view")
    }

    /// Presses a button at one place, goes to the next ones and releases it.
    pub(crate) fn drag(&mut self, with: Button, places: &[Vec2]) {
        let Some((first, others)) = places.split_first() else {
            return;
        };
        self.hear(&[to(*first)]);
        self.rounds(1);
        self.hear(&[button(with, true)]);
        for place in others {
            self.hear(&[to(*place)]);
        }
        self.hear(&[button(with, false)]);
        self.rounds(1);
    }
}

pub(crate) fn to(place: Vec2) -> Input {
    // The screen has two pixels for each unit.
    let to = Point::new(place.x * 2.0, place.y * 2.0).expect("a place");
    Input::PointerMoved { to }
}

pub(crate) const fn button(button: Button, down: bool) -> Input {
    Input::Button { button, down }
}

pub(crate) const fn key(key: Key, down: bool) -> Input {
    let again = false;
    Input::Key { key, down, again }
}

pub(crate) fn alt(down: bool) -> Input {
    let down = Modifiers {
        alt: down,
        ..Modifiers::default()
    };
    Input::Modifiers { down }
}

pub(crate) fn shift(down: bool) -> Input {
    let down = Modifiers {
        shift: down,
        ..Modifiers::default()
    };
    Input::Modifiers { down }
}
