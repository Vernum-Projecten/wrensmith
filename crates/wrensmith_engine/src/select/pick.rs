// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is under the pointer.
//!
//! The rays come from Bevy. Its `MeshPickingPlugin` would send one for each move of the pointer
//! through every model there, and only a click has to know. A box around a picture, a text or a
//! model with a skeleton has to do: the first two have no mesh, and Bevy knows the skeleton only
//! on the graphics card.

use std::collections::{HashMap, HashSet};

use bevy::camera::visibility::InheritedVisibility;
use bevy::camera::{Camera, primitives::Aabb};
use bevy::ecs::change_detection::Res;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::{Or, With, Without};
use bevy::ecs::system::{In, Query, SystemParam};
use bevy::light::{Atmosphere, DirectionalLight, PointLight, RectLight, SpotLight};
use bevy::math::{Rect, Vec2, Vec3};
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Mesh2d, Mesh3d};
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use bevy::shape::Ray3d;
use bevy::shape::{Aabb3d, RayCast3d};
use bevy::transform::components::GlobalTransform;
use wrensmith_scene::ThingId;

use super::body::Bodies;
use super::coming::Coming;
use super::{HiddenOrLocked, Twin};
use crate::scene::ShownScene;
use crate::show::Shown;
use crate::view::ViewCamera;

/// How near a click has to be to a mark, in units of the interface.
const NEAR_MARK: f32 = 12.0;

type IsLight = Or<(
    With<PointLight>,
    With<SpotLight>,
    With<DirectionalLight>,
    With<RectLight>,
)>;

type Marked = (
    Entity,
    &'static GlobalTransform,
    &'static InheritedVisibility,
);

/// What a mark in the view stands for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mark {
    Light,
    Camera,
    /// Something that has nothing to show.
    Empty,
}

type Bare = (Entity, &'static GlobalTransform);

/// What can have nothing to show. The sky is around everything.
type IsBare = (Without<Aabb>, Without<Camera>, Without<Atmosphere>);

/// The things of the scene that have a mark in the view, because nothing else shows where they are.
#[derive(SystemParam)]
pub(crate) struct Marks<'w, 's> {
    scene: Res<'w, ShownScene>,
    apart: Res<'w, HiddenOrLocked>,
    shown: Res<'w, Shown>,
    lights: Query<'w, 's, Marked, IsLight>,
    cameras: Query<'w, 's, Marked, (With<Camera>, Without<ViewCamera>)>,
    others: Query<'w, 's, Bare, IsBare>,
    bodies: Bodies<'w, 's>,
    coming: Coming<'w, 's>,
    parents: Query<'w, 's, &'static ChildOf>,
    visible: Query<'w, 's, &'static InheritedVisibility>,
}

impl Marks<'_, '_> {
    /// Whether something is a light.
    pub(crate) fn is_light(&self, entity: Entity) -> bool {
        self.lights.contains(entity)
    }

    /// Whether something has a mark that shows.
    pub(crate) fn contains(&self, entity: Entity) -> bool {
        (self.shown.lights && self.lights.contains(entity))
            || (self.shown.cameras && self.cameras.contains(entity))
            || (self.shown.empty && self.is_empty(entity) && !self.coming.contains(entity))
    }

    /// Returns how many things have no shape yet and get one soon.
    pub(crate) fn count_coming(&self) -> usize {
        let bare = self.others.iter().map(|(entity, _)| entity);
        let coming = bare.filter(|entity| self.is_empty(*entity) && self.coming.contains(*entity));
        coming.count()
    }

    /// Whether something of the scene has a place and nothing to show there, also not inside it.
    pub(crate) fn is_empty(&self, entity: Entity) -> bool {
        self.others.contains(entity)
            && !self.lights.contains(entity)
            && self.scene.is_thing(entity)
            && self.bodies.parts(entity).next().is_none()
    }

    /// Whether something is hidden, or what it is in. What only holds a place does not know that itself.
    fn is_hidden(&self, entity: Entity) -> bool {
        let mut all = std::iter::once(entity).chain(self.parents.iter_ancestors(entity));
        let nearest = all.find_map(|entity| self.visible.get(entity).ok());
        nearest.is_some_and(|visible| !visible.get())
    }

    /// Returns each one that shows, with its place.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Entity, &GlobalTransform, Mark)> {
        let lights = self.lights.iter().map(|light| (light, Mark::Light));
        let lights = lights.filter(|_| self.shown.lights);
        let cameras = self.cameras.iter().map(|camera| (camera, Mark::Camera));
        let cameras = cameras.filter(|_| self.shown.cameras);
        let marked = lights
            .chain(cameras)
            .filter(|((entity, _, visible), _)| visible.get() && self.scene.is_thing(*entity))
            .filter(|((entity, ..), _)| !self.apart.is_hidden(*entity))
            .map(|((entity, place, _), mark)| (entity, place, mark));
        let empty = self.others.iter().filter(|(entity, _)| {
            // Without the last one, each model would have a mark for a moment when a scene opens.
            self.shown.empty
                && self.is_empty(*entity)
                && !self.is_hidden(*entity)
                && !self.apart.is_hidden(*entity)
                && !self.coming.contains(*entity)
        });
        marked.chain(empty.map(|(entity, place)| (entity, place, Mark::Empty)))
    }
}

type WithoutRays = (
    Or<(With<SkinnedMesh>, (Without<Mesh3d>, Without<Mesh2d>))>,
    Without<Twin>,
);

type Boxed = (
    Entity,
    &'static Aabb,
    &'static GlobalTransform,
    &'static InheritedVisibility,
);

/// What a click meets.
pub(crate) struct Surface {
    pub(crate) thing: Option<ThingId>,
    pub(crate) place: Vec3,
    /// The direction out of the thing, with the length 1. What is only a box to us has none.
    pub(crate) out: Vec3,
}

/// Finds things from places in the view.
#[derive(SystemParam)]
pub(crate) struct Picker<'w, 's> {
    scene: Res<'w, ShownScene>,
    apart: Res<'w, HiddenOrLocked>,
    parents: Query<'w, 's, &'static ChildOf>,
    eyes: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<ViewCamera>>,
    rays: MeshRayCast<'w, 's>,
    skeletons: Query<'w, 's, (), With<SkinnedMesh>>,
    boxes: Query<'w, 's, Boxed, WithoutRays>,
    bodies: Query<'w, 's, Boxed, Without<Twin>>,
    twins: Query<'w, 's, (), With<Twin>>,
    marks: Marks<'w, 's>,
}

impl Picker<'_, '_> {
    /// Returns the line from the eye through a place in the view.
    pub(crate) fn ray(&self, at: Vec2) -> Option<Ray3d> {
        let (camera, eye) = self.eyes.single().ok()?;
        camera.viewport_to_world(eye, at).ok()
    }

    /// Returns what the line meets, with how far away it is, in no order.
    fn hits(&mut self, ray: Ray3d) -> Vec<(Entity, f32)> {
        let hits = self.surfaces(ray).into_iter();
        hits.map(|(entity, distance, _)| (entity, distance))
            .collect()
    }

    /// Returns the nearest surface under the pointer.
    pub(crate) fn surface_at(&mut self, at: Vec2) -> Option<Surface> {
        let ray = self.ray(at)?;
        let hits = self.surfaces(ray).into_iter();
        let nearest = hits.min_by(|(_, one, _), (_, other, _)| one.total_cmp(other));
        nearest.map(|(entity, distance, out)| Surface {
            thing: self.scene.thing_of(entity, &self.parents),
            place: ray.get_point(distance),
            out,
        })
    }

    fn surfaces(&mut self, ray: Ray3d) -> Vec<(Entity, f32, Vec3)> {
        let (scene, parents, skeletons) = (&self.scene, &self.parents, &self.skeletons);
        let twins = &self.twins;
        let is_ours = |entity| {
            !skeletons.contains(entity)
                && !twins.contains(entity)
                && scene.contains(entity, parents)
        };
        let settings = MeshRayCastSettings {
            visibility: RayCastVisibility::Visible,
            filter: &is_ours,
            // What stands behind counts too.
            early_exit_test: &|_| false,
        };
        let found = self.rays.cast_ray(ray, &settings).iter();
        let mut hits: Vec<_> = found
            .map(|(entity, hit)| (*entity, hit.distance, towards(ray, hit.triangle)))
            .collect();
        for (entity, size, place, visible) in &self.boxes {
            if visible.get()
                && let Some(distance) = distance_to(ray, size, place)
                && self.scene.contains(entity, &self.parents)
            {
                hits.push((entity, distance, Vec3::ZERO));
            }
        }
        hits
    }

    /// Returns the nearest place that something of the scene has under the pointer.
    pub(crate) fn place_at(&mut self, at: Vec2) -> Option<Vec3> {
        let ray = self.ray(at)?;
        let hits = self.hits(ray).into_iter();
        let nearest = hits.map(|(_, distance)| distance).min_by(f32::total_cmp);
        nearest.map(|distance| ray.get_point(distance))
    }

    fn mark_at(&self, at: Vec2) -> Option<Entity> {
        let (camera, eye) = self.eyes.single().ok()?;
        // One that is locked would cover what stands behind it.
        let marks = self
            .marks
            .iter()
            .filter(|(entity, ..)| !self.apart.has(*entity));
        let marks = marks.filter_map(|(entity, place, _)| {
            let place = camera.world_to_viewport(eye, place.translation()).ok()?;
            let distance = place.distance(at);
            (distance <= NEAR_MARK).then_some((entity, distance))
        });
        let nearest = marks.min_by(|(_, one), (_, other)| one.total_cmp(other));
        nearest.map(|(entity, _)| entity)
    }
}

/// Returns the direction of a triangle that this line meets, towards where the line comes from. The normal that Bevy
/// gives is longer and turned the wrong way when the thing is scaled.
fn towards(ray: Ray3d, triangle: Option<[Vec3; 3]>) -> Vec3 {
    let Some([one, two, three]) = triangle else {
        return Vec3::ZERO;
    };
    let out = (two - one).cross(three - one).normalize_or_zero();
    if out.dot(*ray.direction) > 0.0 {
        -out
    } else {
        out
    }
}

/// Returns where a line meets a box, as the distance from its start.
fn distance_to(ray: Ray3d, size: &Aabb, place: &GlobalTransform) -> Option<f32> {
    let into = place.affine().inverse();
    let start = into.transform_point3(ray.origin);
    let direction = into.transform_vector3(*ray.direction);
    let direction = bevy::math::Dir3::new(direction).ok()?;
    let cast = RayCast3d::new(start, direction, f32::MAX);
    let size = Aabb3d {
        min: size.min(),
        max: size.max(),
    };
    let inside = cast.aabb_intersection_at(&size)?;
    let hit = place.transform_point(start + *direction * inside);
    Some(hit.distance(ray.origin))
}

/// Finds every thing at a place in the view, the nearest one first.
pub(super) fn things_at(In(at): In<Vec2>, mut picker: Picker) -> Vec<ThingId> {
    let Some(ray) = picker.ray(at) else {
        return Vec::new();
    };
    let mut hits = picker.hits(ray);
    // Pictures in a flat scene are often at the same height. The order of Bevy is the last word
    // there, and it draws the later one above.
    hits.sort_by(|(one, near), (other, far)| near.total_cmp(far).then(other.cmp(one)));
    // A mark is drawn over everything else.
    let mark = picker.mark_at(at).into_iter();
    let all = mark.chain(hits.into_iter().map(|(entity, _)| entity));
    let mut seen = HashSet::new();
    all.filter(|entity| !picker.apart.has(*entity))
        .filter_map(|entity| picker.scene.thing_of(entity, &picker.parents))
        .filter(|thing| seen.insert(*thing))
        .collect()
}

/// Finds the things with a middle between two corners in the view, in the order of the world.
pub(super) fn things_between(In((one, other)): In<(Vec2, Vec2)>, picker: Picker) -> Vec<ThingId> {
    let Ok((camera, eye)) = picker.eyes.single() else {
        return Vec::new();
    };
    let around = Rect::from_corners(one, other);
    let is_inside = |place: Vec3| {
        let place = camera.world_to_viewport(eye, place);
        place.is_ok_and(|place| around.contains(place))
    };
    let bodies = picker.bodies.iter().filter(|(.., visible)| visible.get());
    let bodies = bodies
        .map(|(entity, size, place, _)| (entity, place.transform_point(Vec3::from(size.center))));
    let marks = picker.marks.iter();
    let marks = marks.map(|(entity, place, _)| (entity, place.translation()));
    // Looking up the thing of a part takes longer than its place.
    let mut found: HashMap<ThingId, Entity> = HashMap::new();
    let all = bodies.chain(marks);
    let all = all.filter(|(entity, _)| !picker.apart.has(*entity));
    for (entity, _) in all.filter(|(_, place)| is_inside(*place)) {
        if let Some(thing) = picker.scene.thing_of(entity, &picker.parents) {
            found.entry(thing).or_insert(entity);
        }
    }
    let mut found: Vec<ThingId> = found.into_keys().collect();
    found.sort_unstable();
    found
}
