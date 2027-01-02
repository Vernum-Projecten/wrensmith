// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How far things reach in the world.

use bevy::asset::Assets;
use bevy::ecs::change_detection::Res;
use bevy::ecs::entity::Entity;
use bevy::ecs::system::{Query, SystemParam};
use bevy::math::Vec3;
use bevy::mesh::{Mesh, Mesh3d, VertexAttributeValues};
use bevy::transform::components::GlobalTransform;

use crate::select::Bodies;

#[derive(SystemParam)]
pub(super) struct Edges<'w, 's> {
    pub(super) bodies: Bodies<'w, 's>,
    forms: Query<'w, 's, (&'static Mesh3d, &'static GlobalTransform)>,
    meshes: Res<'w, Assets<Mesh>>,
}

impl Edges<'_, '_> {
    /// Returns the lowest and the highest corner of a thing in the world, with what is inside it. Something without a
    /// body is a point.
    pub(super) fn corners(&self, of: Entity) -> Option<(Vec3, Vec3)> {
        let body = self.bodies.body(of)?.corners();
        // The box of a turned ball is larger than the ball.
        let parts = self.bodies.parts(of).map(|part| {
            let (mesh, place) = self.forms.get(part).ok()?;
            let points = self.meshes.get(&mesh.0)?;
            let VertexAttributeValues::Float32x3(points) =
                points.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
            else {
                return None;
            };
            let points = points.iter();
            let points = points.map(|point| place.transform_point(Vec3::from(*point)));
            points.map(|point| (point, point)).reduce(around)
        });
        // One part without points, such as a skeleton, leaves only the box.
        let parts: Option<Vec<_>> = parts.collect();
        let exact = parts.and_then(|all| all.into_iter().reduce(around));
        Some(exact.unwrap_or(body))
    }
}

fn around((least, most): (Vec3, Vec3), other: (Vec3, Vec3)) -> (Vec3, Vec3) {
    (least.min(other.0), most.max(other.1))
}
