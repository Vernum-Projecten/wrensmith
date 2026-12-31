// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Moving, turning and scaling things together, as an edit of the scene.

use std::collections::{HashMap, HashSet};

use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::world::World;
use bevy::math::{Affine3A, Quat, Vec3};
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::message::{PathInProject, ThingAt, ThingNumber};
use wrensmith_scene::{
    Author, Command, CommandError, CommandName, Done, Edit, FieldPath, Gesture, ThingId,
};

use crate::scene::{self, KnownTypes, Scenes, ShownScene, split_done};

/// The key of the part that holds the place of a thing.
pub(crate) const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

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

impl Shift {
    /// Returns the same kind of change that changes nothing.
    pub(super) const fn none(self) -> Self {
        match self {
            Self::Move(_) => Self::Move(Vec3::ZERO),
            Self::Turn(_) => Self::Turn(Quat::IDENTITY),
            Self::Scale(_, axes) => Self::Scale(Vec3::ONE, axes),
        }
    }

    /// Writes what this changes of a place.
    const fn write(self, place: &mut Transform, new: &Transform, moves: bool) {
        if moves {
            place.translation = new.translation;
        }
        match self {
            Self::Move(_) => {}
            Self::Turn(_) => place.rotation = new.rotation,
            Self::Scale(..) => place.scale = new.scale,
        }
    }

    pub(super) fn is_nothing(self) -> bool {
        match self {
            Self::Move(by) => by == Vec3::ZERO,
            Self::Turn(by) => by.is_near_identity(),
            Self::Scale(by, _) => by == Vec3::ONE,
        }
    }
}

/// Where a thing was before it moved.
#[derive(Clone, Copy, Debug)]
struct Start {
    thing: ThingId,
    place: Transform,
    world: Vec3,
    /// From what the thing is in to the world.
    parent: Affine3A,
    /// The turn of what the thing is in.
    around: Quat,
}

/// Where things stand by the scene, apart from some that a drag has elsewhere.
struct Standing<'a> {
    shown: &'a ShownScene,
    aside: &'a Aside,
}

/// The places of things whose edits are on their way.
pub(crate) type Aside = HashMap<ThingId, Transform>;

impl Standing<'_> {
    fn place(&self, thing: ThingId) -> Option<Transform> {
        let aside = self.aside.get(&thing).copied();
        aside.or_else(|| self.shown.place_of(thing))
    }

    /// Returns a thing and everything that it is in, from the inside to the outside.
    fn around(&self, thing: ThingId) -> impl Iterator<Item = ThingId> {
        std::iter::successors(Some(thing), |thing| self.shown.parent_of(*thing))
    }

    /// Returns the way from a thing to the world. There is none when something on it has no place.
    fn global(&self, thing: ThingId) -> Option<GlobalTransform> {
        let mut global = GlobalTransform::IDENTITY;
        for thing in self.around(thing) {
            global = self.place(thing)? * global;
        }
        Some(global)
    }

    /// Returns the turn of something in the world. Its matrix has none when something is as flat as paper, and then
    /// only the places on the way there know it.
    fn turn(&self, thing: ThingId, global: &GlobalTransform) -> Quat {
        let turn = global.rotation();
        if turn.is_finite() && turn.is_normalized() {
            return turn;
        }
        let turns = self.around(thing).filter_map(|thing| self.place(thing));
        let turn = turns.fold(Quat::IDENTITY, |inner, place| place.rotation * inner);
        let turn = turn.normalize();
        if turn.is_finite() {
            turn
        } else {
            Quat::IDENTITY
        }
    }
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
    /// Gathers things from where the scene in the view has them. What a system of a game did to them is only in the
    /// world, and must not reach the file.
    ///
    /// One that is inside another one of them moves with that one, so it is left out. Returns nothing when none of
    /// them has a place.
    pub(crate) fn of(world: &World, things: &[ThingId], aside: &Aside) -> Option<Self> {
        let shown = world.resource::<ShownScene>();
        let standing = Standing { shown, aside };
        let all: HashSet<ThingId> = things.iter().copied().collect();
        let outer = things.iter().copied().filter(|thing| {
            // What has no place of its own, such as the list of a whole scene, moves nothing.
            let around = standing.around(*thing).skip(1);
            let mut around = around.take_while(|parent| standing.place(*parent).is_some());
            shown.entity_of(*thing).is_some() && !around.any(|parent| all.contains(&parent))
        });
        let starts = outer.filter_map(|thing| {
            let global = standing.global(thing)?;
            let parent = shown.parent_of(thing).and_then(|parent| {
                let global = standing.global(parent)?;
                Some((global, standing.turn(parent, &global)))
            });
            let (parent, around) = parent.unwrap_or_default();
            let start = Start {
                thing,
                place: standing.place(thing)?,
                world: global.translation(),
                parent: parent.affine(),
                around,
            };
            // Another program can have written a place that no number holds in the world.
            let is_somewhere = start.world.is_finite();
            is_somewhere.then(|| (start, standing.turn(thing, &global)))
        });
        let starts: Vec<_> = starts.collect();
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

    /// Leaves out what is not where a shift brought it, because somebody else moved it since.
    pub(super) fn leave_others(&mut self, world: &World, shift: Shift) {
        let shown = world.resource::<ShownScene>();
        let (middle, moves) = (self.middle, self.moves(shift));
        self.all.retain(|start| {
            let entity = shown.entity_of(start.thing);
            let now = entity.and_then(|entity| world.get::<Transform>(entity));
            let mut brought = start.after(shift, middle);
            if !moves {
                // The edit left the place as it was, with every digit.
                brought.translation = start.place.translation;
            }
            now.is_some_and(|now| *now == brought)
        });
    }

    /// Whether a shift writes the places too. One thing that is scaled stays where it is.
    fn moves(&self, shift: Shift) -> bool {
        !matches!(shift, Shift::Scale(..)) || self.all.len() > 1
    }

    /// Whether every thing that is still there is where it was before a shift.
    pub(super) fn is_back(&self, world: &World, after: Shift) -> bool {
        let shown = world.resource::<ShownScene>();
        self.all.iter().all(|start| {
            let entity = shown.entity_of(start.thing);
            let now = entity.and_then(|entity| world.get::<Transform>(entity));
            now.is_none_or(|now| {
                now.translation == start.place.translation
                    && match after {
                        Shift::Move(_) => true,
                        Shift::Turn(_) => now.rotation == start.place.rotation,
                        Shift::Scale(..) => now.scale == start.place.scale,
                    }
            })
        })
    }

    pub(super) fn things(&self) -> impl Iterator<Item = ThingId> {
        self.all.iter().map(|start| start.thing)
    }

    /// Shows the things where a shift brings them, and leaves the scene as it is. Returns whether that
    /// is something new.
    pub(super) fn show(&self, world: &mut World, shift: Shift) -> bool {
        let shown = world.resource::<ShownScene>();
        let things = self.all.iter();
        let things = things.filter_map(|start| Some((start, shown.entity_of(start.thing)?)));
        let things: Vec<_> = things.collect();
        let moves = self.moves(shift);
        let mut is_new = false;
        for (start, entity) in things {
            let new = start.after(shift, self.middle);
            // Something in the game can have taken it away.
            let place = world.get_mut::<Transform>(entity);
            let Some(mut place) = place.filter(|_| new.is_finite()) else {
                continue;
            };
            let mut wanted = *place;
            shift.write(&mut wanted, &new, moves);
            is_new |= place.set_if_neq(wanted);
        }
        is_new
    }

    /// Notes where a shift brings the things.
    pub(super) fn note(&self, world: &World, shift: Shift, aside: &mut Aside) {
        let shown = world.resource::<ShownScene>();
        let moves = self.moves(shift);
        for start in &self.all {
            let now = aside.get(&start.thing).copied();
            let new = start.after(shift, self.middle);
            if let Some(mut now) = now.or_else(|| shown.place_of(start.thing))
                && new.is_finite()
            {
                shift.write(&mut now, &new, moves);
                aside.insert(start.thing, now);
            }
        }
    }

    /// Returns where a shift brings the things, for the app.
    pub(crate) fn places(&self, shift: Shift) -> Vec<ThingAt> {
        let moves = self.moves(shift);
        let places = self.all.iter().filter_map(|start| {
            let new = start.after(shift, self.middle);
            new.is_finite().then(|| ThingAt {
                thing: ThingNumber(start.thing.number()),
                translation: moves.then(|| new.translation.to_array()),
                rotation: matches!(shift, Shift::Turn(_)).then(|| new.rotation.to_array()),
                scale: matches!(shift, Shift::Scale(..)).then(|| new.scale.to_array()),
            })
        });
        places.collect()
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
            // Somebody else can remove one of them during a drag.
            let Some(thing) = document.thing(start.thing) else {
                continue;
            };
            let mut parts = thing.parts();
            if !parts.any(|part| part.key().raw() == TRANSFORM) {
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
            if self.moves(shift) {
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
    ///
    /// A thing inside one that is scaled unevenly can only come near to a turn, because it would have
    /// to get slanted edges, and `Transform` of Bevy has none.
    fn after(&self, shift: Shift, middle: Vec3) -> Transform {
        if shift.is_nothing() {
            return self.place;
        }
        let into = self.parent.inverse();
        let mut new = self.place;
        let mut go_to = |place: Vec3| new.translation = into.transform_point3(place);
        match shift {
            Shift::Move(by) => go_to(self.world + by),
            Shift::Turn(by) => {
                go_to(middle + by * (self.world - middle));
                let by = self.around.inverse() * by * self.around;
                // A turn looks the other way round in a mirror.
                let (scale, ..) = self.parent.to_scale_rotation_translation();
                let mirror = scale.signum();
                let axis = by.xyz() * mirror * mirror.element_product();
                let by = Quat::from_vec4(axis.extend(by.w));
                new.rotation = (by * self.place.rotation).normalize();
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

/// Removes the things that are still there.
pub(super) fn remove(world: &mut World, scene: &PathInProject, things: Vec<ThingId>) {
    let Some(opened) = world.resource::<Scenes>().get(scene) else {
        return;
    };
    let document = opened.scene.document();
    let mut things = things;
    things.retain(|thing| document.thing(*thing).is_some());
    if !things.is_empty() {
        let command = Command::new(Author::Person, vec![Edit::Remove { things }]);
        run(world, scene, command, None);
    }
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
