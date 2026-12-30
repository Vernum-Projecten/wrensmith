// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Flying through the scene, with the free camera of Bevy.

use bevy::app::{App, RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy::camera_controller::free_camera::{
    FreeCamera, FreeCameraState, run_freecamera_controller,
};
use bevy::ecs::bundle::Bundle;
use bevy::ecs::change_detection::{DetectChangesMut as _, Res, ResMut};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::schedule::common_conditions::resource_equals;
use bevy::ecs::system::{Local, Query};
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::math::{EulerRot, Quat, Vec3};
use bevy::transform::components::Transform;

use crate::view::ViewCamera;

/// How much faster it goes while Shift is down.
const FASTER: f32 = 4.0;

/// The slowest and the fastest flight, in units of the scene in a second.
pub(crate) const SPEEDS: (f32, f32) = (0.01, 100_000.0);

/// Whether the camera flies now.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
pub(crate) struct Flight(pub(crate) bool);

/// How fast the camera flies, in units of the scene in a second.
#[derive(Clone, Copy, Debug, PartialEq, Resource)]
pub(crate) struct Speed(pub(crate) f32);

impl Default for Speed {
    fn default() -> Self {
        Self(4.0)
    }
}

pub(super) fn add_to(app: &mut App) {
    // `FreeCameraPlugin` would run in every round, and it turns to straight sides with keys that
    // this app has for something else.
    app.init_resource::<Flight>()
        .init_resource::<Speed>()
        .add_systems(
            RunFixedMainLoop,
            (
                take_off,
                run_freecamera_controller,
                keep_speed,
            )
                .chain()
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                .run_if(resource_equals(Flight(true))),
        );
}

/// The keys are where W, A, S, D, Q and E are on an American keyboard.
pub(super) fn wings() -> impl Bundle {
    // These keys have other work here, and few keyboards have the ones in their place.
    let camera = FreeCamera {
        keyboard_key_toggle_cursor_grab: KeyCode::F33,
        axis_top: KeyCode::F33,
        axis_right: KeyCode::F33,
        axis_front: KeyCode::F33,
        ..FreeCamera::default()
    };
    (camera, FreeCameraState::default())
}

type Wings = (
    &'static mut FreeCamera,
    &'static mut FreeCameraState,
    &'static Transform,
);

/// Gets the free camera ready for a round.
///
/// Bevy moves it by the time since the last round. That is long when nothing moved before, so the
/// first round with a key goes nowhere.
fn take_off(
    speed: Res<Speed>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cameras: Query<Wings, With<ViewCamera>>,
    mut moved: Local<bool>,
) {
    let mut moves = false;
    for (mut camera, mut state, place) in &mut cameras {
        moves |= keys.any_pressed([
            camera.key_forward,
            camera.key_back,
            camera.key_left,
            camera.key_right,
            camera.key_up,
            camera.key_down,
        ]);
        let now = if *moved { speed.0 } else { 0.0 };
        camera.walk_speed = now;
        camera.run_speed = now * FASTER;
        state.speed_multiplier = 1.0;
        if !*moved {
            state.velocity = Vec3::ZERO;
        }
        // Something else may have turned it since the last flight.
        let known = Quat::from_euler(EulerRot::YXZ, state.yaw, state.pitch, 0.0);
        if known.angle_between(place.rotation) > 1e-3 {
            let (yaw, pitch, _) = place.rotation.to_euler(EulerRot::YXZ);
            (state.yaw, state.pitch) = (yaw, pitch);
        }
    }
    *moved = moves;
}

/// Keeps the speed that the wheel gave.
fn keep_speed(mut speed: ResMut<Speed>, states: Query<&FreeCameraState, With<ViewCamera>>) {
    for state in &states {
        let new = (speed.0 * state.speed_multiplier).clamp(SPEEDS.0, SPEEDS.1);
        speed.set_if_neq(Speed(new));
    }
}
