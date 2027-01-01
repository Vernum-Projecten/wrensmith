// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Going somewhere in a moment, so that nobody loses their way.

use std::time::Duration;

use bevy::camera_controller::pan_orbit_camera::controller::motion::CurrentMotion;
use bevy::curve::{Curve as _, EaseFunction, EasingCurve};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::time::{Real, Time};
use wrensmith_link::message::ViewSide;

use super::look::{Eye, Look};
use crate::view::ViewCamera;

/// How long it takes, however far it is.
const WAY: Duration = Duration::from_millis(250);

/// Where the camera goes now.
#[derive(Debug, Default, Resource)]
pub(crate) struct Journey(Option<Way>);

#[derive(Clone, Copy, Debug)]
struct Way {
    from: Look,
    to: Look,
    side: ViewSide,
    /// Nothing before the first round, because the time since the last one can be long.
    gone: Option<Duration>,
}

impl Journey {
    pub(crate) const fn is_on_its_way(&self) -> bool {
        self.0.is_some()
    }

    /// Stays where the camera is now.
    pub(crate) fn stop(&mut self) {
        self.0 = None;
    }
}

/// Returns what the camera looks at, or will soon.
pub(crate) fn now(world: &mut World) -> Option<(Look, ViewSide)> {
    if let Some(way) = world.resource::<Journey>().0 {
        return Some((way.to, way.side));
    }
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    let camera = cameras.single_mut(world).ok()?;
    Some((camera.look(), camera.gaze.side))
}

/// Lets the camera go to another look.
pub(crate) fn go(world: &mut World, to: Look, side: ViewSide) {
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    let Ok(mut camera) = cameras.single_mut(world) else {
        return;
    };
    camera.control.current_motion = CurrentMotion::default();
    let from = camera.look();
    let keeps =
        camera.is_without_depth_from(camera.gaze.side) && camera.is_without_depth_from(side);
    if !keeps {
        // The way goes through every direction, and only a view with depth looks right then.
        camera.set_look(from, true);
    }
    camera.gaze.side = side;
    world.resource_mut::<Journey>().0 = Some(Way {
        from,
        to: to.limited(),
        side,
        gone: None,
    });
}

/// Lets the camera stand there right away.
pub(crate) fn go_at_once(world: &mut World, to: Look, side: ViewSide) {
    world.resource_mut::<Journey>().stop();
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    if let Ok(mut camera) = cameras.single_mut(world) {
        camera.control.current_motion = CurrentMotion::default();
        camera.gaze.side = side;
        let has_depth = !camera.is_without_depth_from(side);
        camera.set_look(to.limited(), has_depth);
    }
}

pub(super) fn travel(
    mut journey: ResMut<Journey>,
    time: Res<Time<Real>>,
    mut cameras: Query<Eye, With<ViewCamera>>,
) {
    let Some(way) = journey.0 else { return };
    let Ok(mut camera) = cameras.single_mut() else {
        journey.0 = None;
        return;
    };
    let gone = way.gone.map_or(Duration::ZERO, |gone| gone + time.delta());
    let part = (gone.as_secs_f32() / WAY.as_secs_f32()).min(1.0);
    let has_depth = camera.has_depth();
    if part < 1.0 {
        let eased = EasingCurve::new(0.0, 1.0, EaseFunction::CubicInOut);
        let part = eased.sample_clamped(part);
        camera.set_look(way.from.towards(way.to, part), has_depth);
        journey.0 = Some(Way {
            gone: Some(gone),
            ..way
        });
    } else {
        let has_depth = !camera.is_without_depth_from(way.side);
        camera.set_look(way.to, has_depth);
        journey.0 = None;
    }
}
