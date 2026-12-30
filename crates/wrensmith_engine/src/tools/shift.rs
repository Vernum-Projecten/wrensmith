// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Moving, turning and scaling things together, as an edit of the scene.

use std::collections::HashSet;

use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::system::RunSystemOnce as _;
use bevy::ecs::world::World;
use bevy::math::{Affine3A, Quat, Vec3};
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::transform::helper::TransformHelper;
use wrensmith_link::message::PathInProject;
use wrensmith_scene::{
    Author, Command, CommandError, CommandName, Done, Edit, FieldPath, Gesture, ThingId,
};

use crate::scene::{self, KnownTypes, Scenes, ShownScene, split_done};

/// The key of the part that holds the place of a thing.
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// How things change together, around one place in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shift {
    /// By a distance in the world.
    Move(Vec3),
    /// By a turn in the world.
    Turn(Quat),
    /// By a factor for each axis. The things go away from the place along the axes of a turn.
    Scale(Vec3, Quat),
}

/// Where a thing was before it moved.
#[derive(Clone, Copy, Debug)]
struct Start {
    thing: ThingId,
    place: Transform,
    world: Vec3,
    /// From what the thing is in to the world.
    parent: Affine3A,
}

/// Things that move together.
#[derive(Clone, Debug)]
pub(crate) struct Group {
    all: Vec<Start>,
    /// The place around which they turn.
    pub(crate) middle: Vec3,
    /// The turn of the last thing, for its own axes.
    pub(crate) turn: Quat,
}

impl Group {
    /// Gathers things of the scene in the view. One that is inside another one of them moves with
    /// that one, so it is left out. Returns nothing when none of them has a place.
    pub(crate) fn of(world: &mut World, things: &[ThingId]) -> Option<Self> {
        let shown = world.resource::<ShownScene>();
        let found = things.iter().filter_map(|thing| {
            let entity = shown.entity_of(*thing)?;
            Some((*thing, entity))
        });
        let found: Vec<_> = found.collect();
        let entities: HashSet<_> = found.iter().map(|(_, entity)| *entity).collect();
        let gather = move |parents: bevy::ecs::system::Query<&ChildOf>,
                           places: bevy::ecs::system::Query<&Transform>,
                           helper: TransformHelper| {
            let outer = found.iter().filter(|(_, entity)| {
                // What has no place of its own, such as the list of a whole scene, moves nothing.
                let around = parents.iter_ancestors(*entity);
                let mut around = around.take_while(|parent| places.contains(*parent));
                !around.any(|parent| entities.contains(&parent))
            });
            let starts = outer.filter_map(|(thing, entity)| {
                let global = helper.compute_global_transform(*entity).ok()?;
                let parent = parents.get(*entity).ok().map(ChildOf::parent);
                let parent = parent.and_then(|parent| helper.compute_global_transform(parent).ok());
                let start = Start {
                    thing: *thing,
                    place: *places.get(*entity).ok()?,
                    world: global.translation(),
                    parent: parent.unwrap_or(GlobalTransform::IDENTITY).affine(),
                };
                Some((start, global.rotation()))
            });
            starts.collect::<Vec<_>>()
        };
        let starts = world.run_system_once(gather).ok()?;
        let turn = starts.last()?.1;
        let all: Vec<Start> = starts.into_iter().map(|(start, _)| start).collect();
        let (least, most) = all.iter().fold(
            (Vec3::INFINITY, Vec3::NEG_INFINITY),
            |(least, most), start| (least.min(start.world), most.max(start.world)),
        );
        Some(Self {
            all,
            middle: least.midpoint(most),
            turn,
        })
    }

    /// Returns the edits that bring the things from where they were to where they belong now.
    ///
    /// All of them are written each time, because a step that goes on also has to go back to the
    /// start.
    fn edits(&self, world: &World, scene: &PathInProject, shift: Shift) -> Vec<Edit> {
        let Some(opened) = world.resource::<Scenes>().get(scene) else {
            return Vec::new();
        };
        let document = opened.scene.document();
        let mut edits = Vec::with_capacity(self.all.len());
        for start in &self.all {
            let new = start.after(shift, self.middle);
            if !new.is_finite() {
                continue;
            }
            let has_part = document.thing(start.thing).is_some_and(|thing| {
                let mut parts = thing.parts();
                parts.any(|part| part.key().raw() == TRANSFORM)
            });
            if !has_part {
                edits.push(Edit::AddPart {
                    things: vec![start.thing],
                    part: write_all(&new),
                });
                continue;
            }
            let mut set = |field: &str, value: String| {
                if let Ok(field) = field.parse::<FieldPath>() {
                    edits.push(Edit::SetValue {
                        things: vec![start.thing],
                        part: TRANSFORM.to_owned(),
                        field,
                        value,
                    });
                }
            };
            if !matches!(shift, Shift::Scale(..)) || self.all.len() > 1 {
                set("translation", write_vector(new.translation));
            }
            match shift {
                Shift::Move(_) => {}
                Shift::Turn(_) => set("rotation", write_turn(new.rotation)),
                Shift::Scale(..) => set("scale", write_vector(new.scale)),
            }
        }
        edits
    }
}

impl Start {
    /// Returns the place that the thing has afterwards, in what it is in.
    fn after(&self, shift: Shift, middle: Vec3) -> Transform {
        let into = self.parent.inverse();
        let mut new = self.place;
        let mut go_to = |place: Vec3| new.translation = into.transform_point3(place);
        match shift {
            Shift::Move(by) => go_to(self.world + by),
            Shift::Turn(by) => {
                go_to(middle + by * (self.world - middle));
                let (_, around, _) = self.parent.to_scale_rotation_translation();
                new.rotation = (around.inverse() * by * around * self.place.rotation).normalize();
            }
            Shift::Scale(by, axes) => {
                let away = axes.inverse() * (self.world - middle);
                go_to(middle + axes * (away * by));
                new.scale = self.place.scale * by;
            }
        }
        new.translation = tidy(new.translation);
        new.scale = tidy(new.scale);
        new
    }
}

/// Leaves out the noise of the arithmetic, such as in 0.50000006. A hundredth of a millimetre is
/// far below what the view can show.
fn tidy(value: Vec3) -> Vec3 {
    let round = |number: f32| {
        let rounded = (f64::from(number) * 1e5).round() / 1e5;
        // The scene writes the shortest number that reads the same.
        let rounded: f32 = format!("{rounded}").parse().unwrap_or(number);
        if rounded == 0.0 && number != 0.0 && number.abs() > f32::EPSILON {
            number
        } else {
            // Adding nothing turns -0 into 0.
            rounded + 0.0
        }
    };
    Vec3::new(round(value.x), round(value.y), round(value.z))
}

fn write_vector(value: Vec3) -> String {
    let Vec3 { x, y, z } = value;
    format!("glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }}")
}

fn write_turn(value: Quat) -> String {
    let [x, y, z, w] = value.to_array();
    format!("glam::Quat {{ x: {x:?}, y: {y:?}, z: {z:?}, w: {w:?} }}")
}

fn write_all(value: &Transform) -> String {
    format!(
        "{TRANSFORM} {{ translation: {}, rotation: {}, scale: {} }}",
        write_vector(value.translation),
        write_turn(value.rotation),
        write_vector(value.scale)
    )
}

/// Moves a group in its scene, as a step of undo.
pub(crate) fn shift(
    world: &mut World,
    scene: &PathInProject,
    group: &Group,
    by: Shift,
    author: Author,
    during: Option<Gesture>,
) -> Option<Result<Done, CommandError>> {
    let edits = group.edits(world, scene, by);
    run(world, scene, Command::new(author, edits), during)
}

/// Makes a copy of things, as the begin of a step of undo. Returns the copies.
pub(crate) fn duplicate(
    world: &mut World,
    scene: &PathInProject,
    things: &[ThingId],
    during: Gesture,
) -> Vec<ThingId> {
    let things = things.to_vec();
    let command = Command::new(Author::Person, vec![Edit::Duplicate { things }]);
    let done = run(
        world,
        scene,
        command.named(CommandName::Duplicate),
        Some(during),
    );
    let Some(Ok(done)) = done else {
        return Vec::new();
    };
    let added: HashSet<ThingId> = done.changes.added.iter().copied().collect();
    let Some(opened) = world.resource::<Scenes>().get(scene) else {
        return Vec::new();
    };
    // What is inside a copy is new too, and it moves with that copy.
    let document = opened.scene.document();
    let is_outer = |thing: &ThingId| {
        let owner = document.thing(*thing).and_then(|thing| thing.owner());
        owner.is_none_or(|(owner, _)| !added.contains(&owner))
    };
    done.changes.added.into_iter().filter(is_outer).collect()
}

fn run(
    world: &mut World,
    scene: &PathInProject,
    command: Command,
    during: Option<Gesture>,
) -> Option<Result<Done, CommandError>> {
    let command = match during {
        Some(gesture) => command.during(gesture),
        None => command,
    };
    let types = KnownTypes::of(world);
    scene::edit(world, scene, |opened| {
        let done = opened.scene.run_knowing(&command, &types)?;
        let answer = done.clone();
        let (_, changes) = split_done(done);
        Ok((answer, changes))
    })
}
