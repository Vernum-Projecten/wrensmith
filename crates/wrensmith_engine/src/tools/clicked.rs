// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where something new stands after a click in the view.

use bevy::ecs::query::With;
use bevy::ecs::system::{In, Query};
use bevy::ecs::world::World;
use bevy::math::{Vec2, Vec3};
use bevy::shape::Ray3d;

use super::ground::{INSET, ground_at, knows_all_places, top_at};
use crate::gaze::Eye;
use crate::select::{Picker, Surface};
use crate::view::ViewCamera;

/// A surface that is steeper than this is a side, and nothing stands on it.
const FLAT: f32 = 0.5;

/// How many times farther than what the camera looks at the ground may be. Behind that, a click nearly misses it.
const FAR: f32 = 10.0;

/// How far something new stands from a wall. Our shapes are one unit wide.
const BESIDE: f32 = 0.5;

/// How high above a click the top of a thing can be, from a straight side. The camera has no height there.
const TALL: f32 = 1000.0;

/// What a click meets, and how the camera stands.
struct Seen {
    ray: Ray3d,
    surface: Option<Surface>,
    target: Vec3,
    has_depth: bool,
    is_flat: bool,
}

/// Returns the place, or nothing when the click meets no thing and no ground.
///
/// In a flat scene it is the click itself. Otherwise it is on top of the clicked thing where the camera sees its top and
/// nothing else is above that, and in front of it where not.
pub(crate) fn place_after_click(world: &mut World, at: Vec2) -> Option<Vec3> {
    if !knows_all_places(world) {
        return None;
    }
    let seen = world.run_system_cached_with(look, at).ok()??;
    if seen.is_flat {
        return Some(seen.ray.origin.with_z(0.0));
    }
    let Some(Surface { thing, place, out }) = seen.surface else {
        return ground_behind(&seen);
    };
    if out.y > FLAT {
        return Some(place);
    }
    let along = seen.ray.direction.with_y(0.0).normalize_or_zero();
    if out.y > -FLAT {
        let eye = if seen.has_depth {
            seen.ray.origin.y
        } else {
            place.y + TALL
        };
        let inside = place + along * INSET;
        // Another thing above it, such as a table over a crate, is the first one from up there.
        if let Some((top, of)) = top_at(world, inside, eye)
            && of == thing
            && top > place.y - INSET
        {
            return Some(inside.with_y(top));
        }
    }
    let beside = place - along * BESIDE - Vec3::Y * INSET;
    let below = ground_at(world, beside, beside.y);
    Some(beside.with_y(below.unwrap_or_else(|| place.y.min(0.0))))
}

fn look(
    In(at): In<Vec2>,
    mut picker: Picker,
    mut cameras: Query<Eye, With<ViewCamera>>,
) -> Option<Seen> {
    let camera = cameras.single_mut().ok()?;
    Some(Seen {
        ray: picker.ray(at)?,
        surface: picker.surface_at(at),
        target: camera.look().target,
        has_depth: camera.has_depth(),
        is_flat: camera.is_flat,
    })
}

/// Returns where the click meets the ground. From a straight side nobody sees the ground, and then it is where the
/// click is, as far away as what the camera looks at.
fn ground_behind(seen: &Seen) -> Option<Vec3> {
    let Seen { ray, target, .. } = seen;
    let way = -ray.origin.y / ray.direction.y;
    if !seen.has_depth && ray.direction.y.abs() < INSET {
        let way = (target - ray.origin).dot(*ray.direction);
        return Some(ray.get_point(way));
    }
    let limit = if seen.has_depth {
        ray.origin.distance(*target) * FAR
    } else {
        f32::MAX
    };
    (way > 0.0 && way <= limit).then(|| ray.get_point(way).with_y(0.0))
}
