// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a camera looks at, in one form for a view with depth and one without.

use bevy::camera::{
    Camera, Camera2d, OrthographicProjection, PerspectiveProjection, Projection, ScalingMode,
};
use bevy::ecs::component::Component;
use bevy::ecs::query::{Has, QueryData};
use bevy::math::{Quat, Vec3, ops};
use bevy::transform::components::Transform;
use bevy_camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use wrensmith_link::message::ViewSide;

/// How far a camera without depth stands from what it looks at, and sees behind it. More makes the
/// places of things less exact on a graphics card.
pub(super) const BACK: f32 = 2000.0;

/// The height of a view that has no picture yet, in units of the interface.
const USUAL_HEIGHT: f32 = 600.0;

/// The least and the most that a view shows from top to bottom, in units of the scene.
const HEIGHTS: (f32, f32) = (1e-3, 1e6);

/// How far from the middle of the scene the view can look. Farther away the places on a graphics card
/// are kilometres apart.
const FARTHEST: f32 = 1e9;

/// From which side the view looks, and the lens for the free look.
#[derive(Clone, Component, Debug)]
pub(crate) struct Gaze {
    pub(crate) side: ViewSide,
    pub(crate) free: Projection,
}

/// The place in the middle of the view, the direction, and how much of the scene is around it.
///
/// It means the same with and without depth, so the view can change between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) target: Vec3,
    pub(crate) turn: Quat,
    /// The units of the scene from the top of the view to the bottom, at the target.
    pub(crate) height: f32,
}

/// Everything of the camera of the view that moves.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Eye {
    pub(crate) camera: &'static Camera,
    pub(crate) place: &'static mut Transform,
    pub(crate) lens: &'static mut Projection,
    pub(crate) control: &'static mut PanOrbitCamera,
    pub(crate) gaze: &'static mut Gaze,
    pub(crate) is_flat: Has<Camera2d>,
}

impl Look {
    /// Returns the nearest look that a camera can have.
    pub(super) fn limited(self) -> Self {
        let farthest = Vec3::splat(FARTHEST);
        Self {
            target: self.target.clamp(-farthest, farthest),
            turn: self.turn,
            height: self.height.clamp(HEIGHTS.0, HEIGHTS.1),
        }
    }

    /// Goes a part of the way to another look.
    pub(crate) fn towards(self, other: Self, part: f32) -> Self {
        Self {
            target: self.target.lerp(other.target, part),
            turn: self.turn.slerp(other.turn, part),
            // Coming nearer looks even when each step is the same part of what is left.
            height: self.height * ops::powf(other.height / self.height, part),
        }
    }

    /// Comes nearer by a factor, while one place stays where it is in the view.
    pub(crate) fn nearer(self, place: Vec3, factor: f32) -> Self {
        let height = (self.height / factor).clamp(HEIGHTS.0, HEIGHTS.1);
        let part = height / self.height;
        Self {
            target: place + (self.target - place) * part,
            height,
            ..self
        }
    }
}

/// Returns how a camera is turned that looks from a side.
pub(crate) fn turn_of(side: ViewSide) -> Option<Quat> {
    use std::f32::consts::{FRAC_PI_2, PI};
    Some(match side {
        ViewSide::Top => Quat::from_rotation_x(-FRAC_PI_2),
        ViewSide::Bottom => Quat::from_rotation_x(FRAC_PI_2),
        ViewSide::Front => Quat::IDENTITY,
        ViewSide::Back => Quat::from_rotation_y(PI),
        ViewSide::Right => Quat::from_rotation_y(FRAC_PI_2),
        ViewSide::Left => Quat::from_rotation_y(-FRAC_PI_2),
        _ => return None,
    })
}

/// Returns the size of a view, in units of the interface.
fn size(camera: &Camera) -> bevy::math::Vec2 {
    let size = camera.logical_viewport_size();
    let size = size.filter(|size| size.min_element() > 0.0);
    size.unwrap_or(bevy::math::Vec2::splat(USUAL_HEIGHT))
}

impl EyeItem<'_, '_> {
    /// Returns what the camera looks at now.
    pub(crate) fn look(&self) -> Look {
        let distance = self.distance();
        Look {
            target: self.place.translation + self.place.forward() * distance,
            turn: self.place.rotation,
            height: match &*self.lens {
                Projection::Perspective(lens) => 2.0 * distance * ops::tan(lens.fov / 2.0),
                Projection::Orthographic(lens) => self.height_without_depth(lens),
                Projection::Custom(_) => distance,
            }
            .clamp(HEIGHTS.0, HEIGHTS.1),
        }
    }

    /// Returns how far away the place in the middle of the view is.
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "Bevy counts this in more digits than a place has"
    )]
    pub(crate) fn distance(&self) -> f32 {
        self.control.last_anchor_depth().abs() as f32
    }

    fn height_without_depth(&self, lens: &OrthographicProjection) -> f32 {
        // Bevy works the area out at the end of a round, and our own lens is newer than that.
        if matches!(lens.scaling_mode, ScalingMode::WindowSize) || lens.area.height() <= 0.0 {
            lens.scale * size(self.camera).y
        } else {
            lens.area.height()
        }
    }

    /// Whether the view has depth.
    pub(crate) fn has_depth(&self) -> bool {
        matches!(*self.lens, Projection::Perspective(_))
    }

    /// Whether a side of the scene shows without depth.
    pub(crate) fn is_without_depth_from(&self, side: ViewSide) -> bool {
        side != ViewSide::Free || !matches!(self.gaze.free, Projection::Perspective(_))
    }

    /// Looks like that, with or without depth.
    pub(crate) fn set_look(&mut self, look: Look, has_depth: bool) {
        if self.is_flat {
            self.place.translation.x = look.target.x;
            self.place.translation.y = look.target.y;
            self.measure_in_units(look.height);
            return;
        }
        let distance = match &self.gaze.free {
            Projection::Perspective(lens) if has_depth => {
                look.height / (2.0 * ops::tan(lens.fov / 2.0))
            }
            _ => BACK,
        };
        self.place.rotation = look.turn;
        self.place.translation = look.target - self.place.forward() * distance;
        self.control.last_anchor_depth = -f64::from(distance);
        if has_depth && let Projection::Perspective(free) = &self.gaze.free {
            if !matches!(*self.lens, Projection::Perspective(_)) {
                *self.lens = Projection::Perspective(free.clone());
            }
            self.see_near_things(distance);
        } else {
            if !matches!(*self.lens, Projection::Orthographic(_)) {
                *self.lens = Projection::Orthographic(OrthographicProjection::default_3d());
            }
            if let Projection::Orthographic(lens) = &mut *self.lens {
                lens.near = 0.0;
                lens.far = 2.0 * BACK;
            }
            self.measure_in_units(look.height);
        }
    }

    /// Lets the view show so many units from top to bottom, however large it is later.
    fn measure_in_units(&mut self, height: f32) {
        let scale = height / size(self.camera).y;
        if let Projection::Orthographic(lens) = &mut *self.lens {
            lens.scaling_mode = ScalingMode::WindowSize;
            lens.scale = scale;
        }
    }

    /// Shows what is right before the camera when it looks at something small.
    pub(super) fn see_near_things(&mut self, distance: f32) {
        let usual = match &self.gaze.free {
            Projection::Perspective(free) => free.near,
            _ => PerspectiveProjection::default().near,
        };
        let near = (distance * 0.05).clamp(usual.min(1e-4), usual);
        if let Projection::Perspective(lens) = &*self.lens
            && lens.near.to_bits() != near.to_bits()
            && let Projection::Perspective(lens) = &mut *self.lens
        {
            lens.near = near;
        }
    }

    /// Gives the view back its depth before it turns, because a straight side cannot turn.
    pub(crate) fn leave_side(&mut self) {
        let look = self.look();
        if self.gaze.side != ViewSide::Free {
            self.gaze.side = ViewSide::Free;
            let has_depth = !self.is_without_depth_from(ViewSide::Free);
            self.set_look(look, has_depth);
        }
    }

    /// Returns the height of the view at a distance from the camera.
    pub(crate) fn height_at(&self, distance: f32) -> f32 {
        let height = match &self.gaze.free {
            Projection::Perspective(lens) => 2.0 * distance * ops::tan(lens.fov / 2.0),
            _ => distance,
        };
        height.clamp(HEIGHTS.0, HEIGHTS.1)
    }

    /// Returns how far away a ball has to be so that all of it is in the view, as the height of
    /// the view there.
    pub(crate) fn height_for(&self, radius: f32) -> f32 {
        let size = size(self.camera);
        // A wide view has more room at its sides, and a narrow one less.
        let narrow = (size.y / size.x).max(1.0);
        let around = 1.15 * narrow;
        let height = match &self.gaze.free {
            // The ball comes out over its middle, so it needs more than its own height.
            Projection::Perspective(lens) if !self.is_flat => {
                2.0 * radius / ops::cos(lens.fov / 2.0)
            }
            _ => 2.0 * radius,
        };
        (height * around).clamp(HEIGHTS.0, HEIGHTS.1)
    }
}
