// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where things come to stand that are moved, turned or scaled together.

use std::collections::{HashMap, HashSet};

use bevy::camera::{PerspectiveProjection, Projection};
use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::math::{Affine3A, Quat, Vec3, ops};
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::message::{FoundPlaces, ThingAt, ThingNumber};
use wrensmith_scene::ThingId;

use crate::gaze::{self, Eye, Through};
use crate::scene::ShownScene;
use crate::view::ViewCamera;

/// A place or a size that nobody can tell from another one.
pub(super) const NEAR: f32 = 1e-5;

/// The same for a turn, in radians.
const NEAR_TURN: f32 = 1e-3;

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

    /// Returns the same as if everything on the way had a place.
    fn filled(&self, thing: ThingId) -> GlobalTransform {
        let around = self.around(thing);
        let places = around.map(|thing| self.place(thing).unwrap_or_default());
        places.fold(GlobalTransform::IDENTITY, |global, place| place * global)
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

    /// Whether a shift writes the places too. One thing that is scaled stays where it is.
    fn moves(&self, shift: Shift) -> bool {
        !matches!(shift, Shift::Scale(..)) || self.all.len() > 1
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
        let places = self.all.iter().filter_map(|start| self.place(start, shift));
        places.collect()
    }

    /// Returns the same without what stays as it is, so that the file keeps its text there.
    pub(super) fn new_places(&self, shift: Shift) -> Vec<ThingAt> {
        let places = self.all.iter().filter_map(|start| {
            let (mut place, now) = (self.place(start, shift)?, start.place);
            let is_new = |new: &[f32; 3], now| !Vec3::from_array(*new).abs_diff_eq(now, NEAR);
            let is_turned =
                |new: &[f32; 4]| Quat::from_array(*new).angle_between(now.rotation) > NEAR_TURN;
            place.translation = place.translation.filter(|new| is_new(new, now.translation));
            place.rotation = place.rotation.filter(is_turned);
            place.scale = place.scale.filter(|new| is_new(new, now.scale));
            let is_any = place.translation.is_some() || place.scale.is_some();
            (is_any || place.rotation.is_some()).then_some(place)
        });
        places.collect()
    }

    fn place(&self, start: &Start, shift: Shift) -> Option<ThingAt> {
        let new = start.after(shift, self.middle);
        new.is_finite().then(|| ThingAt {
            thing: ThingNumber(start.thing.number()),
            translation: self.moves(shift).then(|| new.translation.to_array()),
            rotation: matches!(shift, Shift::Turn(_)).then(|| new.rotation.to_array()),
            scale: matches!(shift, Shift::Scale(..)).then(|| new.scale.to_array()),
        })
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

/// Returns what has no place and keeps one of these things from moving: the thing itself, or something around it.
pub(crate) fn without_place(world: &World, things: &[ThingId]) -> Vec<ThingId> {
    let shown = world.resource::<ShownScene>();
    let around = things
        .iter()
        .flat_map(|thing| std::iter::successors(Some(*thing), |it| shown.parent_of(*it)));
    let mut without: Vec<ThingId> = Vec::new();
    for thing in around {
        if shown.place_of(thing).is_none() && !without.contains(&thing) {
            without.push(thing);
        }
    }
    without
}

/// Returns the places that things need inside another one, or at the top, to stay where they are in the world. What
/// changes nothing is left out.
///
/// `Transform` of Bevy has no slanted edges, so a turned thing gets another shape in one that is scaled unevenly.
///
/// Nothing reaches through something without a `Transform`. All of this counts as if it had one, and the answer names
/// what needs it for that.
///
/// With `in_a_new_one` they go into a new thing in there, in the middle of them.
pub(crate) fn places_in(
    world: &World,
    things: &[ThingId],
    inside: Option<ThingId>,
    in_a_new_one: bool,
) -> FoundPlaces {
    let shown = world.resource::<ShownScene>();
    let aside = Aside::new();
    let standing = Standing {
        shown,
        aside: &aside,
    };
    let around: Vec<_> = inside
        .into_iter()
        .flat_map(|it| standing.around(it))
        .collect();
    let mut inside = inside.map_or(GlobalTransform::IDENTITY, |it| standing.filled(it));
    let mut found = FoundPlaces::default();
    // One that is in another one of them goes along with that one, and one without a place moves nothing.
    let outer = things.iter().filter(|thing| {
        let mut around = standing.around(**thing).skip(1);
        !around.any(|owner| things.contains(&owner))
    });
    let outer = outer.filter_map(|thing| {
        Some((
            ThingNumber(thing.number()),
            standing.place(*thing)?,
            standing.filled(*thing),
        ))
    });
    let outer: Vec<_> = outer.collect();
    if !outer.is_empty() {
        let without = around
            .iter()
            .filter(|thing| standing.place(**thing).is_none());
        found.without_transform = without.map(|thing| ThingNumber(thing.number())).collect();
    }
    if in_a_new_one {
        let (least, most) = outer
            .iter()
            .map(|(.., global)| global.translation())
            .filter(|at| at.is_finite())
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(least, most), at| {
                (least.min(at), most.max(at))
            });
        let middle = inside
            .affine()
            .inverse()
            .transform_point3(least.midpoint(most));
        let middle = tidy(if middle.is_finite() {
            middle
        } else {
            Vec3::ZERO
        });
        found.middle = Some(middle.to_array());
        inside = inside.mul_transform(Transform::from_translation(middle));
    }
    for (number, now, global) in outer {
        let new = global.reparented_to(&inside);
        if !new.is_finite() {
            found.lost.push(number);
            continue;
        }
        if !has_shape(&inside.mul_transform(new), &global) {
            found.slanted.push(number);
        }
        found.places.push(ThingAt {
            thing: number,
            translation: (!new.translation.abs_diff_eq(now.translation, NEAR))
                .then(|| tidy(new.translation).to_array()),
            rotation: (new.rotation.angle_between(now.rotation) > NEAR_TURN)
                .then(|| new.rotation.to_array()),
            scale: (!new.scale.abs_diff_eq(now.scale, NEAR)).then(|| tidy(new.scale).to_array()),
        });
    }
    found
}

/// Returns where a thing comes to stand so that it looks as the view does.
///
/// It gets a `Transform` when it has none, and the answer names what is around it without one.
pub(crate) fn place_at_view(world: &mut World, thing: ThingId) -> FoundPlaces {
    if world.resource::<Through>().thing() == Some(thing) {
        // It is there already.
        return FoundPlaces::default();
    }
    let mut found = FoundPlaces::default();
    let Some((look, side)) = gaze::now(world) else {
        return found;
    };
    let own = world.resource::<ShownScene>().entity_of(thing);
    let own = own.and_then(|own| world.get::<Projection>(own)).cloned();
    let mut eyes = world.query_filtered::<Eye, With<ViewCamera>>();
    let Ok(eye) = eyes.single_mut(world) else {
        return found;
    };
    let is_flat = eye.is_flat;
    let lens = if eye.is_without_depth_from(side) {
        own
    } else {
        Some(eye.gaze.free.clone())
    };
    let angle = match lens {
        Some(Projection::Perspective(lens)) => lens.fov,
        _ => PerspectiveProjection::default().fov,
    };
    let shown = world.resource::<ShownScene>();
    let aside = Aside::new();
    let standing = Standing {
        shown,
        aside: &aside,
    };
    let parent = shown.parent_of(thing);
    let parent = parent.map_or(GlobalTransform::IDENTITY, |it| standing.filled(it));
    let into = parent.affine().inverse();
    let now = standing.place(thing);
    let mut new = now.unwrap_or_default();
    if is_flat {
        let at = standing.filled(thing).translation();
        let at = Vec3::new(look.target.x, look.target.y, at.z);
        new.translation = into.transform_point3(at);
    } else {
        let ahead = look.turn * Vec3::NEG_Z;
        let distance = look.height / (2.0 * ops::tan(angle / 2.0));
        let at = look.target - ahead * distance;
        new = turned_in(&parent, new, (ahead, look.turn * Vec3::Y), at);
    }
    write_place(world, thing, new, &mut found);
    found
}

/// Returns what is different in a place of a thing, compared with the scene and with these other places of it.
pub(crate) fn what_differs(
    world: &World,
    thing: ThingId,
    new: Transform,
    others: impl Iterator<Item = Transform>,
) -> ThingAt {
    let now = world.resource::<ShownScene>().place_of(thing);
    let all: Vec<_> = others.chain([now.unwrap_or_default()]).collect();
    let moves = |old: &Transform| !new.translation.abs_diff_eq(old.translation, NEAR);
    let turns = |old: &Transform| new.rotation.angle_between(old.rotation) > NEAR_TURN;
    ThingAt {
        thing: ThingNumber(thing.number()),
        translation: (now.is_none() || all.iter().any(moves))
            .then(|| tidy(new.translation).to_array()),
        rotation: all.iter().any(turns).then(|| new.rotation.to_array()),
        scale: None,
    }
}

/// Writes what is different in a place, and what around it has no place of its own.
fn write_place(world: &World, thing: ThingId, new: Transform, found: &mut FoundPlaces) {
    if !new.is_finite() {
        found.lost.push(ThingNumber(thing.number()));
        return;
    }
    found
        .places
        .push(what_differs(world, thing, new, std::iter::empty()));
    found.without_transform = around_without_place(world, thing);
}

/// Returns what a thing is in that has no place of its own.
pub(crate) fn around_without_place(world: &World, thing: ThingId) -> Vec<ThingNumber> {
    let parent = world.resource::<ShownScene>().parent_of(thing);
    let without = without_place(world, parent.as_slice()).into_iter();
    without.map(|it| ThingNumber(it.number())).collect()
}

/// Returns where the scene has a thing in the world, as if everything around it had a place.
pub(crate) fn outer_place(world: &World, thing: ThingId) -> GlobalTransform {
    let (shown, aside) = (world.resource::<ShownScene>(), &Aside::new());
    Standing { shown, aside }.filled(thing)
}

/// Returns the place of a thing in what it is in, so that it looks from another one in the world. It keeps its size.
pub(crate) fn inner_place(world: &World, thing: ThingId, from: Transform) -> Option<Transform> {
    let (shown, aside) = (world.resource::<ShownScene>(), &Aside::new());
    let standing = Standing { shown, aside };
    let parent = shown.parent_of(thing);
    let parent = parent.map_or(GlobalTransform::IDENTITY, |it| standing.filled(it));
    let new = standing.place(thing).unwrap_or_default();
    let new = turned_in(
        &parent,
        new,
        (*from.forward(), *from.up()),
        from.translation,
    );
    new.is_finite().then_some(new)
}

/// Turns a place in something to directions in the world, and puts it to a place there.
fn turned_in(
    parent: &GlobalTransform,
    place: Transform,
    (ahead, up): (Vec3, Vec3),
    at: Vec3,
) -> Transform {
    let into = parent.affine().inverse();
    // Something around it can be scaled unevenly, and then only the directions say how it is turned in there.
    let up = into.transform_vector3(up);
    let mut new = place.looking_to(into.transform_vector3(ahead), up);
    new.translation = into.transform_point3(at);
    new
}

/// Whether a thing has the same size and the same edges, up to what nobody sees.
fn has_shape(one: &GlobalTransform, other: &GlobalTransform) -> bool {
    let (one, other) = (one.affine().matrix3, other.affine().matrix3);
    let size = other.x_axis.length().max(other.y_axis.length());
    let size = size.max(other.z_axis.length());
    one.abs_diff_eq(other, size * 1e-3)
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
