// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the camera of the view moves. It belongs to the view, so none of this changes the scene.
//!
//! Bevy has the controllers: `PanOrbitCamera` turns and slides, and `FreeCamera` flies. They run
//! only while they move something, because both write their components in each round, and the view
//! would never rest. What Bevy leaves to an editor is here: to go to something, and the straight
//! sides.
//!
//! - `LookToPlugin` and `DollyZoomPlugin` of Bevy are left out. A straight side needs both at once,
//!   and the second one moves the camera thousands of times farther away on its way.
//! - `PanCamera` of Bevy is left out. It listens for a drag on a window, and this view is a
//!   picture. The other controller slides a flat view too.

mod fly;
mod kept;
mod look;
#[cfg(test)]
mod tests;
mod through;
mod travel;

use std::time::Duration;

use bevy::app::{App, Plugin, PreUpdate};
use bevy::camera::{PerspectiveProjection, Projection};
use bevy::ecs::bundle::Bundle;
use bevy::ecs::query::With;
use bevy::ecs::schedule::{IntoScheduleConfigs as _, SystemSet};
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::input::InputSystems;
use bevy::math::Vec3;
use bevy_camera_controller::pan_orbit_camera::controller::momentum::Momentum;
use bevy_camera_controller::pan_orbit_camera::controller::smoothing::Smoothing;
use bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicatorPlugin;
use bevy_camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use wrensmith_link::message::ViewSide;

use crate::start::add_once;
use crate::view::ViewCamera;
pub(crate) use fly::{Flight, SPEEDS, Speed, UpIsDown};
pub(crate) use kept::{Kept, bring_back, keep};
pub(crate) use look::{Eye, EyeItem, Gaze, Look, turn_of};
pub(crate) use through::{Through, has_no_nearer, leave, look_through, tell_camera};
pub(crate) use travel::{Journey, go, go_at_once, go_on, now};

/// How far away a camera looks at first, when nobody knows what it shows.
const FIRST_DISTANCE: f32 = 10.0;

/// The camera goes the way of the hand in the same round.
///
/// Bevy would spread a turn over 30 ms and a slide over 10, and drop the rest when the button goes up earlier.
const AT_ONCE: Smoothing = Smoothing {
    pan: Duration::ZERO,
    orbit: Duration::ZERO,
    zoom: Duration::ZERO,
};

/// The camera stops with the hand.
///
/// NOTE: Bevy 0.20.1 keeps the speed for each round and not for each second, so a camera that goes on would
/// go farther on a slow computer. Without a time to look back over, it finds no speed.
const NO_MOMENTUM: Momentum = Momentum {
    pan_damping: 0,
    pan_friction: 0.0,
    init_pan: Duration::ZERO,
    orbit_damping: 0,
    orbit_friction: 0.0,
    init_orbit: Duration::ZERO,
};

pub(crate) struct GazePlugin;

/// What the pointer wants comes in here, before the camera moves.
#[derive(Clone, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct BeforeMoving;

impl Plugin for GazePlugin {
    fn build(&self, app: &mut App) {
        add_once(app, AnchorIndicatorPlugin);
        app.configure_sets(PreUpdate, BeforeMoving.after(InputSystems))
            .add_systems(
                PreUpdate,
                (
                    travel::travel,
                    PanOrbitCamera::update_camera_positions.run_if(is_dragged),
                    keep_near_things.run_if(is_dragged),
                )
                    .chain()
                    .after(BeforeMoving),
            );
        fly::add_to(app);
        through::add_to(app);
    }
}

fn is_dragged(cameras: Query<&PanOrbitCamera>) -> bool {
    let mut cameras = cameras.iter();
    cameras.any(|camera| camera.current_motion.is_moving())
}

/// Whether the camera moves now.
pub(crate) fn moves(world: &mut World) -> bool {
    let is_dragged = world.run_system_cached(is_dragged).unwrap_or_default();
    is_dragged
        || *world.resource::<Flight>() != Flight::Rests
        || world.resource::<Journey>().is_on_its_way()
}

fn keep_near_things(mut cameras: Query<Eye, With<ViewCamera>>) {
    for mut camera in &mut cameras {
        if !camera.is_flat {
            let distance = camera.distance();
            camera.see_near_things(distance);
        }
    }
}

/// What a camera needs to move, beside its place and its lens.
pub(crate) fn controls(lens: &Projection) -> impl Bundle {
    let gaze = Gaze {
        side: ViewSide::Free,
        free: match lens {
            // Nothing here can turn a lens of another kind.
            Projection::Custom(_) => Projection::Perspective(PerspectiveProjection::default()),
            lens => lens.clone(),
        },
    };
    let control = PanOrbitCamera {
        smoothing: AT_ONCE,
        momentum: NO_MOMENTUM,
        ..PanOrbitCamera::default()
    }
    .with_initial_anchor_depth(f64::from(FIRST_DISTANCE));
    (gaze, control, fly::wings())
}

/// A way to drag the camera.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Drag {
    /// Around a place.
    Orbit,
    /// Sideways.
    Slide,
}

impl EyeItem<'_, '_> {
    /// Begins to drag the camera. The place, if there is one, stays under the pointer.
    pub(crate) fn begin(&mut self, drag: Drag, place: Option<Vec3>) {
        if drag == Drag::Orbit {
            self.leave_side();
        }
        let seen = |place| self.place.to_matrix().inverse().transform_point3(place);
        let place = place.map(|place| seen(place).as_dvec3());
        match drag {
            Drag::Orbit => self.control.start_orbit(place),
            Drag::Slide => self.control.start_pan(place),
        }
    }
}
