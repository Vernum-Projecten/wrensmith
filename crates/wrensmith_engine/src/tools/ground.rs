// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How far things fall until they stand on what is below them.

use bevy::asset::Assets;
use bevy::ecs::change_detection::Res;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::system::{In, Query, SystemParam};
use bevy::ecs::world::World;
use bevy::math::{Dir3, Vec3};
use bevy::mesh::{Mesh, Mesh3d, VertexAttributeValues};
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use bevy::shape::Ray3d;
use bevy::transform::components::GlobalTransform;
use bevy::transform::systems::{
    mark_dirty_trees, propagate_parent_transforms, sync_simple_transforms,
};
use wrensmith_link::message::ThingAt;
use wrensmith_scene::ThingId;

use super::{Aside, Group, Shift};
use crate::scene::ShownScene;
use crate::select::{Bodies, Twin};

/// How far from the edge of a thing it looks for the ground, so that a wall beside it is none.
pub(super) const INSET: f32 = 0.01;

/// How far from the feet of a thing something still counts as the ground that it stands on.
const NEAR: f32 = 0.001;

/// Works out where everything is. The last edit can be newer than that, because Bevy does it at the end of a round.
pub(super) fn knows_all_places(world: &mut World) -> bool {
    let all = [
        world.run_system_cached(mark_dirty_trees),
        world.run_system_cached(propagate_parent_transforms),
        world.run_system_cached(sync_simple_transforms),
    ];
    all.iter().all(Result::is_ok)
}

/// Returns the height at which something new stands in this place. That is the first surface straight down from the height
/// of `eye`, also a roof, because a person who looks down on it sees what stands there.
pub(crate) fn ground_at(world: &mut World, place: Vec3, eye: f32) -> Option<f32> {
    top_at(world, place, eye).map(|(height, _)| height)
}

/// Returns the same with the thing that has this surface.
pub(super) fn top_at(world: &mut World, place: Vec3, eye: f32) -> Option<(f32, Option<ThingId>)> {
    if !knows_all_places(world) {
        return None;
    }
    world
        .run_system_cached_with(ground_here, (place, eye))
        .ok()?
}

fn ground_here(
    In((place, eye)): In<(Vec3, f32)>,
    mut all: Falling,
) -> Option<(f32, Option<ThingId>)> {
    let (shown, parents, twins) = (&all.shown, &all.parents, &all.twins);
    let is_ground = |entity| !twins.contains(entity) && shown.contains(entity, parents);
    let settings = MeshRayCastSettings {
        visibility: RayCastVisibility::Visible,
        filter: &is_ground,
        early_exit_test: &|_| true,
    };
    // What ends in this place has to be below the start.
    let start = Vec3::new(place.x, eye.max(place.y + INSET), place.z);
    let ray = Ray3d::new(start, Dir3::NEG_Y);
    let hits = all.rays.cast_ray(ray, &settings);
    hits.first()
        .map(|(entity, hit)| (hit.point.y, shown.thing_of(*entity, parents)))
}

/// Returns where these things stand on what is below them.
pub(crate) fn places_below(world: &mut World, group: &Group) -> Vec<ThingAt> {
    let things = group.things().collect();
    let ways = if knows_all_places(world) {
        world.run_system_cached_with(fall, things)
    } else {
        return Vec::new();
    };
    let ways = ways.unwrap_or_default();
    let places = ways.into_iter().filter_map(|(thing, way)| {
        let one = Group::of(world, &[thing], &Aside::new())?;
        Some(one.places(Shift::Move(Vec3::Y * way)))
    });
    places.flatten().collect()
}

#[derive(SystemParam)]
struct Falling<'w, 's> {
    shown: Res<'w, ShownScene>,
    parents: Query<'w, 's, &'static ChildOf>,
    bodies: Bodies<'w, 's>,
    forms: Query<'w, 's, (&'static Mesh3d, &'static GlobalTransform)>,
    meshes: Res<'w, Assets<Mesh>>,
    twins: Query<'w, 's, (), With<Twin>>,
    rays: MeshRayCast<'w, 's>,
}

/// A thing in the air, or in the ground.
#[derive(Clone, Copy)]
struct One {
    thing: ThingId,
    entity: Entity,
    lowest: f32,
    /// The box around it.
    from: Vec3,
    to: Vec3,
}

/// Returns how far each thing goes up. The lowest one goes first, and the others can land on it.
fn fall(In(things): In<Vec<ThingId>>, mut all: Falling) -> Vec<(ThingId, f32)> {
    let mut waiting: Vec<One> = things.iter().filter_map(|thing| all.one(*thing)).collect();
    waiting.sort_by(|one, other| one.lowest.total_cmp(&other.lowest));
    let mut fallen: Vec<(Entity, f32)> = Vec::new();
    let mut ways = Vec::new();
    for (at, one) in waiting.iter().enumerate() {
        let still = waiting.get(at..).unwrap_or_default();
        let ground = all.ground_below(one.lowest, (one.from, one.to), still, &fallen);
        let way = ground.unwrap_or(0.0) - one.lowest;
        fallen.push((one.entity, way));
        ways.push((one.thing, way));
    }
    ways
}

impl Falling<'_, '_> {
    fn one(&self, thing: ThingId) -> Option<One> {
        let entity = self.shown.entity_of(thing)?;
        let (from, to) = self.bodies.body(entity)?.corners();
        // The box of a turned ball is lower than the ball.
        let lowest = self.bodies.parts(entity).map(|part| {
            let (mesh, place) = self.forms.get(part).ok()?;
            let points = self.meshes.get(&mesh.0)?;
            match points.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? {
                VertexAttributeValues::Float32x3(points) => points
                    .iter()
                    .map(|point| place.transform_point(Vec3::from(*point)).y)
                    .min_by(f32::total_cmp),
                _ => None,
            }
        });
        // One part without points, such as a skeleton, leaves only the box.
        let lowest: Option<Vec<f32>> = lowest.collect();
        let lowest = lowest.and_then(|all| all.into_iter().min_by(f32::total_cmp));
        Some(One {
            thing,
            entity,
            lowest: lowest.unwrap_or(from.y),
            from,
            to,
        })
    }

    /// Returns the height of what is highest below the feet of a thing with this box around it. One that stands in
    /// something goes up onto it.
    fn ground_below(
        &mut self,
        feet: f32,
        (from, to): (Vec3, Vec3),
        still: &[One],
        fallen: &[(Entity, f32)],
    ) -> Option<f32> {
        let top = to.y;
        let (shown, parents, twins) = (&self.shown, &self.parents, &self.twins);
        let is_in = |entity: Entity, of: Entity| {
            entity == of || parents.iter_ancestors(entity).any(|around| around == of)
        };
        let is_ground = |entity| {
            !twins.contains(entity)
                && shown.contains(entity, parents)
                && !still.iter().any(|one| is_in(entity, one.entity))
        };
        let settings = MeshRayCastSettings {
            visibility: RayCastVisibility::Visible,
            filter: &is_ground,
            // Something on the way can have fallen already.
            early_exit_test: &|_| false,
        };
        let now = |entity: Entity, height: f32| {
            let way = fallen.iter().find(|(of, _)| is_in(entity, *of));
            height + way.map_or(0.0, |(_, way)| *way)
        };
        let middle = from.midpoint(to);
        let (from, to) = (from.lerp(middle, INSET), to.lerp(middle, INSET));
        let places = [
            (middle.x, middle.z),
            (from.x, from.z),
            (from.x, to.z),
            (to.x, from.z),
            (to.x, to.z),
        ];
        // What went up before has its mesh further down until the edit comes.
        let up = fallen.iter().map(|(_, way)| *way).fold(0.0, f32::max);
        let (mut below, mut around) = (None, None);
        let highest =
            |so_far: Option<f32>, height: f32| Some(so_far.map_or(height, |it| height.max(it)));
        for (x, z) in places {
            // Bevy finds only the outsides of a mesh. So what has no outside between the feet and its top is a solid
            // that the feet are in, and a table over a chair has one.
            let ray = Ray3d::new(Vec3::new(x, feet - NEAR - up, z), Dir3::Y);
            let hits = self.rays.cast_ray(ray, &settings).iter();
            let undersides: Vec<(Entity, f32)> = hits
                .map(|(entity, hit)| (*entity, now(*entity, hit.point.y)))
                .filter(|(_, height)| *height > feet - NEAR)
                .collect();
            let ray = Ray3d::new(Vec3::new(x, top, z), Dir3::NEG_Y);
            for (entity, hit) in self.rays.cast_ray(ray, &settings) {
                let height = now(*entity, hit.point.y);
                let is_over = |(of, under): &(Entity, f32)| of == entity && *under <= height;
                if height <= feet + NEAR {
                    below = highest(below, height);
                } else if height <= top && !undersides.iter().any(is_over) {
                    around = highest(around, height);
                }
            }
        }
        around.or(below)
    }
}
