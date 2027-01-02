// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Why nobody can see the thing that was selected last, or move it. The inspector says it.

use bevy::asset::{AssetServer, UntypedAssetId};
use bevy::camera::Camera;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::camera::visibility::Visibility;
use bevy::ecs::change_detection::Res;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::system::{In, Query, SystemParam};
use bevy::ecs::world::World;
use bevy::light::Atmosphere;
use bevy::math::{Mat3A, Vec3};
use bevy::mesh::Mesh3d;
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::sprite::Sprite;
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::world_serialization::WorldAssetRoot;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{Event, NamedThing, PathInProject, Text, ThingNumber, WhyUnseen};
use wrensmith_scene::ThingId;

use super::{Bodies, Coming, Marks, Selected};
use crate::gaze;
use crate::scene::{self, ShownScene};
use crate::show::unit_at;
use crate::view::ViewCamera;

/// The keys of the parts that only show something together.
const MESH: &str = "bevy_mesh::components::Mesh3d";
const MATERIAL: &str = "bevy_pbr::mesh_material::MeshMaterial3d<";

/// The least width that somebody can see, in units of the interface.
const LEAST: f32 = 2.0;

/// What the app knows: the thing that was selected last, and why nobody can see it.
type Told = Option<(PathInProject, ThingNumber, Option<WhyUnseen>)>;

/// Tells the app when the reason is another one. While the camera moves it waits, so that nothing blinks.
pub(crate) fn tell(world: &mut World, link: &Link, told: Told) -> Told {
    let scene = scene::in_view(world).cloned();
    let last = scene.and_then(|scene| {
        let last = world.resource::<Selected>().of(&scene).last().copied();
        Some((scene, last?))
    });
    let (scene, thing) = last?;
    if gaze::moves(world) {
        return told;
    }
    let why = why(world, &scene, thing);
    let now = (scene, ThingNumber(thing.number()), why);
    if told.as_ref() == Some(&now) {
        return told;
    }
    let (scene, thing, why) = now.clone();
    match link.tell(Event::Unseen { scene, thing, why }) {
        Ok(()) => Some(now),
        Err(_) => told,
    }
}

/// Who is to blame, before anybody looked up its name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Found {
    Hidden(ThingId),
    NoSize(ThingId),
    File(UntypedAssetId),
    NoMesh,
    NoMaterial,
    OutOfView,
    TooFar,
    NoPlace(ThingId),
}

/// What the scene itself says about the look of a thing.
#[derive(Clone, Copy, Debug)]
struct Written {
    thing: ThingId,
    has_mesh: bool,
    has_material: bool,
}

/// Returns a thing with the name that the file has for it.
pub(super) fn named(world: &World, scene: &PathInProject, thing: ThingId) -> NamedThing {
    let document = scene::document_of(world, scene).ok();
    let name = document.and_then(|document| document.thing(thing)?.name());
    NamedThing {
        thing: ThingNumber(thing.number()),
        name: name.map(|name| Text::shortened(name.raw())),
    }
}

pub(super) fn why(world: &mut World, scene: &PathInProject, thing: ThingId) -> Option<WhyUnseen> {
    let document = scene::document_of(world, scene).ok()?;
    let parts = || document.thing(thing).into_iter().flat_map(|it| it.parts());
    let has = |kind: &str| parts().any(|part| part.key().raw().starts_with(kind));
    let written = Written {
        thing,
        has_mesh: has(MESH),
        has_material: has(MATERIAL),
    };
    let found = world.run_system_cached_with(look, written).ok()??;
    let named = |thing| named(world, scene, thing);
    Some(match found {
        Found::Hidden(thing) => WhyUnseen::Hidden { by: named(thing) },
        Found::NoSize(thing) => WhyUnseen::NoSize { by: named(thing) },
        Found::File(file) => {
            let path = world.resource::<AssetServer>().get_path(file);
            let file = path.and_then(|path| scene::file_of(&path));
            WhyUnseen::File { file }
        }
        Found::NoMesh => WhyUnseen::NoMesh {},
        Found::NoMaterial => WhyUnseen::NoMaterial {},
        Found::OutOfView => WhyUnseen::OutOfView {},
        Found::TooFar => WhyUnseen::TooFar {},
        Found::NoPlace(thing) => WhyUnseen::NoPlace { by: named(thing) },
    })
}

type Look = (
    Option<&'static Mesh3d>,
    Option<&'static MeshMaterial3d<StandardMaterial>>,
    Option<&'static Sprite>,
    Option<&'static WorldAssetRoot>,
);

type Eye = (&'static Camera, &'static GlobalTransform, &'static Frustum);

#[derive(SystemParam)]
struct Seeing<'w, 's> {
    shown: Res<'w, ShownScene>,
    server: Res<'w, AssetServer>,
    parents: Query<'w, 's, &'static ChildOf>,
    stands: Query<'w, 's, (Option<&'static Visibility>, Option<&'static Transform>)>,
    looks: Query<'w, 's, Look>,
    places: Query<'w, 's, &'static GlobalTransform>,
    bodies: Bodies<'w, 's>,
    marks: Marks<'w, 's>,
    coming: Coming<'w, 's>,
    eyes: Query<'w, 's, Eye, With<ViewCamera>>,
    skies: Query<'w, 's, (), With<Atmosphere>>,
}

fn look(In(written): In<Written>, all: Seeing<'_, '_>) -> Option<Found> {
    let entity = all.shown.entity_of(written.thing)?;
    if let Some(hidden) = all.hidden(entity) {
        return Some(Found::Hidden(hidden));
    }
    if all.skies.contains(entity) {
        // It is around everything, and nobody looks at it or moves it.
        return None;
    }
    if all.coming.contains(entity) {
        // Its look is on its way.
        return None;
    }
    all.without_a_look(entity, written)
        .or_else(|| {
            let too_small = || all.without_size(entity).map(Found::NoSize);
            all.has_size(entity).then(too_small).flatten()
        })
        .or_else(|| all.out_of_sight(entity))
        .or_else(|| all.without_a_place(written.thing).map(Found::NoPlace))
}

impl Seeing<'_, '_> {
    /// Returns what a thing is in, from the inside out, with the thing itself.
    fn around(&self, entity: Entity) -> impl Iterator<Item = Entity> {
        std::iter::once(entity).chain(self.parents.iter_ancestors(entity))
    }

    fn thing_of(&self, entity: Entity) -> Option<ThingId> {
        self.shown.thing_of(entity, &self.parents)
    }

    /// Returns the nearest one that hides it. One that always shows lets nothing hide what is in it.
    fn hidden(&self, entity: Entity) -> Option<ThingId> {
        for entity in self.around(entity) {
            match self.stands.get(entity).ok()?.0 {
                Some(Visibility::Hidden) => return self.thing_of(entity),
                Some(Visibility::Visible) => return None,
                Some(Visibility::Inherited) | None => {}
            }
        }
        None
    }

    /// Returns the nearest one that no tool can move.
    fn without_a_place(&self, thing: ThingId) -> Option<ThingId> {
        let around = std::iter::successors(Some(thing), |thing| self.shown.parent_of(*thing));
        around
            .into_iter()
            .find(|thing| self.shown.place_of(*thing).is_none())
    }

    fn without_a_look(&self, entity: Entity, written: Written) -> Option<Found> {
        let (mesh, material, sprite, model) = self.looks.get(entity).ok()?;
        let files = [
            mesh.map(|mesh| mesh.0.id().untyped()),
            material.map(|material| material.0.id().untyped()),
            sprite.map(|sprite| sprite.image.id().untyped()),
            model.map(|model| model.0.id().untyped()),
        ];
        let mut files = files.into_iter().flatten();
        // A material without its picture shows nothing either.
        let failed = |file: &UntypedAssetId| {
            let state = self.server.recursive_dependency_load_state(*file);
            state.is_failed()
        };
        if let Some(file) = files.find(failed) {
            return Some(Found::File(file));
        }
        let has_mesh = mesh.is_some() || written.has_mesh;
        let has_material = material.is_some() || written.has_material;
        match (has_mesh, has_material) {
            (true, false) => Some(Found::NoMaterial),
            (false, true) => Some(Found::NoMesh),
            _ => None,
        }
    }

    /// Returns who makes it a line or a dot.
    fn without_size(&self, entity: Entity) -> Option<ThingId> {
        let place = self.places.get(entity).ok()?;
        let Mat3A {
            x_axis,
            y_axis,
            z_axis,
        } = place.affine().matrix3;
        let is_flat = |length: f32| length.abs() < 1e-6;
        let flat = [x_axis, y_axis, z_axis].map(|axis| is_flat(axis.length()));
        if flat.into_iter().filter(|flat| *flat).count() < 2 {
            return None;
        }
        let blame = self.around(entity).find(|entity| {
            let stand = self.stands.get(*entity).ok().and_then(|stand| stand.1);
            stand.is_some_and(|stand| stand.scale.to_array().into_iter().any(is_flat))
        });
        self.thing_of(blame?)
    }

    /// Whether it gets smaller with the distance. A mark does not, and without one a light only has a place.
    fn has_size(&self, entity: Entity) -> bool {
        self.bodies.parts(entity).next().is_some() && !self.marks.contains(entity)
    }

    fn out_of_sight(&self, entity: Entity) -> Option<Found> {
        let (camera, eye, sight) = self.eyes.single().ok()?;
        let body = self.bodies.body(entity)?;
        let (center, radius) = (body.middle(), body.radius());
        let ball = Sphere {
            center: center.into(),
            radius,
        };
        // A camera that a person put where they look has nothing wrong with it.
        if center.distance(eye.translation()) < 1e-2 {
            return None;
        }
        if !sight.intersects_sphere(&ball, false) {
            return Some(Found::OutOfView);
        }
        let is_near = |place: Vec3| {
            let unit = unit_at(camera, eye, place);
            unit.is_none_or(|unit| radius * 2.0 >= unit * LEAST)
        };
        (self.has_size(entity) && !is_near(center)).then_some(Found::TooFar)
    }
}
