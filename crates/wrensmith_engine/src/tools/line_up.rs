// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where things come to stand when they are lined up.

use bevy::ecs::change_detection::Res;
use bevy::ecs::system::In;
use bevy::ecs::world::World;
use bevy::math::Vec3;
use wrensmith_link::message::{LineUp, ThingAt, ViewSide, ViewState};
use wrensmith_scene::ThingId;

use super::edges::Edges;
use super::ground::knows_all_places;
use super::shift::NEAR;
use super::{Aside, Group, Shift};
use crate::scene::ShownScene;

/// Where right and up are in the view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sides {
    right: Vec3,
    up: Vec3,
    /// Whether Z is only the order of the pictures.
    is_flat: bool,
}

impl Sides {
    pub(crate) fn of(view: &ViewState) -> Self {
        let right = axis_near(view.right.get().into());
        let up = match view.side {
            ViewSide::Top => right.cross(Vec3::NEG_Y),
            ViewSide::Bottom => right.cross(Vec3::Y),
            _ => Vec3::Y,
        };
        Self {
            right,
            up,
            is_flat: view.is_flat,
        }
    }
}

/// Returns the axis of the world that is nearest to a direction, with its sign.
fn axis_near(direction: Vec3) -> Vec3 {
    let size = direction.abs();
    let axis = if size.x >= size.y && size.x >= size.z {
        Vec3::X
    } else if size.y >= size.z {
        Vec3::Y
    } else {
        Vec3::Z
    };
    axis * direction.dot(axis).signum()
}

/// Returns the new places of the things. What stays as it is, is left out. `last` is the thing that was chosen last.
pub(crate) fn places_in_line(
    world: &mut World,
    (group, last): (&Group, ThingId),
    how: LineUp,
    sides: Sides,
) -> Vec<ThingAt> {
    let things: Vec<ThingId> = group.things().collect();
    let alone = |world: &World, thing: ThingId| Group::of(world, &[thing], &Aside::new());
    if how == LineUp::SameTurn {
        // It can be inside another one of them, and then the group has only that one.
        let wanted = alone(world, last).map_or(group.turn, |last| last.turn);
        let places = things.into_iter().filter_map(|thing| {
            let one = alone(world, thing)?;
            let by = wanted * one.turn.inverse();
            let mut places = one.new_places(Shift::Turn(by.normalize()));
            // Each turns where it stands.
            places.retain(|place| place.rotation.is_some());
            for place in &mut places {
                place.translation = None;
            }
            Some(places)
        });
        return places.flatten().collect();
    }
    if !knows_all_places(world) {
        return Vec::new();
    }
    let ways = world.run_system_cached_with(ways, (things, how, sides));
    let places = ways.unwrap_or_default().into_iter();
    let places =
        places.filter_map(|(thing, way)| Some(alone(world, thing)?.new_places(Shift::Move(way))));
    places.flatten().collect()
}

/// A thing on an axis.
#[derive(Clone, Copy)]
struct Span {
    thing: ThingId,
    from: f32,
    to: f32,
}

impl Span {
    const fn middle(self) -> f32 {
        self.from.midpoint(self.to)
    }

    /// Returns a way that comes only from rounding. Far from the middle of the world, numbers have larger steps.
    fn noise(self) -> f32 {
        let far = self.from.abs().max(self.to.abs());
        NEAR.max(far * f32::EPSILON * 4.0)
    }
}

/// Returns how far each thing goes.
fn ways(
    In((things, how, sides)): In<(Vec<ThingId>, LineUp, Sides)>,
    edges: Edges,
    shown: Res<ShownScene>,
) -> Vec<(ThingId, Vec3)> {
    let corners = things.iter().filter_map(|thing| {
        let corners = edges.corners(shown.entity_of(*thing)?)?;
        Some((*thing, corners))
    });
    let corners: Vec<_> = corners.collect();
    let along = |axis: Vec3| -> Vec<Span> {
        let spans = corners.iter().map(|(thing, (least, most))| {
            let (one, other) = (least.dot(axis), most.dot(axis));
            Span {
                thing: *thing,
                from: one.min(other),
                to: one.max(other),
            }
        });
        let mut spans: Vec<Span> = spans.collect();
        spans.sort_by(|one, other| one.middle().total_cmp(&other.middle()));
        spans
    };
    let axis = match how {
        LineUp::Left => -sides.right,
        LineUp::Right | LineUp::Centre => sides.right,
        LineUp::Top | LineUp::Middle => sides.up,
        LineUp::Bottom => -sides.up,
        LineUp::EvenGaps => {
            let apart = |axis: Vec3| match along(axis).as_slice() {
                [first, .., last] => last.middle() - first.middle(),
                _ => 0.0,
            };
            // The last one wins when two are equal, and things mostly stand beside each other along X.
            let all = [Vec3::Y, Vec3::Z, Vec3::X].into_iter();
            let all = all.filter(|axis| !sides.is_flat || *axis != Vec3::Z);
            let furthest = all
                .map(|axis| (apart(axis), axis))
                .max_by(|one, other| one.0.total_cmp(&other.0));
            furthest.map_or(Vec3::X, |(_, axis)| axis)
        }
        _ => return Vec::new(),
    };
    let spans = along(axis);
    let goes = match how {
        LineUp::Centre | LineUp::Middle => to_the_middle(&spans),
        LineUp::EvenGaps => evenly(&spans),
        _ => to_the_edge(&spans),
    };
    let ways = spans.iter().zip(goes);
    let ways = ways.filter(|(span, way)| way.abs() > span.noise());
    ways.map(|(span, way)| (span.thing, axis * way)).collect()
}

fn to_the_edge(all: &[Span]) -> Vec<f32> {
    let edge = all
        .iter()
        .map(|one| one.to)
        .fold(f32::NEG_INFINITY, f32::max);
    all.iter().map(|one| edge - one.to).collect()
}

fn to_the_middle(all: &[Span]) -> Vec<f32> {
    let from = all.iter().map(|one| one.from).fold(f32::INFINITY, f32::min);
    let to = all
        .iter()
        .map(|one| one.to)
        .fold(f32::NEG_INFINITY, f32::max);
    all.iter()
        .map(|one| from.midpoint(to) - one.middle())
        .collect()
}

/// Makes the gaps equal. They overlap by the same amount when there is no room.
fn evenly(all: &[Span]) -> Vec<f32> {
    let [first, between @ .., last] = all else {
        return Vec::new();
    };
    if between.is_empty() {
        return Vec::new();
    }
    let sizes: f32 = between.iter().map(|one| one.to - one.from).sum();
    let gaps = between.iter().fold(1.0, |gaps, _| gaps + 1.0);
    let gap = (last.from - first.to - sizes) / gaps;
    let mut ways = vec![0.0];
    let mut at = first.to;
    for one in between {
        at += gap;
        ways.push(at - one.from);
        at += one.to - one.from;
    }
    ways.push(0.0);
    ways
}
