// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The room that a thing takes in the world, with every part that a model gave it.

use bevy::camera::primitives::Aabb;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::Without;
use bevy::ecs::system::{Query, SystemParam};
use bevy::light::Atmosphere;
use bevy::math::Vec3;
use bevy::transform::components::GlobalTransform;

use super::Twin;

/// The things that can be seen, and what is in what.
#[derive(SystemParam)]
pub(crate) struct Bodies<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    boxes: Query<'w, 's, (&'static Aabb, &'static GlobalTransform), Without<Twin>>,
    /// The sky is around everything, and its middle is the one of a planet.
    places: Query<'w, 's, &'static GlobalTransform, Without<Atmosphere>>,
}

/// The smallest box along the axes of the world around something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Body {
    least: Vec3,
    most: Vec3,
}

impl Body {
    fn around(points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        let points = points.into_iter().filter(|point| point.is_finite());
        points
            .map(|point| Self {
                least: point,
                most: point,
            })
            .reduce(Self::with)
    }

    pub(crate) fn with(self, other: Self) -> Self {
        Self {
            least: self.least.min(other.least),
            most: self.most.max(other.most),
        }
    }

    pub(crate) fn middle(self) -> Vec3 {
        self.least.midpoint(self.most)
    }

    /// Returns its lowest and its highest corner.
    pub(crate) const fn corners(self) -> (Vec3, Vec3) {
        (self.least, self.most)
    }

    /// Returns the radius of the ball around it.
    pub(crate) fn radius(self) -> f32 {
        self.least.distance(self.most) / 2.0
    }
}

/// Returns the eight corners of a box in the world.
pub(crate) fn corners(of: &Aabb, place: &GlobalTransform) -> [Vec3; 8] {
    let (least, most) = (Vec3::from(of.min()), Vec3::from(of.max()));
    [
        Vec3::new(least.x, least.y, least.z),
        Vec3::new(most.x, least.y, least.z),
        Vec3::new(least.x, most.y, least.z),
        Vec3::new(most.x, most.y, least.z),
        Vec3::new(least.x, least.y, most.z),
        Vec3::new(most.x, least.y, most.z),
        Vec3::new(least.x, most.y, most.z),
        Vec3::new(most.x, most.y, most.z),
    ]
    .map(|corner| place.transform_point(corner))
}

impl Bodies<'_, '_> {
    /// Returns everything in the world that shows a thing, with what is inside it.
    pub(crate) fn parts(&self, of: Entity) -> impl Iterator<Item = Entity> {
        let inside = self.children.iter_descendants(of);
        let all = std::iter::once(of).chain(inside);
        all.filter(|part| self.boxes.contains(*part))
    }

    /// Returns the room of a thing with what is inside it. Something without a body, such as a
    /// light, is only a point.
    pub(crate) fn body(&self, of: Entity) -> Option<Body> {
        let boxes = self.parts(of).filter_map(|part| self.boxes.get(part).ok());
        let body = Body::around(boxes.flat_map(|(size, place)| corners(size, place)));
        body.or_else(|| Body::around(self.place(of)))
    }

    /// Returns where a thing is.
    pub(crate) fn place(&self, of: Entity) -> Option<Vec3> {
        self.places.get(of).ok().map(GlobalTransform::translation)
    }
}
